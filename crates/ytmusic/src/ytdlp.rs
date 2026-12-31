use crate::{MusicApi, MusicError};
use serde_json::Value;
use std::process::Command;
use ymc_core::parse::watch_url;
use ymc_core::types::{Artist, Playlist, SearchHit, SearchResponse, Track};

pub struct YtDlpApi;

impl YtDlpApi {
    pub fn new() -> Self {
        Self
    }
}

impl Default for YtDlpApi {
    fn default() -> Self {
        Self::new()
    }
}

fn ytdlp_bin() -> &'static str {
    if cfg!(windows) {
        "yt-dlp.exe"
    } else {
        "yt-dlp"
    }
}

fn run_ytdlp(args: &[&str]) -> Result<String, MusicError> {
    let output = Command::new(ytdlp_bin())
        .args(args)
        .output()
        .or_else(|_| Command::new("yt-dlp").args(args).output())?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        return Err(MusicError::Message(format!(
            "yt-dlp failed: {}",
            err.trim()
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn track_from_dump(value: &Value) -> Option<Track> {
    let video_id = value
        .get("id")
        .or_else(|| value.get("videoId"))
        .and_then(|v| v.as_str())?
        .to_string();
    if video_id.len() != 11 {
        return None;
    }
    let title = value
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or(&video_id)
        .to_string();
    let artist_name = value
        .get("artist")
        .or_else(|| value.get("uploader"))
        .or_else(|| value.get("channel"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let duration = value.get("duration").and_then(|v| v.as_f64());
    let thumbnail = value
        .get("thumbnail")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .or_else(|| {
            value
                .get("thumbnails")
                .and_then(|v| v.as_array())
                .and_then(|thumbs| thumbs.last())
                .and_then(|thumb| thumb.get("url"))
                .and_then(|url| url.as_str())
                .filter(|url| !url.is_empty())
                .map(|url| url.to_string())
        });
    Some(
        Track {
            video_id,
            title,
            artists: if artist_name.is_empty() {
                Vec::new()
            } else {
                vec![Artist {
                    artist_id: String::new(),
                    name: artist_name,
                }]
            },
            album: None,
            duration,
            thumbnail,
        }
        .normalize(),
    )
}

pub fn fetch_track(video_id: &str) -> Result<Track, MusicError> {
    let url = watch_url(video_id);
    let raw = run_ytdlp(&["--dump-json", "--no-playlist", "--no-warnings", &url])?;
    let value: Value = serde_json::from_str(raw.trim())?;
    track_from_dump(&value)
        .ok_or_else(|| MusicError::Message(format!("yt-dlp returned no track for {video_id}")))
}

fn parse_dump_lines(raw: &str) -> Vec<Track> {
    raw.lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter_map(|v| track_from_dump(&v))
        .collect()
}

impl MusicApi for YtDlpApi {
    fn search(&self, query: &str) -> Result<SearchResponse, MusicError> {
        let target = format!("ytsearch20:{query}");
        let raw = run_ytdlp(&["--flat-playlist", "--dump-json", "--no-warnings", &target])?;
        let tracks = parse_dump_lines(&raw);
        Ok(SearchResponse {
            results: tracks.into_iter().map(SearchHit::Song).collect(),
        })
    }

    fn playlist(&self, playlist_id: &str) -> Result<Playlist, MusicError> {
        let url = if playlist_id.starts_with("http") {
            playlist_id.to_string()
        } else {
            format!("https://www.youtube.com/playlist?list={playlist_id}")
        };
        let raw = run_ytdlp(&["--flat-playlist", "--dump-json", "--no-warnings", &url])?;
        let tracks = parse_dump_lines(&raw);
        Ok(Playlist {
            playlist_id: playlist_id.to_string(),
            name: playlist_id.to_string(),
            tracks,
            ..Playlist::default()
        })
    }

    fn suggestions(&self, video_id: &str) -> Result<Vec<Track>, MusicError> {
        self.search(video_id).map(|r| r.songs())
    }

    fn radio(&self, video_id: &str) -> Result<Vec<Track>, MusicError> {
        let url = format!("https://www.youtube.com/watch?v={video_id}&list=RD{video_id}");
        match self.playlist(&url) {
            Ok(pl) if !pl.tracks.is_empty() => Ok(pl.tracks),
            _ => {
                let _ = watch_url(video_id);
                self.suggestions(video_id)
            }
        }
    }
}
