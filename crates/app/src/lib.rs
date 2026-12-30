#![forbid(unsafe_code)]

mod session;
mod view;

use rune::{AppSpec, Key, KeyEvent, Latest, Pixels, TextEdit, Tx, Waker};
use std::collections::HashMap;
use ymc_core::lyrics::Lyrics;
use ymc_core::types::{RadioStation, RepeatMode, Track};

pub use view::view;

pub const TITLE: &str = "YouTube Music";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Nav {
    Home = 0,
    Search = 1,
    Queue = 2,
    Favorites = 3,
    History = 4,
    Lyrics = 5,
    Radio = 6,
    Downloads = 7,
    Stats = 8,
    Settings = 9,
    Chat = 10,
}

impl Nav {
    pub fn from_index(index: usize) -> Self {
        match index {
            1 => Self::Search,
            2 => Self::Queue,
            3 => Self::Favorites,
            4 => Self::History,
            5 => Self::Lyrics,
            6 => Self::Radio,
            7 => Self::Downloads,
            8 => Self::Stats,
            9 => Self::Settings,
            10 => Self::Chat,
            _ => Self::Home,
        }
    }
}

pub struct State {
    pub nav: usize,
    pub query: TextEdit,
    pub chat_prompt: TextEdit,
    pub chat_reply: String,
    pub results: Vec<Track>,
    pub queue: Vec<Track>,
    pub queue_position: usize,
    pub current: Option<Track>,
    pub is_playing: bool,
    pub volume: f32,
    pub progress: f64,
    pub duration: f64,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub favorites: Vec<Track>,
    pub recent_tracks: Vec<Track>,
    pub trending_tracks: Vec<Track>,
    pub history_titles: Vec<String>,
    pub download_titles: Vec<String>,
    pub download_tracks: Vec<Track>,
    pub stats_text: String,
    pub theme: String,
    pub lyrics: Lyrics,
    pub stations: Vec<RadioStation>,
    pub status: String,
    pub art: Option<Pixels>,
    pub art_for: Option<String>,
    pub sleep_left: Option<u64>,
    pub keybindings: HashMap<String, Vec<String>>,
    pub search_job: Latest<Result<Vec<Track>, String>>,
    pub home_job: Latest<Result<Vec<Track>, String>>,
    pub lyric_job: Latest<Lyrics>,
    pub art_job: Latest<Option<(u32, u32, Vec<u8>)>>,
    pub chat_job: Latest<String>,
    pub lyric_for: Option<String>,
}

impl Default for State {
    fn default() -> Self {
        let config = store::ConfigStore::open()
            .map(|s| s.config)
            .unwrap_or_default();
        let keybindings = custom_keybindings(&config);
        Self {
            nav: 0,
            query: TextEdit::new(""),
            chat_prompt: TextEdit::new(""),
            chat_reply: String::new(),
            results: Vec::new(),
            queue: Vec::new(),
            queue_position: 0,
            current: None,
            is_playing: false,
            volume: config.volume,
            progress: 0.0,
            duration: 0.0,
            shuffle: config.shuffle,
            repeat: config.repeat,
            favorites: store::FavoritesStore::open().load().unwrap_or_default(),
            recent_tracks: store::HistoryStore::open()
                .load()
                .unwrap_or_default()
                .into_iter()
                .map(|e| e.track)
                .take(15)
                .collect(),
            trending_tracks: Vec::new(),
            history_titles: store::HistoryStore::open()
                .load()
                .unwrap_or_default()
                .into_iter()
                .take(40)
                .map(|e| format!("{} — {}", e.track.title, e.track.artist_names()))
                .collect(),
            download_titles: store::DownloadsIndex::open()
                .load()
                .unwrap_or_default()
                .into_iter()
                .map(|e| format!("{} — {}", e.track.title, e.path))
                .collect(),
            download_tracks: store::DownloadsIndex::open()
                .load()
                .unwrap_or_default()
                .into_iter()
                .map(|e| e.track)
                .collect(),
            stats_text: ymc_core::stats::share_text(&ymc_core::stats::compute_stats(
                &store::HistoryStore::open().load().unwrap_or_default(),
            )),
            theme: config.theme,
            lyrics: Lyrics::default(),
            stations: ytmusic::builtin_radio_stations(),
            status: "Ready".into(),
            art: None,
            art_for: None,
            sleep_left: sleep_left_secs(),
            keybindings,
            search_job: Latest::default(),
            home_job: Latest::default(),
            lyric_job: Latest::default(),
            art_job: Latest::default(),
            chat_job: Latest::default(),
            lyric_for: None,
        }
    }
}

