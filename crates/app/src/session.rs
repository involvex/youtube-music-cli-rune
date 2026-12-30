use player::{PlayerSession, SessionSnapshot};
use rune::{Tray, TrayEvent, TrayIcon, TrayItem, TraySpec};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, OnceLock};
use store::{ConfigStore, FavoritesStore, HistoryStore};
use ymc_core::types::Track;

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

pub fn start_desktop() {
    player::start_desktop_integration();
    if tray_handle().lock().expect("tray").is_some() {
        return;
    }
    let (tx, rx) = mpsc::channel();
    *tray_tx().lock().expect("tray tx") = Some(tx.clone());
    *tray_rx().lock().expect("tray rx") = Some(rx);
    let rgba = vec![220u8, 40, 40, 255].repeat(16 * 16);
    let spec = TraySpec::new("com.involvex.youtube_music_cli_rune", "YouTube Music", TrayIcon::rgba(16, 16, rgba))
        .tooltip("YouTube Music")
        .menu(vec![
            TrayItem::action("play_pause", "Play / Pause"),
            TrayItem::action("next", "Next"),
            TrayItem::action("previous", "Previous"),
            TrayItem::Separator,
            TrayItem::action("quit", "Quit"),
        ]);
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
    if let Some(track) = with_player(|p| p.snapshot().current).flatten() {
        let _ = HistoryStore::open().push(track.clone(), 500);
        let extra = ConfigStore::open()
            .map(|s| s.config.extra)
            .unwrap_or_default();
        ytmusic::scrobble_track(&track, &extra);
        let _ = ytmusic::fetch_album_art(&track.video_id, track.thumbnail.as_deref());
    }
}

pub fn toggle_pause() {
    let _ = with_player(|p| p.toggle_pause());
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

pub fn set_volume(volume: f32) {
    let _ = with_player(|p| p.set_volume(volume));
}

pub fn toggle_shuffle() {
    let _ = with_player(|p| p.toggle_shuffle());
}

pub fn cycle_repeat() {
    let _ = with_player(|p| p.cycle_repeat());
}

pub fn toggle_favorite(track: &Track) -> bool {
    FavoritesStore::open().toggle(track).unwrap_or(false)
}
