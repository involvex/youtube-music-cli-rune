use crate::PlayerError;
use crate::ipc::{IpcClient, ipc_path};
use serde_json::Value;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use store::{Config, PersistedPlayerState, PlayerStateStore};
use ymc_core::mpv_args::{MpvArgsOptions, build_mpv_args};
use ymc_core::parse::watch_url;
use ymc_core::playback_order::{
    PlaybackAdvanceInput, advance_in_playback_order, previous_in_playback_order,
    resolve_playback_order,
};
use ymc_core::seek::next_seek_position;
use ymc_core::types::{RepeatMode, Track};

#[derive(Debug, Clone)]
pub enum PlayerEvent {
    Progress { position: f64, duration: f64 },
    TrackEnded,
    Error(String),
}

#[derive(Debug, Clone)]
pub struct SessionSnapshot {
    pub current: Option<Track>,
    pub queue: Vec<Track>,
    pub queue_position: usize,
    pub is_playing: bool,
    pub volume: f32,
    pub muted: bool,
    pub progress: f64,
    pub duration: f64,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub ipc_path: Option<String>,
}

pub struct PlayerSession {
    inner: Arc<Mutex<Inner>>,
}

struct Inner {
    queue: Vec<Track>,
    queue_position: usize,
    playback_order: Option<Vec<usize>>,
    shuffle: bool,
    repeat: RepeatMode,
    volume: f32,
    muted: bool,
    progress: f64,
    duration: f64,
    paused: bool,
    ipc: Option<IpcClient>,
    ipc_path: Option<String>,
    child: Option<std::process::Child>,
    play_generation: u64,
    ended_generation: u64,
    config: Config,
}

/// Drop a second play/pause, next, or previous that arrives within 180ms.
/// Windows can deliver one hardware media press through both the registered
/// hotkey loop and the focused window.
fn accept_transport(kind: u8) -> bool {
    static LAST: Mutex<Option<(u8, std::time::Instant)>> = Mutex::new(None);
    let now = std::time::Instant::now();
    let mut last = LAST.lock().expect("transport debounce");
    if let Some((prev, at)) = *last {
        if prev == kind && now.duration_since(at) < Duration::from_millis(180) {
            return false;
        }
    }
    *last = Some((kind, now));
    true
}

/// End-of-track check sampled from mpv properties. mpv unloads the finished
/// file to idle (`--idle=yes`) almost immediately, so `eof-reached` is true
/// only in a narrow window a 250ms poll can miss; the idle state persists,
/// hence the fallback. The progress guard excludes start-of-track buffering
/// and mid-track stalls; `was_playing` excludes a user pause.
fn track_ended(
    eof_reached: bool,
    idle_active: bool,
    was_playing: bool,
    progress: f64,
    duration: f64,
) -> bool {
    eof_reached
        || (idle_active
            && was_playing
            && duration > 0.0
            && progress > 0.0
            && progress >= duration - 1.0)
}

impl PlayerSession {
    pub fn new(config: Config) -> Self {
        let persisted = PlayerStateStore::open().load().unwrap_or_default();
        Self {
            inner: Arc::new(Mutex::new(Inner {
                volume: if persisted.volume > 0.0 {
                    persisted.volume
                } else {
                    config.volume
                },
                shuffle: persisted.shuffle,
                repeat: persisted.repeat,
                queue: persisted.queue,
                queue_position: persisted.queue_position,
                playback_order: None,
                muted: false,
                progress: persisted.progress,
                duration: 0.0,
                paused: true,
                ipc: None,
                ipc_path: persisted.ipc_path,
                child: None,
                play_generation: 0,
                ended_generation: 0,
                config,
            })),
        }
    }

    pub fn snapshot(&self) -> SessionSnapshot {
        let inner = self.inner.lock().expect("player");
        SessionSnapshot {
            current: inner.queue.get(inner.queue_position).cloned(),
            queue: inner.queue.clone(),
            queue_position: inner.queue_position,
            is_playing: !inner.paused && inner.ipc.is_some(),
            volume: inner.volume,
            muted: inner.muted,
            progress: inner.progress,
            duration: inner.duration,
            shuffle: inner.shuffle,
            repeat: inner.repeat,
            ipc_path: inner.ipc_path.clone(),
        }
    }

