use player::{PlayerSession, SessionSnapshot};
use rune::{Tray, TrayEvent, TrayIcon, TrayItem, TraySpec};
use std::io::Write;
use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, OnceLock};
use store::{ConfigStore, FavoritesStore, HistoryStore};
use ymc_core::types::Track;

const APP_ICON_PNG: &[u8] = include_bytes!("../../../assets/icon-256.png");
const TRAY_ICON_PNG: &[u8] = include_bytes!("../../../assets/icon-32.png");

fn cell() -> &'static Mutex<Option<PlayerSession>> {
    static CELL: OnceLock<Mutex<Option<PlayerSession>>> = OnceLock::new();
    CELL.get_or_init(|| Mutex::new(None))
}

pub fn ensure_player(volume: f32) {
    let mut slot = cell().lock().expect("player cell");
    if slot.is_none() {
        let mut config = ConfigStore::open().map(|s| s.config).unwrap_or_default();
        config.volume = volume;
        *slot = Some(PlayerSession::new(config));
    }
}

fn tray_tx() -> &'static Mutex<Option<Sender<String>>> {
    static CELL: OnceLock<Mutex<Option<Sender<String>>>> = OnceLock::new();
    CELL.get_or_init(|| Mutex::new(None))
}

fn tray_rx() -> &'static Mutex<Option<Receiver<String>>> {
    static CELL: OnceLock<Mutex<Option<Receiver<String>>>> = OnceLock::new();
    CELL.get_or_init(|| Mutex::new(None))
}

fn tray_handle() -> &'static Mutex<Option<Tray>> {
    static CELL: OnceLock<Mutex<Option<Tray>>> = OnceLock::new();
    CELL.get_or_init(|| Mutex::new(None))
}

fn tray_menu(playing: bool) -> Vec<TrayItem> {
    vec![
        TrayItem::action("play_pause", if playing { "Pause" } else { "Play" }),
        TrayItem::action("next", "Next"),
        TrayItem::action("previous", "Previous"),
        TrayItem::Separator,
        TrayItem::action("quit", "Quit"),
    ]
}

fn tray_icon() -> TrayIcon {
    TrayIcon::from_png(TRAY_ICON_PNG)
        .unwrap_or_else(|_| TrayIcon::rgba(16, 16, vec![220u8, 40, 40, 255].repeat(16 * 16)))
}

pub fn apply_window_icon() {
    let _ = rune::set_app_icon(APP_ICON_PNG.to_vec());
}

pub fn start_desktop() {
    player::start_desktop_integration();
    if tray_handle().lock().expect("tray").is_some() {
        return;
    }
    let (tx, rx) = mpsc::channel();
    *tray_tx().lock().expect("tray tx") = Some(tx.clone());
    *tray_rx().lock().expect("tray rx") = Some(rx);
    let spec = TraySpec::new(
        "com.involvex.youtube_music_cli_rune",
        "YouTube Music",
        tray_icon(),
    )
    .tooltip("YouTube Music")
    .menu(tray_menu(false));
    if let Ok(tray) = Tray::new(spec, move |event| {
        let action = match event {
            TrayEvent::Menu(id) => id,
            TrayEvent::Activate { .. } => "play_pause".into(),
            _ => return,
        };
        let _ = tx.send(action);
    }) {
        *tray_handle().lock().expect("tray") = Some(tray);
    }
}

pub fn sync_tray(current: Option<&Track>, playing: bool) {
    let tooltip = current
        .map(|t| format!("{} — {}", t.title, t.artist_names()))
        .unwrap_or_else(|| "YouTube Music".into());
    if let Some(tray) = tray_handle().lock().expect("tray").as_ref() {
        tray.set_tooltip(tooltip);
        tray.set_menu(tray_menu(playing));
    }
}

pub fn take_tray_action() -> Option<String> {
    tray_rx()
        .lock()
        .expect("tray rx")
        .as_ref()
        .and_then(|rx| rx.try_recv().ok())
}

