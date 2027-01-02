#![forbid(unsafe_code)]

mod session;
mod view;

use player::SessionSnapshot;
use rune::{AppSpec, Key, KeyEvent, Latest, MediaKey, Pixels, TextEdit, Tx, Waker};
use std::collections::{HashMap, HashSet, VecDeque};
use std::time::Duration;
use store::{Config, DownloadEntry};
use ymc_core::lyrics::Lyrics;
use ymc_core::smart::{apply_smart_rule, HistoryEntry, SmartRule};
use ymc_core::stats::{compute_stats_since, ListeningStats};
use ymc_core::types::{Album, Artist, Playlist, RadioStation, RepeatMode, SearchHit, Track};

pub use view::view;

pub const TITLE: &str = "YouTube Music";
pub const LIST_PAGE: usize = 60;
pub const ROW_ART_CAP: usize = 512;
pub const RANDOM_QUERIES: &[&str] = &[
    "top hits 2024",
    "popular songs",
    "trending music",
    "chill vibes",
    "rock classics",
    "indie hits",
    "hip hop bangers",
    "electronic dance",
    "acoustic favorites",
    "feel good music",
    "jazz essentials",
    "r&b hits",
    "summer songs",
];
pub const THEMES: &[&str] = &[
    "dark",
    "light",
    "midnight",
    "matrix",
    "dracula",
    "nord",
    "solarized",
    "catppuccin",
    "custom",
];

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
    Playlists = 11,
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
            11 => Self::Playlists,
            _ => Self::Home,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchFilter {
    Songs,
    Albums,
    Artists,
    Playlists,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StatsRange {
    Week,
    Month,
    Year,
    All,
}

impl StatsRange {
    pub fn since_ms(self) -> Option<i64> {
        let now = now_ms();
        match self {
            Self::Week => Some(now - 7 * 24 * 60 * 60 * 1000),
            Self::Month => Some(now - 30 * 24 * 60 * 60 * 1000),
            Self::Year => Some(now - 365 * 24 * 60 * 60 * 1000),
            Self::All => None,
        }
    }
}

#[derive(Clone)]
pub struct PluginRow {
    pub id: String,
    pub name: String,
    pub enabled: bool,
}

#[derive(Clone, Default)]
pub struct SearchBuckets {
    pub songs: Vec<Track>,
    pub albums: Vec<Album>,
    pub artists: Vec<Artist>,
    pub playlists: Vec<Playlist>,
}

#[derive(Clone)]
pub enum RowArtResult {
    Ready(u32, u32, Vec<u8>),
    FetchFailed,
    DecodeFailed,
}

pub struct State {
    pub nav: usize,
    pub query: TextEdit,
    pub chat_prompt: TextEdit,
    pub chat_reply: String,
    pub results: Vec<Track>,
    pub search: SearchBuckets,
    pub search_filter: SearchFilter,
    pub search_history: Vec<String>,
    pub queue: Vec<Track>,
    pub queue_position: usize,
    pub current: Option<Track>,
    pub is_playing: bool,
    pub volume: f32,
    pub muted: bool,
    pub progress: f64,
    pub duration: f64,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub favorites: Vec<Track>,
    pub favorite_ids: HashSet<String>,
    pub recent_tracks: Vec<Track>,
    pub trending_tracks: Vec<Track>,
    pub new_release_tracks: Vec<Track>,
    pub ai_playlist_tracks: Vec<Track>,
    pub history_rows: Vec<(Track, String)>,
    pub download_entries: Vec<DownloadEntry>,
    pub download_tracks: Vec<Track>,
    pub stats: ListeningStats,
    pub stats_text: String,
    pub stats_range: StatsRange,
    pub favorites_count: usize,
    pub downloads_count: usize,
    pub theme: String,
    pub lyrics: Lyrics,
    pub stations: Vec<RadioStation>,
    pub live_stations: Vec<RadioStation>,
    pub radio_results: Vec<RadioStation>,
    pub recent_stations: Vec<RadioStation>,
    pub radio_tracks: Vec<Track>,
    pub radio_query: TextEdit,
    pub status: String,
    pub art: Option<Pixels>,
    pub app_icon: Option<Pixels>,
    pub art_for: Option<String>,
    pub row_art: HashMap<String, Pixels>,
    pub row_art_order: VecDeque<String>,
    pub row_art_tried: HashSet<String>,
    pub row_art_attempts: HashMap<String, u8>,
    pub local_playlists: Vec<Playlist>,
    pub library_playlists: Vec<Playlist>,
    pub library_loaded: bool,
    pub selected_playlist: Option<Playlist>,
    pub selected_is_local: bool,
    pub detail_for: Option<String>,
    pub playlist_delete_armed: bool,
    pub playlist_name_edit: TextEdit,
    pub playlist_url_edit: TextEdit,
    pub playlist_add_edit: TextEdit,
    pub sleep_left: Option<u64>,
    pub keybindings: HashMap<String, Vec<String>>,
    pub sidebar_open: bool,
    pub queue_open: bool,
    pub queue_user_set: bool,
    pub list_limit: usize,
    pub last_nav: usize,
    pub history_stamp: String,
    pub history_sig: Option<(u64, u64)>,
    pub last_sleep_poll: f64,
    pub stream_quality: String,
    pub audio_normalization: bool,
    pub gapless_playback: bool,
    pub crossfade_duration: f32,
    pub volume_fade_duration: f32,
    pub equalizer_preset: String,
    pub prefer_local_playback: bool,
    pub subtitles_enabled: bool,
    pub downloads_enabled: bool,
    pub download_directory: TextEdit,
    pub download_format: String,
    pub download_target: TextEdit,
    pub cookies_path: TextEdit,
    pub cookies_browser: TextEdit,
    pub llm_enabled: bool,
    pub llm_endpoint: TextEdit,
    pub llm_key: TextEdit,
    pub mpv_path: TextEdit,
    pub mpv_resolved: String,
    pub mpv_extra_args: TextEdit,
    pub proxy: TextEdit,
    pub account_label: String,
    pub signed_in: bool,
    pub doctor_text: String,
    pub log_tail: String,
    pub backups: Vec<String>,
    pub plugins: Vec<PluginRow>,
    pub search_job: Latest<Result<SearchBuckets, String>>,
    pub home_job: Latest<Result<Vec<Track>, String>>,
    pub new_releases_job: Latest<Result<Vec<Track>, String>>,
    pub ai_playlist_job: Latest<Result<Vec<Track>, String>>,
    pub random_song_job: Latest<Result<Vec<Track>, String>>,
    pub lyric_job: Latest<Lyrics>,
    pub art_job: Latest<Option<(u32, u32, Vec<u8>)>>,
    pub row_art_job: Latest<Vec<(String, RowArtResult)>>,
    pub chat_job: Latest<String>,
    pub radio_job: Latest<Result<Vec<RadioStation>, String>>,
    pub radio_tracks_job: Latest<Result<Vec<Track>, String>>,
    pub playlist_job: Latest<Result<Playlist, String>>,
    pub download_job: Latest<Result<String, String>>,
    pub account_job: Latest<String>,
    pub library_job: Latest<Result<Vec<Playlist>, String>>,
    pub import_job: Latest<Result<Playlist, String>>,
    pub add_track_job: Latest<Result<Track, String>>,
    pub lyric_for: Option<String>,
}

impl Default for State {
    fn default() -> Self {
        let config = store::ConfigStore::open()
            .map(|s| s.config)
            .unwrap_or_default();
        let keybindings = custom_keybindings(&config);
        let favorites = store::FavoritesStore::open().load().unwrap_or_default();
        let history = store::HistoryStore::open().load().unwrap_or_default();
        let downloads = store::DownloadsIndex::open().load().unwrap_or_default();
        let (llm_endpoint, llm_key) = llm_fields(&config);
        let mut state = Self {
            nav: 0,
            query: TextEdit::new(""),
            chat_prompt: TextEdit::new(""),
            chat_reply: String::new(),
            results: Vec::new(),
            search: SearchBuckets::default(),
            search_filter: SearchFilter::Songs,
            search_history: config.search_history.clone(),
            queue: Vec::new(),
            queue_position: 0,
            current: None,
            is_playing: false,
            volume: config.volume,
            muted: false,
            progress: 0.0,
            duration: 0.0,
            shuffle: config.shuffle,
            repeat: config.repeat,
            favorite_ids: favorite_id_set(&favorites),
            favorites_count: favorites.len(),
            favorites,
            recent_tracks: history.iter().map(|e| e.track.clone()).take(15).collect(),
            trending_tracks: Vec::new(),
            new_release_tracks: Vec::new(),
            ai_playlist_tracks: Vec::new(),
            history_rows: history
                .iter()
                .map(|e| (e.track.clone(), e.played_at.clone()))
                .collect(),
            download_tracks: downloads.iter().map(|e| e.track.clone()).collect(),
            downloads_count: downloads.len(),
            download_entries: downloads,
            stats: ListeningStats::default(),
            stats_text: String::new(),
            stats_range: StatsRange::All,
            theme: config.theme.clone(),
            lyrics: Lyrics::default(),
            stations: ytmusic::builtin_radio_stations(),
            live_stations: ytmusic::builtin_live_streams(),
            radio_results: Vec::new(),
            recent_stations: store::RadioHistoryStore::open().load().unwrap_or_default(),
            radio_tracks: Vec::new(),
            radio_query: TextEdit::new(""),
            status: "Ready".into(),
            art: None,
            app_icon: decode_art(include_bytes!("../../../assets/icon-32.png"))
                .map(|(w, h, rgba)| Pixels::from_rgba(w, h, rgba)),
            art_for: None,
            row_art: HashMap::new(),
            row_art_order: VecDeque::new(),
            row_art_tried: HashSet::new(),
            row_art_attempts: HashMap::new(),
            local_playlists: store::PlaylistsStore::open().load().unwrap_or_default(),
            library_playlists: Vec::new(),
            library_loaded: false,
            selected_playlist: None,
            selected_is_local: false,
            detail_for: None,
            playlist_delete_armed: false,
            playlist_name_edit: TextEdit::new(""),
            playlist_url_edit: TextEdit::new(""),
            playlist_add_edit: TextEdit::new(""),
            sleep_left: sleep_left_secs(),
            keybindings,
            sidebar_open: true,
            queue_open: true,
            queue_user_set: false,
            list_limit: LIST_PAGE,
            last_nav: 0,
            history_stamp: history
                .first()
                .map(|e| e.played_at.clone())
                .unwrap_or_default(),
            history_sig: store::HistoryStore::open().signature(),
            last_sleep_poll: 0.0,
            stream_quality: config
                .stream_quality
                .clone()
                .unwrap_or_else(|| "high".into()),
            audio_normalization: config.audio_normalization.unwrap_or(false),
            gapless_playback: config.gapless_playback.unwrap_or(true),
            crossfade_duration: config.crossfade_duration.unwrap_or(0.0),
            volume_fade_duration: config.volume_fade_duration.unwrap_or(0.0),
            equalizer_preset: ymc_core::canonical_equalizer_preset(
                config.equalizer_preset.as_deref().unwrap_or("flat"),
            )
            .to_string(),
            prefer_local_playback: config.prefer_local_playback.unwrap_or(true),
            subtitles_enabled: config.subtitles_enabled.unwrap_or(false),
            downloads_enabled: config.downloads_enabled.unwrap_or(false),
            download_directory: TextEdit::new(config.download_directory.clone().unwrap_or_else(
                || {
                    store::config_dir()
                        .join("downloads")
                        .to_string_lossy()
                        .into()
                },
            )),
            download_format: config
                .download_format
                .clone()
                .unwrap_or_else(|| "mp3".into()),
            download_target: TextEdit::new(""),
            cookies_path: TextEdit::new(config.cookies_file.clone().unwrap_or_default()),
            cookies_browser: TextEdit::new(
                config
                    .cookies_from_browser
                    .clone()
                    .unwrap_or_else(|| "chrome".into()),
            ),
            llm_enabled: config.llm_enabled.unwrap_or(false),
            llm_endpoint: TextEdit::new(llm_endpoint),
            llm_key: TextEdit::new(llm_key),
            mpv_path: TextEdit::new(config.mpv_path.clone().unwrap_or_default()),
            mpv_resolved: resolved_mpv_label(&config),
            mpv_extra_args: TextEdit::new(config.mpv_extra_args.clone().unwrap_or_default()),
            proxy: TextEdit::new(config.proxy.clone().unwrap_or_default()),
            account_label: account_label(),
            signed_in: store::AuthStore::open().cookie().is_some(),
            doctor_text: String::new(),
            log_tail: store::log_tail(40).unwrap_or_default(),
            backups: backup_names(),
            plugins: plugin_rows(),
            search_job: Latest::default(),
            home_job: Latest::default(),
            new_releases_job: Latest::default(),
            ai_playlist_job: Latest::default(),
            random_song_job: Latest::default(),
            lyric_job: Latest::default(),
            art_job: Latest::default(),
            row_art_job: Latest::default(),
            chat_job: Latest::default(),
            radio_job: Latest::default(),
            radio_tracks_job: Latest::default(),
            playlist_job: Latest::default(),
            download_job: Latest::default(),
            account_job: Latest::default(),
            library_job: Latest::default(),
            import_job: Latest::default(),
            add_track_job: Latest::default(),
            lyric_for: None,
        };
        recompute_stats(&mut state);
        state
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn now_nanos() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0)
}

pub fn pick_random_index(len: usize, seed: u64) -> Option<usize> {
    if len == 0 {
        None
    } else {
        Some((seed as usize) % len)
    }
}

fn favorite_id_set(favorites: &[Track]) -> HashSet<String> {
    favorites.iter().map(|t| t.video_id.clone()).collect()
}

fn llm_fields(config: &Config) -> (String, String) {
    let llm = config.extra.get("llm");
    let endpoint = llm
        .and_then(|v| v.get("endpoint"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let key = llm
        .and_then(|v| v.get("apiKey"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    (endpoint, key)
}

fn resolved_mpv_label(config: &Config) -> String {
    player::resolve_mpv(config)
        .map(|r| r.path.display().to_string())
        .unwrap_or_else(|e| e.to_string())
}

fn account_label() -> String {
    match store::AuthStore::open().load().ok().flatten() {
        Some(creds) if creds.cookie.is_some() => creds
            .display_name
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| "Signed in".into()),
        _ => "Not signed in".into(),
    }
}

fn backup_names() -> Vec<String> {
    store::list_backups()
        .into_iter()
        .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .collect()
}

fn plugin_rows() -> Vec<PluginRow> {
    plugins::list_plugins()
        .into_iter()
        .map(|p| PluginRow {
            enabled: plugins::is_enabled(&p.id),
            id: p.id,
            name: if p.name.is_empty() {
                "plugin".into()
            } else {
                p.name
            },
        })
        .collect()
}

fn custom_keybindings(config: &Config) -> HashMap<String, Vec<String>> {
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

fn buckets_from_hits(hits: Vec<SearchHit>) -> SearchBuckets {
    let mut buckets = SearchBuckets::default();
    for hit in hits {
        match hit {
            SearchHit::Song(track) => buckets.songs.push(track),
            SearchHit::Album(album) => buckets.albums.push(album),
            SearchHit::Artist(artist) => buckets.artists.push(artist),
            SearchHit::Playlist(playlist) => buckets.playlists.push(playlist),
        }
    }
    buckets
}

fn remember_row_art(state: &mut State, id: String, pixels: Pixels) {
    if !state.row_art.contains_key(&id) {
        state.row_art_order.push_back(id.clone());
    }
    state.row_art.insert(id, pixels);
}

fn row_art_keep(state: &State) -> HashSet<String> {
    let mut keep = HashSet::new();
    for track in visible_tracks(state) {
        keep.insert(track.video_id.clone());
    }
    for track in &state.queue {
        keep.insert(track.video_id.clone());
    }
    if let Some(track) = &state.current {
        keep.insert(track.video_id.clone());
    }
    keep
}

fn trim_row_art(state: &mut State, keep: &HashSet<String>) {
    while state.row_art.len() > ROW_ART_CAP {
        let evict_at = state
            .row_art_order
            .iter()
            .position(|id| !keep.contains(id))
            .or_else(|| {
                if state.row_art_order.is_empty() {
                    None
                } else {
                    Some(0)
                }
            });
        let Some(idx) = evict_at else {
            break;
        };
        let Some(id) = state.row_art_order.remove(idx) else {
            break;
        };
        if state.row_art.remove(&id).is_none() {
            continue;
        }
        state.row_art_tried.remove(&id);
        state.row_art_attempts.remove(&id);
    }
}

fn progress_quantum(progress: f64) -> i64 {
    (progress * 4.0).round() as i64
}

fn snapshot_changed(state: &State, snap: &SessionSnapshot) -> bool {
    state.current != snap.current
        || state.queue != snap.queue
        || state.queue_position != snap.queue_position
        || state.is_playing != snap.is_playing
        || state.volume != snap.volume
        || state.muted != snap.muted
        || state.duration != snap.duration
        || state.shuffle != snap.shuffle
        || state.repeat != snap.repeat
        || progress_quantum(snap.progress) != progress_quantum(state.progress)
}

pub fn refresh_library(state: &mut State) {
    let store = store::HistoryStore::open();
    let history = store.load().unwrap_or_default();
    state.history_sig = store.signature();
    state.history_stamp = history
        .first()
        .map(|e| e.played_at.clone())
        .unwrap_or_default();
    state.recent_tracks = history.iter().map(|e| e.track.clone()).take(15).collect();
    state.history_rows = history
        .iter()
        .map(|e| (e.track.clone(), e.played_at.clone()))
        .collect();
    state.favorites = store::FavoritesStore::open().load().unwrap_or_default();
    state.favorite_ids = favorite_id_set(&state.favorites);
    state.favorites_count = state.favorites.len();
    state.download_entries = store::DownloadsIndex::open().load().unwrap_or_default();
    state.download_tracks = state
        .download_entries
        .iter()
        .map(|e| e.track.clone())
        .collect();
    state.downloads_count = state.download_entries.len();
    state.recent_stations = store::RadioHistoryStore::open().load().unwrap_or_default();
    state.local_playlists = store::PlaylistsStore::open().load().unwrap_or_default();
    if state.selected_is_local {
        if let Some(id) = state
            .selected_playlist
            .as_ref()
            .map(|playlist| playlist.playlist_id.clone())
        {
            if let Some(fresh) = state
                .local_playlists
                .iter()
                .find(|playlist| playlist.playlist_id == id)
                .cloned()
            {
                state.selected_playlist = Some(fresh);
            }
        }
    }
    recompute_stats(state);
}

pub fn recompute_stats(state: &mut State) {
    let entries: Vec<HistoryEntry> = state
        .history_rows
        .iter()
        .map(|(track, played_at)| HistoryEntry {
            track: track.clone(),
            played_at: played_at.clone(),
        })
        .collect();
    state.stats = compute_stats_since(&entries, state.stats_range.since_ms());
    state.stats_text = ymc_core::stats::share_text(&state.stats);
}

pub fn save_settings(state: &mut State) {
    let Ok(mut store) = store::ConfigStore::open() else {
        state.status = "Could not open config.json".into();
        return;
    };
    if !THEMES.contains(&state.theme.as_str()) {
        state.theme = "dark".into();
    }
    store.config.theme = state.theme.clone();
    store.config.volume = state.volume.clamp(0.0, 100.0);
    store.config.shuffle = state.shuffle;
    store.config.repeat = state.repeat;
    store.config.stream_quality = Some(state.stream_quality.clone());
    store.config.audio_normalization = Some(state.audio_normalization);
    store.config.gapless_playback = Some(state.gapless_playback);
    store.config.crossfade_duration = Some(state.crossfade_duration.max(0.0));
    store.config.volume_fade_duration = Some(state.volume_fade_duration.max(0.0));
    store.config.equalizer_preset = Some(state.equalizer_preset.clone());
    store.config.prefer_local_playback = Some(state.prefer_local_playback);
    store.config.subtitles_enabled = Some(state.subtitles_enabled);
    store.config.downloads_enabled = Some(state.downloads_enabled);
    store.config.download_directory = Some(state.download_directory.text.trim().to_string());
    store.config.download_format = Some(state.download_format.clone());
    store.config.cookies_file = nonempty(&state.cookies_path.text);
    store.config.cookies_from_browser = nonempty(&state.cookies_browser.text);
    store.config.llm_enabled = Some(state.llm_enabled);
    store.config.mpv_path = nonempty(&state.mpv_path.text);
    store.config.mpv_extra_args = nonempty(&state.mpv_extra_args.text);
    store.config.proxy = nonempty(&state.proxy.text);
    store.config.search_history = state.search_history.clone();
    let mut llm = store
        .config
        .extra
        .get("llm")
        .cloned()
        .unwrap_or_else(|| serde_json::json!({}));
    if let Some(obj) = llm.as_object_mut() {
        obj.insert(
            "endpoint".into(),
            serde_json::Value::String(state.llm_endpoint.text.trim().to_string()),
        );
        if !state.llm_key.text.trim().is_empty() {
            obj.insert(
                "apiKey".into(),
                serde_json::Value::String(state.llm_key.text.trim().to_string()),
            );
        }
    }
    store.config.extra.insert("llm".into(), llm);
    match store.save() {
        Ok(()) => {
            session::reload_config();
            session::set_volume(store.config.volume);
            state.volume = store.config.volume;
            state.mpv_resolved = resolved_mpv_label(&store.config);
            state.status = "Settings saved".into();
        }
        Err(err) => state.status = err.to_string(),
    }
}

fn nonempty(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn remember_search(state: &mut State, query: &str) {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return;
    }
    state.search_history.retain(|q| q != trimmed);
    state.search_history.insert(0, trimmed.to_string());
    state.search_history.truncate(100);
    if let Ok(mut store) = store::ConfigStore::open() {
        store.config.search_history = state.search_history.clone();
        let _ = store.save();
    }
}

fn setup(state: &mut State, waker: Waker) {
    state.search_job.set_waker(waker.clone());
    state.home_job.set_waker(waker.clone());
    state.new_releases_job.set_waker(waker.clone());
    state.ai_playlist_job.set_waker(waker.clone());
    state.random_song_job.set_waker(waker.clone());
    state.lyric_job.set_waker(waker.clone());
    state.art_job.set_waker(waker.clone());
    state.row_art_job.set_waker(waker.clone());
    state.chat_job.set_waker(waker.clone());
    state.radio_job.set_waker(waker.clone());
    state.radio_tracks_job.set_waker(waker.clone());
    state.playlist_job.set_waker(waker.clone());
    state.download_job.set_waker(waker.clone());
    state.account_job.set_waker(waker.clone());
    state.library_job.set_waker(waker.clone());
    state.import_job.set_waker(waker.clone());
    state.add_track_job.set_waker(waker);
    session::ensure_player(state.volume);
    session::start_desktop();
    session::apply_window_icon();
    player::set_url_transform(plugins::transform_stream_url);
    start_home(state);
}

fn poll(state: &mut State, now: f64, tx: &mut Tx) -> bool {
    let mut dirty = false;
    if state.nav != state.last_nav {
        state.last_nav = state.nav;
        state.list_limit = LIST_PAGE;
        refresh_library(state);
        if state.nav == Nav::Settings as usize {
            state.log_tail = store::log_tail(40).unwrap_or_default();
            state.backups = backup_names();
            state.plugins = plugin_rows();
            state.account_label = account_label();
            state.signed_in = store::AuthStore::open().cookie().is_some();
        }
        if state.nav == Nav::Playlists as usize
            && state.signed_in
            && !state.library_loaded
            && !state.library_job.is_pending()
        {
            start_library_playlists(state);
        }
        dirty = true;
    }
    if let Some(result) = state.search_job.take() {
        match result {
            Ok(buckets) => {
                state.results = buckets.songs.clone();
                state.search = buckets;
                state.status = format!("{} songs", state.results.len());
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
    if let Some(result) = state.new_releases_job.take() {
        match result {
            Ok(tracks) => {
                state.new_release_tracks = tracks;
                if state.nav == Nav::Home as usize {
                    state.status = format!(
                        "{} trending, {} new releases",
                        state.trending_tracks.len(),
                        state.new_release_tracks.len()
                    );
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
    if let Some(result) = state.ai_playlist_job.take() {
        match result {
            Ok(tracks) => {
                let count = tracks.len();
                state.ai_playlist_tracks = tracks;
                refresh_library(state);
                state.status = format!("AI playlist ready ({count} tracks)");
            }
            Err(err) => state.status = err,
        }
        dirty = true;
    }
    if let Some(result) = state.random_song_job.take() {
        match result {
            Ok(tracks) => {
                if let Some(index) = pick_random_index(tracks.len(), now_nanos()) {
                    session::play_tracks(tracks, index);
                    refresh_library(state);
                    state.status = "Playing a random song".into();
                } else {
                    state.status = "No random song found".into();
                }
            }
            Err(err) => state.status = err,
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
    if let Some(rows) = state.row_art_job.take() {
        for (id, result) in rows {
            match result {
                RowArtResult::Ready(w, h, rgba) => {
                    state.row_art_tried.insert(id.clone());
                    state.row_art_attempts.remove(&id);
                    remember_row_art(state, id, Pixels::from_rgba(w, h, rgba));
                }
                RowArtResult::FetchFailed => {
                    let attempts = state.row_art_attempts.entry(id.clone()).or_insert(0);
                    *attempts = attempts.saturating_add(1);
                    if *attempts >= 3 {
                        state.row_art_tried.insert(id);
                    }
                }
                RowArtResult::DecodeFailed => {
                    let _ = store::remove_album_art(&id);
                    state.row_art_tried.insert(id);
                }
            }
        }
        let keep = row_art_keep(state);
        trim_row_art(state, &keep);
        dirty = true;
    }
    if let Some(reply) = state.chat_job.take() {
        state.chat_reply = reply;
        dirty = true;
    }
    if let Some(result) = state.radio_job.take() {
        match result {
            Ok(stations) => {
                state.radio_results = stations;
                state.status = format!("{} stations", state.radio_results.len());
            }
            Err(err) => state.status = err,
        }
        dirty = true;
    }
    if let Some(result) = state.radio_tracks_job.take() {
        match result {
            Ok(tracks) => {
                state.radio_tracks = tracks.clone();
                if !tracks.is_empty() {
                    session::play_tracks(tracks, 0);
                    refresh_library(state);
                }
                state.status = format!("{} radio tracks", state.radio_tracks.len());
            }
            Err(err) => state.status = err,
        }
        dirty = true;
    }
    if let Some(result) = state.playlist_job.take() {
        match result {
            Ok(playlist) => {
                if state.detail_for.as_deref() == Some(playlist.playlist_id.as_str()) {
                    state.selected_playlist = Some(playlist.clone());
                    state.selected_is_local = false;
                    state.status = if playlist.tracks.is_empty() {
                        "Playlist is empty".into()
                    } else {
                        format!("{} tracks", playlist.tracks.len())
                    };
                }
            }
            Err(err) => {
                if state.detail_for.is_some() {
                    state.status = err;
                }
            }
        }
        dirty = true;
    }
    if let Some(result) = state.library_job.take() {
        match result {
            Ok(playlists) => {
                state.library_playlists = playlists;
                state.library_loaded = true;
            }
            Err(err) => {
                state.library_loaded = true;
                state.status = err;
            }
        }
        dirty = true;
    }
    if let Some(result) = state.import_job.take() {
        match result {
            Ok(playlist) => match store::PlaylistsStore::open().upsert(&playlist) {
                Ok(()) => {
                    refresh_library(state);
                    select_local_playlist(state, &playlist.playlist_id);
                    state.status = format!("Imported {}", playlist.name);
                }
                Err(err) => state.status = err.to_string(),
            },
            Err(err) => state.status = err,
        }
        dirty = true;
    }
    if let Some(result) = state.add_track_job.take() {
        match result {
            Ok(track) => add_fetched_track(state, track),
            Err(err) => state.status = err,
        }
        dirty = true;
    }
    if let Some(result) = state.download_job.take() {
        match result {
            Ok(path) => {
                state.status = format!("Downloaded {path}");
                refresh_library(state);
            }
            Err(err) => state.status = err,
        }
        dirty = true;
    }
    if let Some(label) = state.account_job.take() {
        state.account_label = label;
        dirty = true;
    }
    if let Some(action) = session::take_tray_action() {
        apply_action(state, &action, tx);
        dirty = true;
    }
    if now - state.last_sleep_poll >= 1.0 {
        state.last_sleep_poll = now;
        let next = sleep_left_secs();
        if next != state.sleep_left {
            state.sleep_left = next;
            dirty = true;
        }
    }
    if let Some(snap) = session::poll() {
        if snapshot_changed(state, &snap) {
            let current_changed = state.current != snap.current;
            let playing_changed = state.is_playing != snap.is_playing;
            state.current = snap.current;
            state.queue = snap.queue;
            state.queue_position = snap.queue_position;
            state.is_playing = snap.is_playing;
            state.volume = snap.volume;
            state.muted = snap.muted;
            state.progress = snap.progress;
            state.duration = snap.duration;
            state.shuffle = snap.shuffle;
            state.repeat = snap.repeat;
            if current_changed || playing_changed {
                session::sync_tray(state.current.as_ref(), state.is_playing);
            }
            if current_changed {
                if let Some(track) = &state.current {
                    if state.lyric_for.as_deref() != Some(track.video_id.as_str()) {
                        state.lyric_for = Some(track.video_id.clone());
                        state.lyrics = Lyrics::default();
                        let title = track.title.clone();
                        let artist = track.artist_names();
                        let duration = track.duration.or(Some(state.duration));
                        state.lyric_job.request(
                            (title, artist, duration),
                            |(title, artist, duration)| {
                                ytmusic::fetch_lyrics(&title, &artist, duration).unwrap_or_default()
                            },
                        );
                    }
                    if state.art_for.as_deref() != Some(track.video_id.as_str()) {
                        state.art_for = Some(track.video_id.clone());
                        state.art = None;
                        let video_id = track.video_id.clone();
                        let thumbnail = track.thumbnail.clone();
                        state
                            .art_job
                            .request((video_id, thumbnail), |(video_id, thumbnail)| {
                                let bytes =
                                    ytmusic::fetch_album_art(&video_id, thumbnail.as_deref())
                                        .ok()?;
                                decode_art(&bytes)
                            });
                    }
                }
            }
            dirty = true;
        }
    }
    let history_sig = store::HistoryStore::open().signature();
    if history_sig != state.history_sig {
        refresh_library(state);
        dirty = true;
    }
    request_row_art(state);
    if state.is_playing || state.current.is_some() {
        tx.wake_after(Duration::from_millis(250));
    } else if state.sleep_left.is_some() && state.nav == Nav::Settings as usize {
        tx.wake_after(Duration::from_secs(1));
    }
    dirty
}

fn visible_tracks(state: &State) -> Vec<&Track> {
    match Nav::from_index(state.nav) {
        Nav::Home => {
            let mut tracks = Vec::new();
            tracks.extend(state.recent_tracks.iter().take(5));
            tracks.extend(state.favorites.iter().take(5));
            tracks.extend(state.trending_tracks.iter().take(10));
            tracks.extend(state.new_release_tracks.iter().take(10));
            tracks.extend(state.ai_playlist_tracks.iter());
            tracks
        }
        Nav::Search => state.results.iter().collect(),
        Nav::Queue => state.queue.iter().collect(),
        Nav::Favorites => state.favorites.iter().collect(),
        Nav::History => state.history_rows.iter().map(|(track, _)| track).collect(),
        Nav::Radio => state.radio_tracks.iter().collect(),
        Nav::Downloads => state.download_tracks.iter().collect(),
        Nav::Stats => state
            .stats
            .top_tracks
            .iter()
            .map(|(track, _)| track)
            .collect(),
        Nav::Playlists => state
            .selected_playlist
            .as_ref()
            .map(|playlist| playlist.tracks.iter().collect())
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

fn request_row_art(state: &mut State) {
    if state.row_art_job.is_pending() {
        return;
    }
    let mut pairs = Vec::new();
    let mut push = |track: &Track| {
        if pairs.len() >= 16 {
            return;
        }
        if state.row_art.contains_key(&track.video_id)
            || state.row_art_tried.contains(&track.video_id)
            || pairs.iter().any(|(id, _)| id == &track.video_id)
        {
            return;
        }
        pairs.push((track.video_id.clone(), track.thumbnail.clone()));
    };
    for track in visible_tracks(state) {
        push(track);
    }
    for track in state
        .queue
        .iter()
        .chain(state.results.iter())
        .chain(state.favorites.iter())
        .chain(state.recent_tracks.iter())
        .chain(state.trending_tracks.iter())
        .chain(state.download_tracks.iter())
        .chain(state.radio_tracks.iter())
    {
        push(track);
    }
    for (track, _) in &state.history_rows {
        push(track);
    }
    if let Some(playlist) = &state.selected_playlist {
        for track in &playlist.tracks {
            push(track);
        }
    }
    if pairs.is_empty() {
        return;
    }
    state.row_art_job.request(pairs, |pairs| {
        pairs
            .into_iter()
            .map(
                |(id, thumbnail)| match ytmusic::fetch_album_art(&id, thumbnail.as_deref()) {
                    Ok(bytes) => match decode_art(&bytes) {
                        Some((w, h, rgba)) => (id, RowArtResult::Ready(w, h, rgba)),
                        None => (id, RowArtResult::DecodeFailed),
                    },
                    Err(_) => (id, RowArtResult::FetchFailed),
                },
            )
            .collect()
    });
}

fn decode_art(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let image = image::load_from_memory(bytes).ok()?;
    let image = if image.width() > 80 || image.height() > 80 {
        image.resize(80, 80, image::imageops::FilterType::Triangle)
    } else {
        image
    };
    let rgba = image.to_rgba8();
    Some((rgba.width(), rgba.height(), rgba.into_raw()))
}

fn on_key(state: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    // Typing and caret keys stay with the focused field. Hardware media keys still
    // reach playback, matching Rune's media-key routing.
    if tx.text_focused() && !matches!(event.key, Key::Media(_)) {
        return false;
    }
    let token = key_token(event);
    if token.is_empty() {
        return false;
    }
    if let Some(action) = matching_action(state, &token) {
        apply_action(state, &action, tx);
        return true;
    }
    false
}

/// Prefer a user override when two actions claim the same key. Otherwise keep
/// the first default match in a stable action order.
fn matching_action(state: &State, token: &str) -> Option<String> {
    let mut defaults = ymc_core::keybindings::default_keybindings()
        .into_keys()
        .collect::<Vec<_>>();
    defaults.sort_unstable();
    let mut fallback = None;
    for action in defaults {
        let custom = state.keybindings.contains_key(action);
        let keys = ymc_core::keybindings::resolve_keybinding(action, Some(&state.keybindings));
        if keys.iter().any(|key| key == token) {
            if custom {
                return Some(action.to_string());
            }
            if fallback.is_none() {
                fallback = Some(action.to_string());
            }
        }
    }
    fallback
}

fn key_token(event: &KeyEvent) -> String {
    let base = match &event.key {
        Key::Text(text) if text == " " => " ".to_string(),
        Key::Text(text) => text.to_ascii_lowercase(),
        Key::Command(c) => c.to_ascii_lowercase().to_string(),
        Key::Left => "left".into(),
        Key::Right => "right".into(),
        Key::Up => "up".into(),
        Key::Down => "down".into(),
        Key::Escape => "escape".into(),
        Key::Media(MediaKey::PlayPause) => "media_play_pause".into(),
        Key::Media(MediaKey::Play) => "media_play".into(),
        Key::Media(MediaKey::Pause) => "media_pause".into(),
        Key::Media(MediaKey::Next) => "media_next".into(),
        Key::Media(MediaKey::Previous) => "media_previous".into(),
        Key::Media(MediaKey::FastForward) => "media_fast_forward".into(),
        Key::Media(MediaKey::Rewind) => "media_rewind".into(),
        _ => return String::new(),
    };
    let mut parts: Vec<&str> = Vec::new();
    // Off macOS, Ctrl is reported as both ctrl and cmd. Fold that pair to ctrl.
    if event.mods.ctrl || (event.mods.cmd && !cfg!(target_os = "macos")) {
        parts.push("ctrl");
    } else if event.mods.cmd {
        parts.push("cmd");
    }
    if event.mods.alt {
        parts.push("alt");
    }
    // Letters are lowercased, so Shift has to stay in the token (`shift+q`).
    // Punctuation already arrives as the typed character (`+`, `?`), and a
    // Shift prefix would stop those defaults from matching.
    let shifted_letter = base.len() == 1 && base.chars().all(|c| c.is_ascii_alphanumeric());
    if event.mods.shift && shifted_letter {
        parts.push("shift");
    }
    if parts.is_empty() {
        base
    } else {
        format!("{}+{base}", parts.join("+"))
    }
}

fn apply_action(state: &mut State, action: &str, tx: &mut Tx) {
    match action {
        "quit" => tx.close_window(),
        "search" => state.nav = Nav::Search as usize,
        "play_pause" => session::toggle_pause(),
        "play" => session::resume(),
        "pause" => session::pause(),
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
        "seek_back" => match session::seek_by(-10.0) {
            Some(Err(err)) => state.status = err,
            _ => state.status = "-10s".into(),
        },
        "seek_forward" => match session::seek_by(10.0) {
            Some(Err(err)) => state.status = err,
            _ => state.status = "+10s".into(),
        },
        "toggle_mute" => match session::toggle_mute() {
            Some(Ok(muted)) => {
                state.muted = muted;
                state.status = if muted { "Muted" } else { "Unmuted" }.into();
            }
            Some(Err(err)) => state.status = err,
            None => {}
        },
        "toggle_queue" => {
            let shown = queue_shown(state);
            state.queue_user_set = true;
            state.queue_open = !shown;
        }
        "shuffle" => session::toggle_shuffle(),
        "repeat" => session::cycle_repeat(),
        "toggle_favorite" => {
            if let Some(track) = state.current.clone() {
                session::toggle_favorite(&track);
                refresh_library(state);
            }
        }
        "favorites_view" => state.nav = Nav::Favorites as usize,
        "history" => state.nav = Nav::History as usize,
        "settings" => state.nav = Nav::Settings as usize,
        "stats" => state.nav = Nav::Stats as usize,
        "lyrics" => state.nav = Nav::Lyrics as usize,
        "ai_chat" => state.nav = Nav::Chat as usize,
        "playlists_view" => state.nav = Nav::Playlists as usize,
        "help" => {
            state.status = "Space/K play · J/L seek · N next · B back · M mute · arrows · Shift+Q queue · / search · Shift+L lyrics".into();
        }
        _ => {}
    }
}

fn queue_shown(state: &State) -> bool {
    let width = LAST_WINDOW_WIDTH.load(std::sync::atomic::Ordering::Relaxed) as f32;
    if width > 0.0 && width < 900.0 && !state.queue_user_set {
        false
    } else {
        state.queue_open
    }
}

static LAST_WINDOW_WIDTH: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub(crate) fn remember_window_width(width: f32) {
    LAST_WINDOW_WIDTH.store(width.max(0.0) as u32, std::sync::atomic::Ordering::Relaxed);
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
    remember_search(state, &query);
    state.status = "Searching…".into();
    state.search_job.request(query, |q| {
        ytmusic::default_api()
            .search(&q)
            .map(|r| buckets_from_hits(r.results))
            .map_err(|e| e.to_string())
    });
}

pub fn start_home(state: &mut State) {
    refresh_library(state);
    if state.trending_tracks.is_empty() || state.new_release_tracks.is_empty() {
        state.status = "Loading home…".into();
    }
    state.home_job.request((), |_| {
        ytmusic::InnertubeApi::new(store::AuthStore::open().cookie())
            .and_then(|api| api.get_trending())
            .map_err(|e| e.to_string())
    });
    state.new_releases_job.request((), |_| {
        ytmusic::InnertubeApi::new(store::AuthStore::open().cookie())
            .and_then(|api| api.get_new_releases())
            .map_err(|e| e.to_string())
    });
}

pub fn start_ai_playlist(state: &mut State) {
    let prompt = state.chat_prompt.text.trim().to_string();
    if prompt.is_empty() {
        state.status = "Describe a playlist first".into();
        return;
    }
    state.status = "Generating playlist…".into();
    state.ai_playlist_job.request(prompt, |prompt| {
        ytmusic::generate_ai_playlist(&prompt, 15).map_err(|e| e.to_string())
    });
}

pub fn start_random_song(state: &mut State) {
    let Some(index) = pick_random_index(RANDOM_QUERIES.len(), now_nanos()) else {
        state.status = "No random queries".into();
        return;
    };
    let query = RANDOM_QUERIES[index].to_string();
    state.status = format!("Finding a random song for {query}…");
    state.random_song_job.request(query, |query| {
        ytmusic::InnertubeApi::new(store::AuthStore::open().cookie())
            .and_then(|api| ytmusic::MusicApi::search(&api, &query))
            .map(|response| {
                let mut songs = response.songs();
                songs.truncate(10);
                songs
            })
            .map_err(|e| e.to_string())
    });
}

pub fn start_random_favorite(state: &mut State) {
    if state.favorites.is_empty() {
        state.status = "No favorites yet".into();
        return;
    }
    let Some(index) = pick_random_index(state.favorites.len(), now_nanos()) else {
        state.status = "No favorites yet".into();
        return;
    };
    session::play_tracks(state.favorites.clone(), index);
    state.status = "Playing a random favorite".into();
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

pub fn start_radio_search(state: &mut State) {
    let query = state.radio_query.text.trim().to_string();
    if query.is_empty() {
        return;
    }
    state.status = "Searching stations…".into();
    state.radio_job.request(query, |q| {
        ytmusic::search_radio_browser(&q).map_err(|e| e.to_string())
    });
}

pub fn start_youtube_radio(state: &mut State, video_id: String) {
    state.status = "Loading radio…".into();
    state.radio_tracks_job.request(video_id, |id| {
        ytmusic::default_api().radio(&id).map_err(|e| e.to_string())
    });
}

pub fn start_suggestions(state: &mut State) {
    let Some(id) = seed_video_id(state) else {
        state.status = "Play a track or build history first".into();
        return;
    };
    state.status = "Loading suggestions…".into();
    state.radio_tracks_job.request(id, |id| {
        ytmusic::default_api()
            .suggestions(&id)
            .map_err(|e| e.to_string())
    });
}

pub fn start_discover(state: &mut State) {
    let Some(id) = state
        .history_rows
        .first()
        .map(|(t, _)| t.video_id.clone())
        .or_else(|| seed_video_id(state))
    else {
        state.status = "No history yet for discovery".into();
        return;
    };
    start_youtube_radio(state, id);
}

fn seed_video_id(state: &State) -> Option<String> {
    state
        .current
        .as_ref()
        .map(|t| t.video_id.clone())
        .or_else(|| state.history_rows.first().map(|(t, _)| t.video_id.clone()))
}

pub fn start_playlist_detail(state: &mut State, playlist_id: String) {
    state.status = "Loading playlist…".into();
    state.detail_for = Some(playlist_id.clone());
    state.selected_playlist = None;
    state.selected_is_local = false;
    state.playlist_delete_armed = false;
    state.playlist_job.request(playlist_id, |id| {
        ytmusic::default_api()
            .playlist(&id)
            .map_err(|e| e.to_string())
    });
}

pub fn select_local_playlist(state: &mut State, playlist_id: &str) {
    if let Some(playlist) = state
        .local_playlists
        .iter()
        .find(|playlist| playlist.playlist_id == playlist_id)
        .cloned()
    {
        state.playlist_name_edit = TextEdit::new(&playlist.name);
        state.selected_playlist = Some(playlist);
        state.selected_is_local = true;
        state.detail_for = None;
        state.playlist_delete_armed = false;
        state.status = "Playlist ready".into();
    } else {
        state.status = "Playlist not found".into();
    }
}

pub fn close_playlist_detail(state: &mut State) {
    state.selected_playlist = None;
    state.selected_is_local = false;
    state.detail_for = None;
    state.playlist_delete_armed = false;
    state.playlist_name_edit = TextEdit::new("");
    state.playlist_add_edit = TextEdit::new("");
}

pub fn play_selected_playlist(state: &mut State) {
    let Some(playlist) = state.selected_playlist.clone() else {
        state.status = "Select a playlist first".into();
        return;
    };
    if playlist.tracks.is_empty() {
        state.status = "Playlist is empty".into();
        return;
    }
    session::play_tracks(playlist.tracks, 0);
    refresh_library(state);
    state.status = "Playing playlist".into();
}

pub fn create_playlist(state: &mut State) {
    let name = state.playlist_name_edit.text.trim().to_string();
    if name.is_empty() {
        state.status = "Enter a playlist name".into();
        return;
    }
    match store::PlaylistsStore::open().create(&name) {
        Ok(playlist) => {
            refresh_library(state);
            select_local_playlist(state, &playlist.playlist_id);
            state.playlist_name_edit = TextEdit::new("");
            state.status = format!("Created {}", playlist.name);
        }
        Err(err) => state.status = err.to_string(),
    }
}

pub fn rename_selected(state: &mut State) {
    let Some(id) = state
        .selected_playlist
        .as_ref()
        .filter(|_| state.selected_is_local)
        .map(|playlist| playlist.playlist_id.clone())
    else {
        state.status = "Open a local playlist to rename".into();
        return;
    };
    let name = state.playlist_name_edit.text.trim().to_string();
    if name.is_empty() {
        state.status = "Enter a playlist name".into();
        return;
    }
    match store::PlaylistsStore::open().rename(&id, &name) {
        Ok(true) => {
            refresh_library(state);
            state.status = "Playlist renamed".into();
        }
        Ok(false) => state.status = "Playlist not found".into(),
        Err(err) => state.status = err.to_string(),
    }
}

pub fn delete_selected(state: &mut State) {
    if !state.selected_is_local {
        state.status = "Only local playlists can be deleted".into();
        return;
    }
    if !state.playlist_delete_armed {
        state.playlist_delete_armed = true;
        state.status = "Press Confirm delete to remove this playlist".into();
        return;
    }
    let Some(id) = state
        .selected_playlist
        .as_ref()
        .map(|playlist| playlist.playlist_id.clone())
    else {
        return;
    };
    match store::PlaylistsStore::open().delete(&id) {
        Ok(true) => {
            close_playlist_detail(state);
            refresh_library(state);
            state.status = "Playlist deleted".into();
        }
        Ok(false) => state.status = "Playlist not found".into(),
        Err(err) => state.status = err.to_string(),
    }
}

pub fn add_track_to_selected(state: &mut State) {
    if !state.selected_is_local {
        state.status = "Open a local playlist to add tracks".into();
        return;
    }
    let input = state.playlist_add_edit.text.trim().to_string();
    let Some(video_id) = ymc_core::parse::parse_play_target_line(&input) else {
        state.status = "Enter a video id or YouTube URL".into();
        return;
    };
    state.status = "Adding track…".into();
    state.add_track_job.request(video_id, |id| {
        match ytmusic::InnertubeApi::new(store::AuthStore::open().cookie())
            .and_then(|api| api.get_track(&id))
        {
            Ok(Some(track)) => Ok(track),
            _ => ytmusic::fetch_track(&id).map_err(|e| e.to_string()),
        }
    });
}

fn add_fetched_track(state: &mut State, track: Track) {
    let Some(id) = state
        .selected_playlist
        .as_ref()
        .filter(|_| state.selected_is_local)
        .map(|playlist| playlist.playlist_id.clone())
    else {
        state.status = "Open a local playlist to add tracks".into();
        return;
    };
    match store::PlaylistsStore::open().add_track(&id, &track) {
        Ok(true) => {
            refresh_library(state);
            state.playlist_add_edit = TextEdit::new("");
            state.status = format!("Added {}", track.title);
        }
        Ok(false) => state.status = "Track already in playlist".into(),
        Err(err) => state.status = err.to_string(),
    }
}

pub fn remove_track_from_selected(state: &mut State, video_id: String) {
    let Some(id) = state
        .selected_playlist
        .as_ref()
        .filter(|_| state.selected_is_local)
        .map(|playlist| playlist.playlist_id.clone())
    else {
        return;
    };
    match store::PlaylistsStore::open().remove_track(&id, &video_id) {
        Ok(true) => {
            refresh_library(state);
            state.status = "Removed track".into();
        }
        Ok(false) => state.status = "Track not in playlist".into(),
        Err(err) => state.status = err.to_string(),
    }
}

pub fn import_playlist_url(state: &mut State) {
    let url = state.playlist_url_edit.text.trim().to_string();
    if url.is_empty() {
        state.status = "Enter a playlist URL".into();
        return;
    }
    let source = if url.contains("open.spotify.com") {
        "spotify"
    } else {
        "youtube"
    };
    state.status = "Importing playlist…".into();
    state
        .import_job
        .request((source.to_string(), url), |(source, url)| {
            ytmusic::import_playlist(&source, &url, None).map_err(|e| e.to_string())
        });
}

pub fn refresh_smart_playlists(state: &mut State) {
    let entries = store::HistoryStore::open().load().unwrap_or_default();
    let now = now_ms();
    let mut playlists = store::PlaylistsStore::open().load().unwrap_or_default();
    for rule in [
        SmartRule::TopTracks7d,
        SmartRule::TopTracksAll,
        SmartRule::Rediscover,
        SmartRule::TopArtistDeepDive,
    ] {
        let tracks = apply_smart_rule(&entries, rule, None, now);
        playlists.retain(|playlist| playlist.playlist_id != rule.id());
        playlists.push(Playlist {
            playlist_id: rule.id().into(),
            name: rule.id().replace('_', " "),
            tracks,
            ..Playlist::default()
        });
    }
    match store::PlaylistsStore::open().save_all(&playlists) {
        Ok(()) => {
            refresh_library(state);
            state.status = "Refreshed smart playlists".into();
        }
        Err(err) => state.status = err.to_string(),
    }
}

pub fn start_library_playlists(state: &mut State) {
    if !state.signed_in {
        return;
    }
    state.library_job.request((), |_| {
        ytmusic::InnertubeApi::new(store::AuthStore::open().cookie())
            .and_then(|api| api.library_playlists())
            .map_err(|e| e.to_string())
    });
}

pub fn playlist_origin_label(id: &str) -> String {
    if let Some(rule) = SmartRule::parse(id) {
        return rule.id().replace('_', " ");
    }
    if id.starts_with("ai-") {
        return "AI".into();
    }
    if id.starts_with("spotify-") {
        return "Spotify".into();
    }
    if id.starts_with("local-") || id.chars().all(|c| c.is_ascii_digit()) {
        return "Local".into();
    }
    "YouTube".into()
}

pub fn play_station(state: &mut State, station: RadioStation) {
    session::play_url(&station.stream_url, &station.name);
    let _ = store::RadioHistoryStore::open().push(station);
    state.recent_stations = store::RadioHistoryStore::open().load().unwrap_or_default();
}

pub fn start_download(state: &mut State, track: Track) {
    if !state.downloads_enabled {
        state.status = "Enable downloads in Settings first".into();
        return;
    }
    let directory = state.download_directory.text.trim().to_string();
    let format = state.download_format.clone();
    let stream_quality = state.stream_quality.clone();
    let cookies_file = nonempty(&state.cookies_path.text);
    let cookies_from_browser = nonempty(&state.cookies_browser.text);
    state.status = "Downloading…".into();
    state.download_job.request(track, move |track| {
        let options = ytmusic::DownloadOptions {
            directory: directory.into(),
            format,
            stream_quality: Some(stream_quality),
            cookies_file,
            cookies_from_browser,
        };
        ytmusic::download_track(&track, &options)
            .map(|p| p.display().to_string())
            .map_err(|e| e.to_string())
    });
}

pub fn login_from_file(state: &mut State) {
    let path = state.cookies_path.text.trim().to_string();
    match ytmusic::parse_cookies_file(&path) {
        Some(cookie) => match store::AuthStore::open().save_cookie(&cookie) {
            Ok(()) => {
                state.signed_in = true;
                state.account_label = "Signed in".into();
                state.status = "Signed in with cookies file".into();
                refresh_account(state);
            }
            Err(err) => state.status = err.to_string(),
        },
        None => state.status = format!("Could not parse cookies from {path}"),
    }
}

pub fn login_from_browser(state: &mut State) {
    let browser = state.cookies_browser.text.trim().to_string();
    match ytmusic::extract_browser_cookies(&browser) {
        Ok(cookie) => match store::AuthStore::open().save_cookie(&cookie) {
            Ok(()) => {
                state.signed_in = true;
                state.status = format!("Signed in with cookies from {browser}");
                refresh_account(state);
            }
            Err(err) => state.status = err.to_string(),
        },
        Err(err) => state.status = err.to_string(),
    }
}

pub fn logout(state: &mut State) {
    let _ = store::AuthStore::open().logout();
    state.signed_in = false;
    state.account_label = "Not signed in".into();
    state.status = "Signed out".into();
}

fn refresh_account(state: &mut State) {
    state.account_job.request((), |_| {
        let cookie = store::AuthStore::open().cookie();
        ytmusic::InnertubeApi::new(cookie)
            .ok()
            .and_then(|api| api.display_name().ok().flatten())
            .unwrap_or_else(|| "Signed in".into())
    });
}

pub fn run_doctor(state: &mut State, fix: bool) {
    let mut lines = Vec::new();
    let config = store::ConfigStore::open()
        .map(|s| s.config)
        .unwrap_or_default();
    match player::resolve_mpv(&config) {
        Ok(resolved) => lines.push(format!("mpv -> {}", resolved.path.display())),
        Err(err) => lines.push(format!("mpv missing ({err})")),
    }
    if fix {
        match store::repair_shared_timestamps() {
            Ok(paths) if paths.is_empty() => lines.push("timestamps already ISO-8601".into()),
            Ok(paths) => {
                for path in paths {
                    lines.push(format!("fixed timestamps in {}", path.display()));
                }
            }
            Err(err) => lines.push(format!("timestamp repair: {err}")),
        }
        if let Ok(mut store) = store::ConfigStore::open() {
            let mut dirty = false;
            if store.config.volume < 0.0 || store.config.volume > 100.0 {
                store.config.volume = 70.0;
                dirty = true;
            }
            if !THEMES.contains(&store.config.theme.as_str()) {
                store.config.theme = "dark".into();
                dirty = true;
            }
            if dirty {
                let _ = store.save();
                lines.push("rewrote config.json".into());
            }
        }
    }
    if store::AuthStore::open().cookie().is_some() {
        lines.push("cookie auth ok".into());
    } else {
        lines.push("not signed in".into());
    }
    state.doctor_text = lines.join(" · ");
    state.status = state.doctor_text.clone();
}

pub fn share_stats(state: &mut State) {
    if session::copy_text(&state.stats_text) {
        state.status = "Copied stats".into();
    } else {
        state.status = "Clipboard unavailable".into();
    }
}

pub fn export_stats(state: &mut State) {
    let path = store::config_dir().join("stats-export.txt");
    match std::fs::write(&path, &state.stats_text) {
        Ok(()) => {
            state.status = format!("Wrote {}", path.display());
            session::open_path(&path);
        }
        Err(err) => state.status = err.to_string(),
    }
}

pub fn generate_recap(state: &mut State, all: bool) {
    let year = if all {
        0
    } else {
        ymc_core::timestamps::current_utc_year()
    };
    let html = ymc_core::stats::recap_html(&state.stats, year);
    let path = store::config_dir().join(if all {
        "recap-all.html".into()
    } else {
        format!("recap-{year}.html")
    });
    let _ = std::fs::create_dir_all(store::config_dir());
    match std::fs::write(&path, html) {
        Ok(()) => {
            state.status = format!("Wrote {}", path.display());
            session::open_path(&path);
        }
        Err(err) => state.status = err.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, MediaKey, Mods, Runtime};

    #[test]
    fn shell_renders_toolbar_sidebar_transport_and_queue() {
        let mut rt = Runtime::new(
            State::default(),
            view::view,
            (1100.0, 720.0),
            Env::new(true, 2.0),
        );
        rt.frame(0.0);
        assert!(rt.find("toolbar").is_some());
        assert!(rt.find("sidebar").is_some());
        assert!(rt.find("content").is_some());
        assert!(rt.find("transport").is_some());
        assert!(rt.find("statusbar").is_some());
        assert!(rt.find("queue-pane").is_some());
        assert!(
            rt.find("home-recent").is_some()
                || rt.find("home-favorites").is_some()
                || rt.find("home-trending").is_some()
        );
        assert!(rt.find("seek").is_some());
        assert!(rt.find("progress").is_none());
    }

    #[test]
    fn tapping_search_nav_selects_search() {
        let mut rt = Runtime::new(
            State::default(),
            view::view,
            (1100.0, 720.0),
            Env::new(true, 2.0),
        );
        rt.frame(0.0);
        let (x, y) = rt.find("nav-search").expect("nav-search");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.nav, Nav::Search as usize);
        assert!(rt.find("search-input").is_some());
        assert!(rt.find("search-filter-songs").is_some());
        assert!(rt.find("search-filter-albums").is_some());
        assert!(rt.find("search-filter-artists").is_some());
        assert!(rt.find("search-filter-playlists").is_some());
    }

    #[test]
    fn tapping_album_and_artist_search_filters() {
        let mut rt = Runtime::new(
            State::default(),
            view::view,
            (1100.0, 720.0),
            Env::new(true, 2.0),
        );
        rt.frame(0.0);
        let (x, y) = rt.find("nav-search").expect("nav-search");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        let (x, y) = rt
            .find("search-filter-albums")
            .expect("search-filter-albums");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.search_filter, SearchFilter::Albums);
        let (x, y) = rt
            .find("search-filter-artists")
            .expect("search-filter-artists");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.search_filter, SearchFilter::Artists);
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
        assert!(rt.find("home-quick-links").is_some());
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
        for nav in 0..=11 {
            let mut state = State::default();
            state.nav = nav;
            state.results = tracks.clone();
            state.favorites = tracks.clone();
            state.recent_tracks = tracks.clone();
            state.trending_tracks = tracks.clone();
            state.new_release_tracks = tracks.clone();
            state.ai_playlist_tracks = tracks.clone();
            state.queue = tracks.clone();
            state.download_tracks = tracks.clone();
            state.history_rows = tracks
                .iter()
                .map(|t| (t.clone(), "2026-12-01T00:00:00.000Z".into()))
                .collect();
            let mut rt = Runtime::new(state, view::view, (1100.0, 720.0), Env::new(true, 2.0));
            rt.frame(0.0);
            assert!(
                rt.find("transport").is_some(),
                "transport missing on nav {nav}"
            );
            assert!(
                rt.find("btn-play").is_some(),
                "btn-play missing on nav {nav}"
            );
            assert!(
                rt.find("toolbar").is_some(),
                "toolbar missing on nav {nav}"
            );
            assert!(
                rt.find("statusbar").is_some(),
                "statusbar missing on nav {nav}"
            );
        }
    }

    #[test]
    fn pinned_chrome_survives_a_short_window() {
        let mut state = State::default();
        state.queue = (0..40).map(|i| Track::from_id(format!("q{i}"))).collect();
        let mut rt = Runtime::new(state, view::view, (700.0, 480.0), Env::new(true, 2.0));
        rt.frame(0.0);
        let toolbar = rt.find("toolbar").expect("toolbar");
        let content = rt.find("content-scroll").expect("content-scroll");
        let transport = rt.find("transport").expect("transport");
        let status = rt.find("statusbar").expect("statusbar");
        assert!(toolbar.1 < content.1);
        assert!(content.1 < transport.1);
        assert!(transport.1 < status.1);
    }

    fn keyed_runtime(state: State) -> Runtime<State> {
        let mut rt = Runtime::new(state, view::view, (1100.0, 720.0), Env::new(true, 2.0));
        rt.on_key = Some(on_key);
        rt.frame(0.0);
        rt
    }

    fn press(rt: &mut Runtime<State>, key: Key) {
        rt.key(KeyEvent::from(key));
        rt.frame(1.0 / 60.0);
    }

    #[test]
    fn key_token_maps_media_arrows_and_modified_chords() {
        assert_eq!(key_token(&KeyEvent::from(Key::Up)), "up");
        assert_eq!(key_token(&KeyEvent::from(Key::Down)), "down");
        assert_eq!(
            key_token(&KeyEvent::from(Key::Media(MediaKey::PlayPause))),
            "media_play_pause"
        );
        assert_eq!(
            key_token(&KeyEvent::from(Key::Media(MediaKey::Play))),
            "media_play"
        );
        assert_eq!(
            key_token(&KeyEvent::from(Key::Media(MediaKey::Pause))),
            "media_pause"
        );
        assert_eq!(
            key_token(&KeyEvent {
                key: Key::Text("+".into()),
                mods: Mods::SHIFT,
            }),
            "+"
        );
        assert_eq!(
            key_token(&KeyEvent::from(Key::Media(MediaKey::Next))),
            "media_next"
        );
        assert_eq!(
            key_token(&KeyEvent::from(Key::Media(MediaKey::Previous))),
            "media_previous"
        );
        assert_eq!(
            key_token(&KeyEvent::from(Key::Media(MediaKey::FastForward))),
            "media_fast_forward"
        );
        assert_eq!(
            key_token(&KeyEvent::from(Key::Media(MediaKey::Rewind))),
            "media_rewind"
        );
        assert_eq!(key_token(&KeyEvent::from(Key::Media(MediaKey::Stop))), "");
        assert_eq!(
            key_token(&KeyEvent {
                key: Key::Text("Q".into()),
                mods: Mods::SHIFT,
            }),
            "shift+q"
        );
        let ctrl_n = KeyEvent {
            key: Key::Command('n'),
            mods: Mods {
                ctrl: true,
                cmd: !cfg!(target_os = "macos"),
                ..Mods::NONE
            },
        };
        assert_eq!(key_token(&ctrl_n), "ctrl+n");
        let cmd_space = KeyEvent {
            key: Key::Text(" ".into()),
            mods: Mods::CMD,
        };
        assert_ne!(key_token(&cmd_space), " ");
    }

    #[test]
    fn unfocused_hotkeys_change_nav_and_volume() {
        let mut state = State::default();
        state.keybindings.clear();
        state.volume = 40.0;
        let mut rt = keyed_runtime(state);
        press(&mut rt, Key::Text("/".into()));
        assert_eq!(rt.state.nav, Nav::Search as usize);
        press(&mut rt, Key::Up);
        assert_eq!(rt.state.volume, 45.0);
        press(&mut rt, Key::Text("l".into()));
        assert_eq!(rt.state.status, "+10s");
        assert_ne!(rt.state.nav, Nav::Lyrics as usize);
    }

    #[test]
    fn shift_l_opens_lyrics() {
        let mut state = State::default();
        state.keybindings.clear();
        let mut rt = keyed_runtime(state);
        rt.key(KeyEvent {
            key: Key::Text("L".into()),
            mods: Mods::SHIFT,
        });
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.nav, Nav::Lyrics as usize);
    }

    #[test]
    fn focused_search_keeps_typing_and_media_seek_still_runs() {
        let mut state = State::default();
        state.keybindings.clear();
        state.nav = Nav::Search as usize;
        let mut rt = keyed_runtime(state);
        let (x, y) = rt.find("search-input").expect("search-input");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        let nav_before = rt.state.nav;
        press(&mut rt, Key::Text(" ".into()));
        press(&mut rt, Key::Text("n".into()));
        assert_eq!(rt.state.nav, nav_before);
        assert!(
            rt.state.query.text.contains(' ') || rt.state.query.text.contains('n'),
            "focused search should receive typed keys, got {:?}",
            rt.state.query.text
        );
        rt.set_media_keys(true);
        press(&mut rt, Key::Media(MediaKey::FastForward));
        assert_eq!(rt.state.status, "+10s");
    }

    #[test]
    fn tapping_queue_and_play_keys() {
        let mut rt = Runtime::new(
            State::default(),
            view::view,
            (1100.0, 720.0),
            Env::new(true, 2.0),
        );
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

    #[test]
    fn settings_stats_and_radio_sections_render() {
        let mut state = State::default();
        state.nav = Nav::Settings as usize;
        let mut rt = Runtime::new(state, view::view, (1100.0, 720.0), Env::new(true, 2.0));
        rt.frame(0.0);
        assert!(rt.find("settings-playback").is_some());
        assert!(rt.find("settings-downloads").is_some());
        assert!(rt.find("settings-account").is_some());
        assert!(rt.find("settings-advanced").is_some());
        assert!(rt.find("settings-data").is_some());

        let mut state = State::default();
        state.nav = Nav::Stats as usize;
        let mut rt = Runtime::new(state, view::view, (1100.0, 720.0), Env::new(true, 2.0));
        rt.frame(0.0);
        assert!(rt.find("stats-cards").is_some());
        assert!(rt.find("stats-range-7d").is_some());

        let mut state = State::default();
        state.nav = Nav::Radio as usize;
        let mut rt = Runtime::new(state, view::view, (1100.0, 720.0), Env::new(true, 2.0));
        rt.frame(0.0);
        assert!(rt.find("radio-builtin").is_some());
        assert!(rt.find("radio-live").is_some());
        assert!(rt.find("radio-search").is_some());
        assert!(rt.find("radio-yt").is_some());
    }

    #[test]
    fn settings_save_keeps_unknown_extra_fields() {
        let fixture = r#"{"theme":"matrix","volume":35,"playlists":[],"history":[],"searchHistory":[],"repeat":"off","shuffle":false,"futureFlag":true}"#;
        let dir = std::env::temp_dir().join(format!("ymc-gui-cfg-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("config.json");
        std::fs::write(&path, fixture).unwrap();
        let mut store = store::ConfigStore::open_at(&path).unwrap();
        store.config.theme = "nord".into();
        store.config.volume = 40.0;
        store.save().unwrap();
        let again = store::ConfigStore::open_at(&path).unwrap();
        assert_eq!(again.config.theme, "nord");
        assert_eq!(
            again.config.extra.get("futureFlag"),
            Some(&serde_json::json!(true))
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn stats_range_filters_history() {
        let mut state = State::default();
        let mut recent = Track::from_id("recent");
        recent.duration = Some(90.0);
        let mut old = Track::from_id("old");
        old.duration = Some(30.0);
        state.history_rows = vec![
            (recent, "2026-12-20T00:00:00.000Z".into()),
            (old, "2020-01-01T00:00:00.000Z".into()),
        ];
        state.stats_range = StatsRange::Week;
        recompute_stats(&mut state);
        assert!(state.stats.total_plays <= 2);
        state.stats_range = StatsRange::All;
        recompute_stats(&mut state);
        assert_eq!(state.stats.total_plays, 2);
        assert_eq!(state.stats.listening_seconds, 120.0);
    }

    #[test]
    fn playlists_nav_renders_list_and_local_detail() {
        let mut state = State::default();
        state.nav = Nav::Playlists as usize;
        state.local_playlists = vec![Playlist {
            playlist_id: "local-1".into(),
            name: "Road trip".into(),
            tracks: vec![Track::from_id("dQw4w9wgGcQ")],
            ..Playlist::default()
        }];
        let mut rt = Runtime::new(state, view::view, (1100.0, 720.0), Env::new(true, 2.0));
        rt.frame(0.0);
        assert!(rt.find("nav-playlists").is_some());
        assert!(rt.find("playlists-local").is_some());

        let mut state = State::default();
        state.nav = Nav::Playlists as usize;
        state.local_playlists = vec![Playlist {
            playlist_id: "local-1".into(),
            name: "Road trip".into(),
            tracks: vec![Track::from_id("dQw4w9wgGcQ")],
            ..Playlist::default()
        }];
        state.selected_playlist = state.local_playlists.first().cloned();
        state.selected_is_local = true;
        let mut rt = Runtime::new(state, view::view, (1100.0, 720.0), Env::new(true, 2.0));
        rt.frame(0.0);
        assert!(rt.find("playlist-detail").is_some());
        assert!(rt.find("playlist-play").is_some());
        assert!(rt.find("queue-pane").is_some());
    }

    #[test]
    fn front_page_renders_quick_links_panels_and_sections() {
        let mut state = State::default();
        state.recent_tracks = vec![Track::from_id("recent1")];
        state.favorites = vec![Track::from_id("fav1")];
        state.trending_tracks = vec![Track::from_id("trend1")];
        state.new_release_tracks = vec![Track::from_id("new1")];
        let mut rt = Runtime::new(state, view::view, (1100.0, 720.0), Env::new(true, 2.0));
        rt.frame(0.0);
        assert!(rt.find("home-quick-links").is_some());
        assert!(rt.find("home-recent").is_some());
        assert!(rt.find("home-favorites").is_some());
        assert!(rt.find("home-trending").is_some());
        assert!(rt.find("home-new-releases").is_some());
        assert!(rt.find("home-ai").is_some());
        assert!(rt.find("home-ql-random-favorite").is_some());
        assert!(rt.find("home-recent-all").is_some());
        assert!(rt.find("home-favorites-all").is_some());
        assert!(rt.find("home-ai-generate").is_some());
    }

    #[test]
    fn pick_random_index_stays_in_range() {
        assert_eq!(pick_random_index(0, 7), None);
        for seed in [0, 1, 3, 13, 99, u64::MAX] {
            let index = pick_random_index(13, seed).expect("index");
            assert!(index < 13);
        }
        assert_eq!(pick_random_index(1, 42), Some(0));
    }

    fn matching_snapshot(state: &State) -> SessionSnapshot {
        SessionSnapshot {
            current: state.current.clone(),
            queue: state.queue.clone(),
            queue_position: state.queue_position,
            is_playing: state.is_playing,
            volume: state.volume,
            muted: state.muted,
            progress: state.progress,
            duration: state.duration,
            shuffle: state.shuffle,
            repeat: state.repeat,
            ipc_path: None,
        }
    }

    #[test]
    fn snapshot_changed_ignores_identical_and_sub_quantum_progress() {
        let mut state = State::default();
        state.progress = 1.0;
        let snap = matching_snapshot(&state);
        assert!(!snapshot_changed(&state, &snap));

        let mut almost = matching_snapshot(&state);
        almost.progress = 1.1;
        assert!(!snapshot_changed(&state, &almost));
    }

    #[test]
    fn snapshot_changed_detects_progress_volume_queue_and_current() {
        let mut state = State::default();
        state.progress = 1.0;
        state.volume = 70.0;

        let mut progress = matching_snapshot(&state);
        progress.progress = 1.3;
        assert!(snapshot_changed(&state, &progress));

        let mut volume = matching_snapshot(&state);
        volume.volume = 40.0;
        assert!(snapshot_changed(&state, &volume));

        let mut muted = matching_snapshot(&state);
        muted.muted = true;
        assert!(snapshot_changed(&state, &muted));

        let mut queue = matching_snapshot(&state);
        queue.queue = vec![Track::from_id("q1")];
        assert!(snapshot_changed(&state, &queue));

        let mut current = matching_snapshot(&state);
        current.current = Some(Track::from_id("now"));
        assert!(snapshot_changed(&state, &current));
    }

    fn dummy_pixels() -> Pixels {
        Pixels::from_rgba(1, 1, vec![0, 0, 0, 255])
    }

    #[test]
    fn trim_row_art_keeps_visible_and_evicts_oldest() {
        let mut state = State::default();
        state.row_art.clear();
        state.row_art_order.clear();
        state.row_art_tried.clear();
        state.row_art_attempts.clear();

        let visible = "keep-me".to_string();
        state.current = Some(Track::from_id(visible.clone()));
        remember_row_art(&mut state, visible.clone(), dummy_pixels());
        state.row_art_tried.insert(visible.clone());

        for i in 0..ROW_ART_CAP {
            let id = format!("old-{i}");
            remember_row_art(&mut state, id.clone(), dummy_pixels());
            state.row_art_tried.insert(id.clone());
            state.row_art_attempts.insert(id, 2);
        }
        assert_eq!(state.row_art.len(), ROW_ART_CAP + 1);

        let keep = row_art_keep(&state);
        assert!(keep.contains(&visible));
        trim_row_art(&mut state, &keep);

        assert_eq!(state.row_art.len(), ROW_ART_CAP);
        assert!(state.row_art.contains_key(&visible));
        assert!(!state.row_art.contains_key("old-0"));
        assert!(!state.row_art_tried.contains("old-0"));
        assert!(!state.row_art_attempts.contains_key("old-0"));
        assert!(state
            .row_art
            .contains_key(&format!("old-{}", ROW_ART_CAP - 1)));
    }

    #[test]
    fn trim_row_art_noop_at_or_under_cap() {
        let mut state = State::default();
        state.row_art.clear();
        state.row_art_order.clear();
        remember_row_art(&mut state, "a".into(), dummy_pixels());
        remember_row_art(&mut state, "b".into(), dummy_pixels());
        let keep = HashSet::new();
        trim_row_art(&mut state, &keep);
        assert_eq!(state.row_art.len(), 2);
        assert!(state.row_art.contains_key("a"));
        assert!(state.row_art.contains_key("b"));
    }
}
