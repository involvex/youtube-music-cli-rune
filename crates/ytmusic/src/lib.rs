mod account;
mod album_art;
mod browser;
mod cookies;
mod downloads;
mod import;
mod innertube;
mod llm;
mod lyrics;
mod parsers;
mod radio;
mod scrobble;
mod sync;
mod ytdlp;

pub use account::{
    LIKED_MUSIC_BROWSE_ID, LIKED_MUSIC_PLAYLIST_ID, MAX_ACCOUNT_PLAYLISTS, MAX_LIKED_SONGS,
};
pub use album_art::fetch_album_art;
pub use browser::extract_browser_cookies;
pub use cookies::{parse_cookies_file, parse_netscape_cookies};
pub use downloads::{
    DownloadOptions, download_track, file_url, local_file_for, parse_ytdlp_progress,
};
pub use import::import_playlist;
pub use innertube::InnertubeApi;

pub fn search_playlists(query: &str) -> Result<Vec<Playlist>, MusicError> {
    InnertubeApi::new(store::AuthStore::open().cookie())?.search_playlists(query)
}
pub use llm::{chat as llm_chat, execute_tool, generate_ai_playlist, tool_definitions};
pub use lyrics::fetch_lyrics;
pub use parsers::{
    parse_account_playlists, parse_playlist_title, parse_search_json, parse_tracks_from_browse,
};
pub use radio::{builtin_live_streams, builtin_radio_stations, search_radio_browser};
pub use scrobble::scrobble_track;
pub use sync::{pull_playlist, push_playlist};
pub use ytdlp::{YtDlpApi, fetch_track};

use thiserror::Error;
use ymc_core::types::{Playlist, SearchResponse, Track};

#[derive(Debug, Error)]
pub enum MusicError {
    #[error("{0}")]
    Message(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Http(#[from] reqwest::Error),
}

pub trait MusicApi: Send + Sync {
    fn search(&self, query: &str) -> Result<SearchResponse, MusicError>;
    fn playlist(&self, playlist_id: &str) -> Result<Playlist, MusicError>;
    fn suggestions(&self, video_id: &str) -> Result<Vec<Track>, MusicError>;
    fn radio(&self, video_id: &str) -> Result<Vec<Track>, MusicError>;
}

pub fn default_api() -> Box<dyn MusicApi> {
    match InnertubeApi::new(store::AuthStore::open().cookie()) {
        Ok(api) => Box::new(FallbackApi {
            primary: api,
            fallback: YtDlpApi::new(),
        }),
        Err(_) => Box::new(YtDlpApi::new()),
    }
}

struct FallbackApi {
    primary: InnertubeApi,
    fallback: YtDlpApi,
}

impl MusicApi for FallbackApi {
    fn search(&self, query: &str) -> Result<SearchResponse, MusicError> {
        match self.primary.search(query) {
            Ok(resp) if !resp.results.is_empty() => Ok(resp),
            _ => self.fallback.search(query),
        }
    }

    fn playlist(&self, playlist_id: &str) -> Result<Playlist, MusicError> {
        match self.primary.playlist(playlist_id) {
            Ok(pl) if !pl.tracks.is_empty() => Ok(pl),
            _ => self.fallback.playlist(playlist_id),
        }
    }

    fn suggestions(&self, video_id: &str) -> Result<Vec<Track>, MusicError> {
        match self.primary.suggestions(video_id) {
            Ok(tracks) if !tracks.is_empty() => Ok(tracks),
            _ => self.fallback.suggestions(video_id),
        }
    }

    fn radio(&self, video_id: &str) -> Result<Vec<Track>, MusicError> {
        match self.primary.radio(video_id) {
            Ok(tracks) if !tracks.is_empty() => Ok(tracks),
            _ => self.fallback.radio(video_id),
        }
    }
}