    pub fn play_tracks(&self, tracks: Vec<Track>, start: usize) -> Result<(), PlayerError> {
        if tracks.is_empty() {
            return Err(PlayerError::Message("empty queue".into()));
        }
        {
            let mut inner = self.inner.lock().expect("player");
            inner.queue = tracks;
            inner.queue_position = start.min(inner.queue.len() - 1);
            inner.playback_order =
                resolve_playback_order(inner.shuffle, inner.queue.len(), inner.queue_position);
        }
        self.play_current(None)
    }

    pub fn play_video_id(&self, video_id: &str) -> Result<(), PlayerError> {
        self.play_tracks(vec![Track::from_id(video_id)], 0)
    }

    pub fn play_at(&self, index: usize) -> Result<(), PlayerError> {
        {
            let mut inner = self.inner.lock().expect("player");
            if inner.queue.is_empty() {
                return Err(PlayerError::Message("empty queue".into()));
            }
            inner.queue_position = index.min(inner.queue.len() - 1);
            inner.playback_order =
                resolve_playback_order(inner.shuffle, inner.queue.len(), inner.queue_position);
        }
        self.play_current(None)
    }

    pub fn insert_next(&self, track: Track) {
        let empty = {
            let inner = self.inner.lock().expect("player");
            inner.queue.is_empty()
        };
        if empty {
            let _ = self.play_tracks(vec![track], 0);
            return;
        }
        let mut inner = self.inner.lock().expect("player");
        let at = (inner.queue_position + 1).min(inner.queue.len());
        inner.queue.insert(at, track);
        inner.playback_order =
            resolve_playback_order(inner.shuffle, inner.queue.len(), inner.queue_position);
        drop(inner);
        let _ = self.persist();
    }

    pub fn reload_config(&self) {
        if let Ok(store) = store::ConfigStore::open() {
            let mut inner = self.inner.lock().expect("player");
            inner.volume = store.config.volume.clamp(0.0, 100.0);
            inner.shuffle = store.config.shuffle;
            inner.repeat = store.config.repeat;
            inner.config = store.config;
        }
    }

    pub fn play_url(&self, url: &str, title: &str) -> Result<(), PlayerError> {
        let track = Track {
            video_id: title.to_string(),
            title: title.to_string(),
            ..Track::default()
        };
        {
            let mut inner = self.inner.lock().expect("player");
            inner.queue = vec![track];
            inner.queue_position = 0;
        }
        self.load_url(url, None)
    }

    fn play_current(&self, start: Option<f64>) -> Result<(), PlayerError> {
        let url = {
            let inner = self.inner.lock().expect("player");
            let track = inner
                .queue
                .get(inner.queue_position)
                .ok_or_else(|| PlayerError::Message("no current track".into()))?;
            resolve_play_url(track, &inner.config)
        };
        self.load_url(&url, start)
    }

    fn load_url(&self, url: &str, start: Option<f64>) -> Result<(), PlayerError> {
        self.ensure_mpv()?;
        let mut inner = self.inner.lock().expect("player");
        inner.play_generation = inner.play_generation.wrapping_add(1);
        inner.progress = start.unwrap_or(0.0);
        inner.paused = false;
        let volume = inner.volume;
        let muted = inner.muted;
        if let Some(ipc) = inner.ipc.as_mut() {
            ipc.loadfile(url, start)?;
            ipc.set_property("pause", Value::Bool(false))?;
            ipc.set_property("volume", Value::from(volume as f64))?;
            ipc.set_property("mute", Value::Bool(muted))?;
        }
        let current = inner.queue.get(inner.queue_position).cloned();
        let notifications = inner.config.notifications.unwrap_or(false);
        drop(inner);
        if let Some(track) = current {
            if notifications {
                crate::notify(&track.title, &track.artist_names());
            }
            crate::set_now_playing(&track.title, &track.artist_names());
            crate::discord::set_activity(&track.title, &track.artist_names());
        }
        self.persist()?;
        Ok(())
    }