fn custom_keybindings(config: &store::Config) -> HashMap<String, Vec<String>> {
    let mut map = HashMap::new();
    if let Some(value) = config.extra.get("keybindings") {
        if let Some(obj) = value.as_object() {
            for (action, spec) in obj {
                if let Some(keys) = spec.get("keys").and_then(|v| v.as_array()) {
                    map.insert(
                        action.clone(),
                        keys.iter()
                            .filter_map(|k| k.as_str().map(|s| s.to_string()))
                            .collect(),
                    );
                }
            }
        }
    }
    map
}

fn sleep_left_secs() -> Option<u64> {
    let deadline = store::sleep_deadline()?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    deadline.checked_sub(now)
}

fn setup(state: &mut State, waker: Waker) {
    state.search_job.set_waker(waker.clone());
    state.home_job.set_waker(waker.clone());
    state.lyric_job.set_waker(waker.clone());
    state.art_job.set_waker(waker.clone());
    state.chat_job.set_waker(waker);
    session::ensure_player(state.volume);
    session::start_desktop();
    player::set_url_transform(plugins::transform_stream_url);
    start_home(state);
}

fn poll(state: &mut State, _now: f64, tx: &mut Tx) -> bool {
    let mut dirty = false;
    if let Some(result) = state.search_job.take() {
        match result {
            Ok(tracks) => {
                state.results = tracks;
                state.status = format!("{} results", state.results.len());
            }
            Err(err) => state.status = err,
        }
        dirty = true;
    }
    if let Some(result) = state.home_job.take() {
        match result {
            Ok(tracks) => {
                state.trending_tracks = tracks;
                if state.nav == Nav::Home as usize {
                    state.status = format!("{} trending", state.trending_tracks.len());
                }
            }
            Err(err) => {
                if state.nav == Nav::Home as usize {
                    state.status = err;
                }
            }
        }
        dirty = true;
    }
    if let Some(lyrics) = state.lyric_job.take() {
        state.lyrics = lyrics;
        dirty = true;
    }
    if let Some(decoded) = state.art_job.take() {
        state.art = decoded.map(|(w, h, rgba)| Pixels::from_rgba(w, h, rgba));
        dirty = true;
    }
    if let Some(reply) = state.chat_job.take() {
        state.chat_reply = reply;
        dirty = true;
    }
    if let Some(action) = session::take_tray_action() {
        apply_action(state, &action, tx);
        dirty = true;
    }
    state.sleep_left = sleep_left_secs();
    if let Some(snap) = session::poll() {
        state.current = snap.current;
        state.queue = snap.queue;
        state.queue_position = snap.queue_position;
        state.is_playing = snap.is_playing;
        state.volume = snap.volume;
        state.progress = snap.progress;
        state.duration = snap.duration;
        state.shuffle = snap.shuffle;
        state.repeat = snap.repeat;
        if let Some(track) = &state.current {
            if state.lyric_for.as_deref() != Some(track.video_id.as_str()) {
                state.lyric_for = Some(track.video_id.clone());
                state.lyrics = Lyrics::default();
                let title = track.title.clone();
                let artist = track.artist_names();
                let duration = track.duration.or(Some(state.duration));
                state.lyric_job.request((title, artist, duration), |(title, artist, duration)| {
                    ytmusic::fetch_lyrics(&title, &artist, duration).unwrap_or_default()
                });
            }
            if state.art_for.as_deref() != Some(track.video_id.as_str()) {
                state.art_for = Some(track.video_id.clone());
                state.art = None;
                let video_id = track.video_id.clone();
                let thumbnail = track.thumbnail.clone();
                state.art_job.request((video_id, thumbnail), |(video_id, thumbnail)| {
                    let bytes = ytmusic::fetch_album_art(&video_id, thumbnail.as_deref()).ok()?;
                    decode_art(&bytes)
                });
            }
        }
        dirty = true;
    }
    if dirty {
        tx.instant();
    }
    dirty
}

