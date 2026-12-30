use crate::parsers::{parse_account_playlists, parse_tracks_from_browse};
use crate::{InnertubeApi, MusicError};
use serde_json::json;
use ymc_core::types::{Playlist, Track};

pub const LIKED_MUSIC_PLAYLIST_ID: &str = "LM";
pub const LIKED_MUSIC_BROWSE_ID: &str = "FEmusic_liked_videos";
pub const MAX_ACCOUNT_PLAYLISTS: usize = 200;
pub const MAX_LIKED_SONGS: usize = 500;

impl InnertubeApi {
    pub fn liked_songs(&self) -> Result<Vec<Track>, MusicError> {
        let body = json!({
            "context": self.context_value(),
            "browseId": LIKED_MUSIC_BROWSE_ID
        });
        let json = self.post_json(
            "https://music.youtube.com/youtubei/v1/browse?prettyPrint=false",
            body,
        )?;
        let mut tracks = parse_tracks_from_browse(&json);
        tracks.truncate(MAX_LIKED_SONGS);
        Ok(tracks)
    }

    pub fn library_playlists(&self) -> Result<Vec<Playlist>, MusicError> {
        let body = json!({
            "context": self.context_value(),
            "browseId": "FEmusic_liked_playlists"
        });
        let json = self.post_json(
            "https://music.youtube.com/youtubei/v1/browse?prettyPrint=false",
            body,
        )?;
        let mut playlists = parse_account_playlists(&json);
        playlists.truncate(MAX_ACCOUNT_PLAYLISTS);
        Ok(playlists)
    }
}