    fn ensure_mpv(&self) -> Result<(), PlayerError> {
        let mut inner = self.inner.lock().expect("player");
        if inner.ipc.is_some() {
            return Ok(());
        }
        if let Some(path) = PlayerStateStore::open()
            .load()
            .ok()
            .and_then(|s| s.ipc_path)
        {
            if let Ok(mut client) = IpcClient::connect(&path, Duration::from_millis(200)) {
                let _ = client.observe();
                inner.ipc_path = Some(path);
                inner.ipc = Some(client);
                return Ok(());
            }
        }
        let session = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(1);
        let path = ipc_path(std::process::id(), session);
        let options = MpvArgsOptions {
            volume: inner.volume,
            speed: Some(1.0),
            gapless_playback: inner.config.gapless_playback,
            crossfade_duration: inner.config.crossfade_duration,
            audio_normalization: inner.config.audio_normalization,
            volume_fade_duration: inner.config.volume_fade_duration,
            equalizer_preset: inner.config.equalizer_preset.clone(),
            stream_quality: inner.config.stream_quality.clone(),
            proxy: inner.config.proxy.clone(),
            cookies_file: inner.config.cookies_file.clone(),
            cookies_from_browser: inner.config.cookies_from_browser.clone(),
            subtitles_enabled: inner.config.subtitles_enabled,
            mpv_extra_args: inner.config.mpv_extra_args.clone(),
        };
        let args = build_mpv_args(&path, &options);
        let resolved = crate::mpv_path::resolve_mpv(&inner.config)
            .map_err(|e| PlayerError::Message(e.to_string()))?;
        let mut cmd = if resolved.via_cmd {
            let mut cmd = Command::new("cmd");
            cmd.arg("/C").arg(&resolved.path);
            cmd
        } else {
            Command::new(&resolved.path)
        };
        cmd.args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const DETACHED_PROCESS: u32 = 0x00000008;
            const CREATE_NEW_PROCESS_GROUP: u32 = 0x00000200;
            const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x01000000;
            cmd.creation_flags(
                DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_BREAKAWAY_FROM_JOB,
            );
        }
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            unsafe {
                cmd.pre_exec(|| {
                    libc::setsid();
                    Ok(())
                });
            }
        }
        let child = cmd.spawn().map_err(|e| {
            PlayerError::Message(format!(
                "failed to spawn mpv at {} (set mpvPath in config.json if needed): {e}",
                resolved.path.display()
            ))
        })?;
        inner.child = Some(child);
        inner.ipc_path = Some(path.clone());
        drop(inner);
        let mut client = IpcClient::connect(&path, Duration::from_secs(5))?;
        client.observe()?;
        let mut inner = self.inner.lock().expect("player");
        inner.ipc = Some(client);
        Ok(())
    }

    pub fn pause(&self) -> Result<(), PlayerError> {
        self.ensure_attached()?;
        let mut inner = self.inner.lock().expect("player");
        if let Some(ipc) = inner.ipc.as_mut() {
            ipc.set_property("pause", Value::Bool(true))?;
        }
        inner.paused = true;
        Ok(())
    }

    pub fn resume(&self) -> Result<(), PlayerError> {
        self.ensure_attached()?;
        let mut inner = self.inner.lock().expect("player");
        if let Some(ipc) = inner.ipc.as_mut() {
            ipc.set_property("pause", Value::Bool(false))?;
        }
        inner.paused = false;
        Ok(())
    }

    pub fn toggle_pause(&self) -> Result<(), PlayerError> {
        if !accept_transport(1) {
            return Ok(());
        }
        let paused = self.inner.lock().expect("player").paused;
        if paused { self.resume() } else { self.pause() }
    }

    fn ensure_attached(&self) -> Result<(), PlayerError> {
        {
            let inner = self.inner.lock().expect("player");
            if inner.ipc.is_some() {
                return Ok(());
            }
        }
        let path = PlayerStateStore::open()
            .load()?
            .ipc_path
            .ok_or_else(|| PlayerError::Message("no running mpv session".into()))?;
        let mut client = IpcClient::connect(&path, Duration::from_secs(1))?;
        let _ = client.observe();
        let mut inner = self.inner.lock().expect("player");
        inner.ipc_path = Some(path);
        inner.ipc = Some(client);
        Ok(())
    }

    pub fn skip(&self) -> Result<(), PlayerError> {
        if !accept_transport(2) {
            return Ok(());
        }
        let next = {
            let inner = self.inner.lock().expect("player");
            advance_in_playback_order(&PlaybackAdvanceInput {
                queue_length: inner.queue.len(),
                queue_index: inner.queue_position,
                playback_order: inner.playback_order.clone(),
                shuffle: inner.shuffle,
                should_loop: matches!(inner.repeat, RepeatMode::All),
            })
        };
        if !next.advanced {
            return Ok(());
        }
        {
            let mut inner = self.inner.lock().expect("player");
            inner.queue_position = next.queue_index;
            inner.playback_order = next.playback_order;
        }
        self.play_current(None)
    }

    pub fn back(&self) -> Result<(), PlayerError> {
        if !accept_transport(3) {
            return Ok(());
        }
        let prev = {
            let inner = self.inner.lock().expect("player");
            previous_in_playback_order(
                inner.queue.len(),
                inner.queue_position,
                inner.playback_order.clone(),
                inner.shuffle,
            )
        };
        {
            let mut inner = self.inner.lock().expect("player");
            inner.queue_position = prev.queue_index;
            inner.playback_order = prev.playback_order;
        }
        self.play_current(None)
    }

    pub fn seek(&self, delta: f64) -> Result<(), PlayerError> {
        self.ensure_attached()?;
        let mut inner = self.inner.lock().expect("player");
        let next = next_seek_position(inner.progress, delta, inner.duration);
        if let Some(ipc) = inner.ipc.as_mut() {
            ipc.set_property("time-pos", Value::from(next))?;
        }
        inner.progress = next;
        Ok(())
    }

    pub fn seek_to(&self, position: f64) -> Result<(), PlayerError> {
        self.ensure_attached()?;
        let mut inner = self.inner.lock().expect("player");
        if let Some(ipc) = inner.ipc.as_mut() {
            ipc.set_property("time-pos", Value::from(position))?;
        }
        inner.progress = position;
        Ok(())
    }

    pub fn set_volume(&self, volume: f32) -> Result<(), PlayerError> {
        let volume = volume.clamp(0.0, 100.0);
        let mut inner = self.inner.lock().expect("player");
        inner.volume = volume;
        if let Some(ipc) = inner.ipc.as_mut() {
            ipc.set_property("volume", Value::from(volume as f64))?;
        }
        Ok(())
    }

    /// Flip mute. Reattaches to a running mpv session when needed. The stored
    /// flag changes only after mpv accepts the property, or when no session exists.
    pub fn toggle_mute(&self) -> Result<bool, PlayerError> {
        let attached = {
            let inner = self.inner.lock().expect("player");
            inner.ipc.is_some()
        };
        if !attached {
            let _ = self.ensure_attached();
        }
        let mut inner = self.inner.lock().expect("player");
        let next = !inner.muted;
        if let Some(ipc) = inner.ipc.as_mut() {
            ipc.set_property("mute", Value::Bool(next))?;
        }
        inner.muted = next;
        Ok(next)
    }

    pub fn toggle_shuffle(&self) {
        let mut inner = self.inner.lock().expect("player");
        inner.shuffle = !inner.shuffle;
        inner.playback_order =
            resolve_playback_order(inner.shuffle, inner.queue.len(), inner.queue_position);
        drop(inner);
        let _ = self.persist();
    }

    pub fn set_shuffle(&self, shuffle: bool) {
        let mut inner = self.inner.lock().expect("player");
        inner.shuffle = shuffle;
        inner.playback_order =
            resolve_playback_order(inner.shuffle, inner.queue.len(), inner.queue_position);
        drop(inner);
        let _ = self.persist();
    }

    pub fn cycle_repeat(&self) {
        let mut inner = self.inner.lock().expect("player");
        inner.repeat = inner.repeat.cycle();
        drop(inner);
        let _ = self.persist();
    }

    pub fn set_repeat(&self, repeat: RepeatMode) {
        let mut inner = self.inner.lock().expect("player");
        inner.repeat = repeat;
        drop(inner);
        let _ = self.persist();
    }

    pub fn add_to_queue(&self, track: Track) {
        let mut inner = self.inner.lock().expect("player");
        inner.queue.push(track);
        inner.playback_order =
            resolve_playback_order(inner.shuffle, inner.queue.len(), inner.queue_position);
        drop(inner);
        let _ = self.persist();
    }

    pub fn remove_from_queue(&self, index: usize) {
        let mut inner = self.inner.lock().expect("player");
        if index >= inner.queue.len() {
            return;
        }
        inner.queue.remove(index);
        if inner.queue.is_empty() {
            inner.queue_position = 0;
        } else if inner.queue_position > index {
            inner.queue_position -= 1;
        } else if inner.queue_position >= inner.queue.len() {
            inner.queue_position = inner.queue.len() - 1;
        }
        inner.playback_order =
            resolve_playback_order(inner.shuffle, inner.queue.len(), inner.queue_position);
        drop(inner);
        let _ = self.persist();
    }

    pub fn clear_queue(&self) {
        let mut inner = self.inner.lock().expect("player");
        inner.queue.clear();
        inner.queue_position = 0;
        inner.playback_order = None;
        drop(inner);
        let _ = self.persist();
    }

    pub fn poll_progress(&self) -> Option<PlayerEvent> {
        let mut inner = self.inner.lock().expect("player");
        let (progress, duration, paused, eof_reached, idle_active) = {
            let ipc = inner.ipc.as_mut()?;
            let progress = match ipc.get_property("time-pos") {
                Ok(Value::Number(n)) => n.as_f64(),
                _ => None,
            };
            let duration = match ipc.get_property("duration") {
                Ok(Value::Number(n)) => n.as_f64(),
                _ => None,
            };
            let paused = match ipc.get_property("pause") {
                Ok(Value::Bool(p)) => Some(p),
                _ => None,
            };
            let eof_reached = matches!(ipc.get_property("eof-reached"), Ok(Value::Bool(true)));
            let idle_active = matches!(ipc.get_property("idle-active"), Ok(Value::Bool(true)));
            (progress, duration, paused, eof_reached, idle_active)
        };
        let was_playing = !inner.paused;
        if let Some(progress) = progress {
            inner.progress = progress;
        }
        if let Some(duration) = duration {
            inner.duration = duration;
        }
        if let Some(paused) = paused {
            inner.paused = paused;
        }
        let ended = track_ended(
            eof_reached,
            idle_active,
            was_playing,
            inner.progress,
            inner.duration,
        );
        let event = PlayerEvent::Progress {
            position: inner.progress,
            duration: inner.duration,
        };
        drop(inner);
        if store::sleep_expired() {
            let _ = self.pause();
            let _ = store::sleep_clear();
        }
        if ended {
            let (repeat_one, already_ended) = {
                let mut inner = self.inner.lock().expect("player");
                let already_ended = inner.ended_generation == inner.play_generation;
                if !already_ended {
                    inner.ended_generation = inner.play_generation;
                }
                (inner.repeat == RepeatMode::One, already_ended)
            };
            if !already_ended {
                if repeat_one {
                    let _ = self.play_current(None);
                } else {
                    let _ = self.skip();
                }
            }
            return Some(PlayerEvent::TrackEnded);
        }
        Some(event)
    }

    pub fn persist(&self) -> Result<(), PlayerError> {
        let snap = self.snapshot();
        let store = PlayerStateStore::open();
        let mut state = store.load().unwrap_or_default();
        state.current_track = snap.current;
        state.queue = snap.queue;
        state.queue_position = snap.queue_position;
        state.progress = snap.progress;
        state.volume = snap.volume;
        state.shuffle = snap.shuffle;
        state.repeat = snap.repeat;
        state.ipc_path = snap.ipc_path;
        store.save(&state)?;
        Ok(())
    }

    pub fn restore_queue_only(&self) -> Result<PersistedPlayerState, PlayerError> {
        Ok(PlayerStateStore::open().load()?)
    }

    pub fn play_continue(&self) -> Result<(), PlayerError> {
        let (queue, position, progress, duration) = {
            let inner = self.inner.lock().expect("player");
            (
                inner.queue.clone(),
                inner.queue_position,
                inner.progress,
                inner.duration,
            )
        };
        if queue.is_empty() {
            return Err(PlayerError::Message("nothing to resume".into()));
        }
        let start = ymc_core::resume::resume_offset_seconds(
            progress,
            if duration > 0.0 { Some(duration) } else { None },
        );
        {
            let mut inner = self.inner.lock().expect("player");
            inner.queue_position = position.min(queue.len() - 1);
        }
        self.play_current(if start > 0.0 { Some(start) } else { None })
    }
}