fn decode_art(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let image = image::load_from_memory(bytes).ok()?.to_rgba8();
    Some((image.width(), image.height(), image.into_raw()))
}

fn on_key(state: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    let token = key_token(event);
    if token.is_empty() {
        return false;
    }
    for (action, _) in ymc_core::keybindings::default_keybindings() {
        let keys = ymc_core::keybindings::resolve_keybinding(action, Some(&state.keybindings));
        if keys.iter().any(|k| k == &token) {
            apply_action(state, action, tx);
            return true;
        }
    }
    false
}

fn key_token(event: &KeyEvent) -> String {
    let base = match &event.key {
        Key::Text(text) if text == " " => " ".to_string(),
        Key::Text(text) => text.to_ascii_lowercase(),
        Key::Left => "left".into(),
        Key::Right => "right".into(),
        Key::Escape => "escape".into(),
        _ => return String::new(),
    };
    if event.mods.shift && base != " " {
        format!("shift+{base}")
    } else {
        base
    }
}

fn apply_action(state: &mut State, action: &str, tx: &mut Tx) {
    match action {
        "quit" => tx.close_window(),
        "search" => state.nav = Nav::Search as usize,
        "play_pause" => session::toggle_pause(),
        "next" => session::skip(),
        "previous" => session::back(),
        "volume_up" => {
            state.volume = (state.volume + 5.0).min(100.0);
            session::set_volume(state.volume);
        }
        "volume_down" => {
            state.volume = (state.volume - 5.0).max(0.0);
            session::set_volume(state.volume);
        }
        "shuffle" => session::toggle_shuffle(),
        "repeat" => session::cycle_repeat(),
        "toggle_favorite" => {
            if let Some(track) = state.current.clone() {
                session::toggle_favorite(&track);
                state.favorites = store::FavoritesStore::open().load().unwrap_or_default();
            }
        }
        "favorites_view" => state.nav = Nav::Favorites as usize,
        "history" => state.nav = Nav::History as usize,
        "settings" => state.nav = Nav::Settings as usize,
        "stats" => state.nav = Nav::Stats as usize,
        "lyrics" => state.nav = Nav::Lyrics as usize,
        "ai_chat" => state.nav = Nav::Chat as usize,
        "help" => state.status = "Space play/pause · n next · b back · / search · l lyrics".into(),
        _ => {}
    }
}

pub fn desktop_spec() -> AppSpec<State> {
    AppSpec::<State> {
        setup: Some(setup),
        poll: Some(poll),
        on_key: Some(on_key),
        min_size: Some((880.0, 560.0)),
        ..AppSpec::new(TITLE, (1100.0, 720.0), State::default, view::view)
    }
}

pub fn start_search(state: &mut State) {
    let query = state.query.text.trim().to_string();
    if query.is_empty() {
        return;
    }
    state.status = "Searching…".into();
    state.search_job.request(query, |q| {
        ytmusic::default_api()
            .search(&q)
            .map(|r| r.songs())
            .map_err(|e| e.to_string())
    });
}

pub fn start_home(state: &mut State) {
    state.recent_tracks = store::HistoryStore::open()
        .load()
        .unwrap_or_default()
        .into_iter()
        .map(|e| e.track)
        .take(15)
        .collect();
    state.favorites = store::FavoritesStore::open().load().unwrap_or_default();
    if state.trending_tracks.is_empty() {
        state.status = "Loading trending…".into();
    }
    state.home_job.request((), |_| {
        ytmusic::InnertubeApi::new(store::AuthStore::open().cookie())
            .and_then(|api| api.get_trending())
            .map_err(|e| e.to_string())
    });
}

