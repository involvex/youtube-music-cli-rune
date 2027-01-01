use crate::{MusicError, default_api};
use serde_json::Value;
use ymc_core::parse::parse_playlist_id;
use ymc_core::types::{Playlist, Track};

pub fn import_playlist(
    source: &str,
    url: &str,
    name: Option<&str>,
) -> Result<Playlist, MusicError> {
    match source {
        "youtube" => import_youtube(url, name),
        "spotify" => import_spotify(url, name),
        other => Err(MusicError::Message(format!(
            "unknown import source {other}; use youtube or spotify"
        ))),
    }
}

fn import_youtube(url: &str, name: Option<&str>) -> Result<Playlist, MusicError> {
    let id = parse_playlist_id(url)
        .ok_or_else(|| MusicError::Message("Provide a YouTube playlist URL or id".into()))?;
    let mut playlist = default_api().playlist(&id)?;
    if let Some(name) = name {
        playlist.name = name.to_string();
    }
    Ok(playlist)
}

fn import_spotify(url: &str, name: Option<&str>) -> Result<Playlist, MusicError> {
    let id = extract_spotify_id(url)
        .ok_or_else(|| MusicError::Message("Provide a Spotify playlist URL or id".into()))?;
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .build()?;
    let meta: Value = client
        .get(format!(
            "https://open.spotify.com/oembed?url={}",
            urlencoding_lite(&format!("https://open.spotify.com/playlist/{id}"))
        ))
        .send()?
        .json()
        .unwrap_or(Value::Null);
    let playlist_name = name
        .map(|s| s.to_string())
        .or_else(|| {
            meta.get("title")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
        })
        .unwrap_or_else(|| format!("Spotify {id}"));
    let api = format!("https://api.spotify.com/v1/playlists/{id}/tracks?limit=50");
    let tracks_json: Value = client.get(api).send()?.json().unwrap_or(Value::Null);
    let mut matched = Vec::new();
    if let Some(items) = tracks_json.get("items").and_then(|v| v.as_array()) {
        for item in items {
            let track = item.get("track").cloned().unwrap_or(Value::Null);
            let title = track.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let artist = track
                .pointer("/artists/0/name")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if title.is_empty() {
                continue;
            }
            let query = format!("{artist} {title}");
            if let Ok(found) = default_api().search(&query) {
                if let Some(song) = found.songs().into_iter().next() {
                    matched.push(song);
                }
            }
        }
    }
    if matched.is_empty() {
        matched = default_api().search(&playlist_name)?.songs();
        matched.truncate(20);
    }
    Ok(Playlist {
        playlist_id: format!("spotify-{id}"),
        name: playlist_name,
        tracks: matched,
        ..Playlist::default()
    })
}

fn extract_spotify_id(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.len() == 22 && trimmed.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Some(trimmed.to_string());
    }
    if let Some(rest) = trimmed.strip_prefix("spotify:playlist:") {
        return Some(rest.to_string());
    }
    trimmed
        .split("/playlist/")
        .nth(1)
        .map(|s| s.split(['?', '/']).next().unwrap_or(s).to_string())
        .filter(|s| !s.is_empty())
}

fn urlencoding_lite(s: &str) -> String {
    s.replace(':', "%3A").replace('/', "%2F")
}

#[allow(dead_code)]
fn _keep(_: Track) {}