type UrlTransform = fn(&str, &Track) -> String;

fn url_transform_slot() -> &'static Mutex<Option<UrlTransform>> {
    static SLOT: OnceLock<Mutex<Option<UrlTransform>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

pub fn set_url_transform(transform: UrlTransform) {
    *url_transform_slot().lock().expect("url transform") = Some(transform);
}

fn resolve_play_url(track: &Track, config: &Config) -> String {
    let url = if config.prefer_local_playback.unwrap_or(true) {
        if let Some(dir) = config.download_directory.as_deref() {
            if let Some(path) = find_local_file(track, std::path::Path::new(dir)) {
                file_url(&path)
            } else {
                watch_url(&track.video_id)
            }
        } else {
            watch_url(&track.video_id)
        }
    } else {
        watch_url(&track.video_id)
    };
    url_transform_slot()
        .lock()
        .expect("url transform")
        .map(|transform| transform(&url, track))
        .unwrap_or(url)
}

fn find_local_file(track: &Track, directory: &std::path::Path) -> Option<std::path::PathBuf> {
    let sanitize = |name: &str| {
        let cleaned: String = name
            .chars()
            .map(|c| match c {
                '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
                _ => c,
            })
            .collect();
        if cleaned.trim().is_empty() {
            "track".into()
        } else {
            cleaned
        }
    };
    for ext in ["mp3", "m4a", "flac", "ogg", "opus"] {
        let path = directory.join(format!(
            "{} - {}.{}",
            sanitize(&track.artist_names()),
            sanitize(&track.title),
            ext
        ));
        if path.exists() {
            return Some(path);
        }
    }
    None
}