fn with_player<T>(f: impl FnOnce(&PlayerSession) -> T) -> Option<T> {
    let slot = cell().lock().expect("player cell");
    slot.as_ref().map(f)
}

pub fn poll() -> Option<SessionSnapshot> {
    with_player(|p| {
        let _ = p.poll_progress();
        p.snapshot()
    })
}

pub fn play_url(url: &str, title: &str) {
    ensure_player(70.0);
    let _ = with_player(|p| p.play_url(url, title));
}

pub fn play_tracks(tracks: Vec<Track>, start: usize) {
    ensure_player(70.0);
    let _ = with_player(|p| p.play_tracks(tracks, start));
    record_play();
}

pub fn play_at(index: usize) {
    ensure_player(70.0);
    let _ = with_player(|p| p.play_at(index));
    record_play();
}

fn record_play() {
    if let Some(track) = with_player(|p| p.snapshot().current).flatten() {
        let _ = HistoryStore::open().push(track.clone(), 500);
        let extra = ConfigStore::open()
            .map(|s| s.config.extra)
            .unwrap_or_default();
        ytmusic::scrobble_track(&track, &extra);
    }
}

pub fn toggle_pause() {
    let _ = with_player(|p| p.toggle_pause());
}

pub fn pause() {
    let _ = with_player(|p| p.pause());
}

pub fn resume() {
    let _ = with_player(|p| p.resume());
}

pub fn skip() {
    let _ = with_player(|p| p.skip());
}

pub fn back() {
    let _ = with_player(|p| p.back());
}

pub fn seek_to(position: f64) {
    let _ = with_player(|p| p.seek_to(position));
}

pub fn seek_by(delta: f64) -> Option<Result<(), String>> {
    with_player(|p| p.seek(delta).map_err(|err| err.to_string()))
}

pub fn set_volume(volume: f32) {
    let _ = with_player(|p| p.set_volume(volume));
}

pub fn toggle_mute() -> Option<Result<bool, String>> {
    with_player(|p| p.toggle_mute().map_err(|err| err.to_string()))
}

pub fn toggle_shuffle() {
    let _ = with_player(|p| p.toggle_shuffle());
}

pub fn cycle_repeat() {
    let _ = with_player(|p| p.cycle_repeat());
}

pub fn reload_config() {
    let _ = with_player(|p| p.reload_config());
}

pub fn add_to_queue(track: Track) {
    ensure_player(70.0);
    let _ = with_player(|p| p.add_to_queue(track));
}

pub fn insert_next(track: Track) {
    ensure_player(70.0);
    let _ = with_player(|p| p.insert_next(track));
}

pub fn remove_from_queue(index: usize) {
    let _ = with_player(|p| p.remove_from_queue(index));
}

pub fn clear_queue() {
    let _ = with_player(|p| p.clear_queue());
}

pub fn toggle_favorite(track: &Track) -> bool {
    FavoritesStore::open().toggle(track).unwrap_or(false)
}

pub fn copy_text(text: &str) -> bool {
    let mut child = if cfg!(windows) {
        std::process::Command::new("clip")
    } else if cfg!(target_os = "macos") {
        std::process::Command::new("pbcopy")
    } else {
        std::process::Command::new("xclip")
    };
    let Ok(mut spawned) = child.stdin(std::process::Stdio::piped()).spawn() else {
        return false;
    };
    if let Some(mut stdin) = spawned.stdin.take() {
        if stdin.write_all(text.as_bytes()).is_err() {
            return false;
        }
    }
    spawned.wait().map(|s| s.success()).unwrap_or(false)
}

pub fn open_path(path: &Path) {
    if cfg!(windows) {
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", &path.to_string_lossy()])
            .spawn();
    } else if cfg!(target_os = "macos") {
        let _ = std::process::Command::new("open").arg(path).spawn();
    } else {
        let _ = std::process::Command::new("xdg-open").arg(path).spawn();
    }
}

pub fn open_folder_for(path: &str) {
    let path = Path::new(path);
    let folder = if path.is_dir() {
        path
    } else {
        path.parent().unwrap_or(path)
    };
    open_path(folder);
}