pub fn start_chat(state: &mut State) {
    let prompt = state.chat_prompt.text.trim().to_string();
    if prompt.is_empty() {
        return;
    }
    state.chat_reply = "Thinking…".into();
    state.chat_job.request(prompt, |prompt| {
        ytmusic::llm_chat(&prompt).unwrap_or_else(|e| e.to_string())
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    #[test]
    fn shell_renders_toolbar_sidebar_transport_and_queue() {
        let mut rt = Runtime::new(State::default(), view::view, (1100.0, 720.0), Env::new(true, 2.0));
        rt.frame(0.0);
        assert!(rt.find("toolbar").is_some());
        assert!(rt.find("sidebar").is_some());
        assert!(rt.find("content").is_some());
        assert!(rt.find("transport").is_some());
        assert!(rt.find("queue-pane").is_some());
        assert!(rt.find("home-recent").is_some() || rt.find("home-favorites").is_some() || rt.find("home-trending").is_some());
    }

    #[test]
    fn tapping_search_nav_selects_search() {
        let mut rt = Runtime::new(State::default(), view::view, (1100.0, 720.0), Env::new(true, 2.0));
        rt.frame(0.0);
        let (x, y) = rt.find("nav-search").expect("nav-search");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.nav, Nav::Search as usize);
        assert!(rt.find("search-input").is_some());
    }

    #[test]
    fn home_is_not_the_search_tab() {
        let mut state = State::default();
        state.recent_tracks = vec![Track::from_id("recent1")];
        state.favorites = vec![Track::from_id("fav1")];
        state.trending_tracks = vec![Track::from_id("trend1")];
        let mut rt = Runtime::new(state, view::view, (1100.0, 720.0), Env::new(true, 2.0));
        rt.frame(0.0);
        assert_eq!(rt.state.nav, Nav::Home as usize);
        assert!(rt.find("home-recent").is_some());
        assert!(rt.find("home-favorites").is_some());
        assert!(rt.find("home-trending").is_some());
        assert!(rt.find("search-input").is_none());
        let (x, y) = rt.find("nav-search").expect("nav-search");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(rt.find("search-input").is_some());
        assert!(rt.find("home-recent").is_none());
    }

    #[test]
    fn player_bar_stays_on_every_nav_with_long_lists() {
        let tracks: Vec<Track> = (0..200).map(|i| Track::from_id(format!("id{i}"))).collect();
        for nav in 0..=10 {
            let mut state = State::default();
            state.nav = nav;
            state.results = tracks.clone();
            state.favorites = tracks.clone();
            state.recent_tracks = tracks.clone();
            state.trending_tracks = tracks.clone();
            state.queue = tracks.clone();
            state.download_tracks = tracks.clone();
            state.download_titles = tracks.iter().map(|t| t.title.clone()).collect();
            state.history_titles = tracks.iter().map(|t| t.title.clone()).collect();
            let mut rt = Runtime::new(state, view::view, (1100.0, 720.0), Env::new(true, 2.0));
            rt.frame(0.0);
            assert!(rt.find("transport").is_some(), "transport missing on nav {nav}");
            assert!(rt.find("btn-play").is_some(), "btn-play missing on nav {nav}");
        }
    }

    #[test]
    fn tapping_queue_and_play_keys() {
        let mut rt = Runtime::new(State::default(), view::view, (1100.0, 720.0), Env::new(true, 2.0));
        rt.frame(0.0);
        assert!(rt.find("btn-play").is_some());
        assert!(rt.find("btn-next").is_some());
        assert!(rt.find("btn-prev").is_some());
        let (x, y) = rt.find("nav-queue").expect("nav-queue");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.nav, Nav::Queue as usize);
    }
}