fn file_url(path: &std::path::Path) -> String {
    let raw = path.to_string_lossy().replace('\\', "/");
    if raw.starts_with('/') {
        format!("file://{raw}")
    } else {
        format!("file:///{raw}")
    }
}

#[cfg(test)]
mod tests {
    use super::track_ended;

    #[test]
    fn eof_reached_always_ended() {
        assert!(track_ended(true, false, true, 200.0, 200.0));
        assert!(track_ended(true, false, false, 0.0, 0.0));
    }

    #[test]
    fn idle_after_playing_near_end_is_ended() {
        assert!(track_ended(false, true, true, 199.5, 200.0));
        assert!(track_ended(false, true, true, 200.0, 200.0));
    }

    #[test]
    fn idle_while_user_paused_is_not_ended() {
        assert!(!track_ended(false, true, false, 200.0, 200.0));
    }

    #[test]
    fn idle_at_start_buffering_is_not_ended() {
        assert!(!track_ended(false, true, true, 0.0, 200.0));
    }

    #[test]
    fn idle_far_from_end_is_not_ended() {
        assert!(!track_ended(false, true, true, 42.0, 200.0));
    }

    #[test]
    fn no_signals_is_not_ended() {
        assert!(!track_ended(false, false, true, 200.0, 200.0));
        assert!(!track_ended(false, true, true, 200.0, 0.0));
    }

    #[test]
    fn toggle_mute_flips_snapshot_without_mpv() {
        let session = super::PlayerSession::new(store::Config::default());
        assert!(!session.snapshot().muted);
        assert!(session.toggle_mute().unwrap());
        assert!(session.snapshot().muted);
        assert!(!session.toggle_mute().unwrap());
        assert!(!session.snapshot().muted);
    }
}
