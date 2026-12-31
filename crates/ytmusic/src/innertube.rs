use crate::parsers::{parse_search_json, parse_tracks_from_browse};
use crate::{MusicApi, MusicError};
use serde_json::{Value, json};
use sha1::Digest;
use ymc_core::types::{Playlist, SearchResponse, Track};

const SEARCH_URL: &str = "https://music.youtube.com/youtubei/v1/search?prettyPrint=false";
const BROWSE_URL: &str = "https://music.youtube.com/youtubei/v1/browse?prettyPrint=false";
const NEXT_URL: &str = "https://music.youtube.com/youtubei/v1/next?prettyPrint=false";
const CLIENT_VERSION: &str = "1.20251201.01.00";

pub struct InnertubeApi {
    client: reqwest::blocking::Client,
    cookie: Option<String>,
}

impl InnertubeApi {
    pub fn new(cookie: Option<String>) -> Result<Self, MusicError> {
        let client = reqwest::blocking::Client::builder()
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36")
            .build()?;
        Ok(Self { client, cookie })
    }

    pub(crate) fn context_value(&self) -> Value {
        self.context()
    }

    pub(crate) fn post_json(&self, url: &str, body: Value) -> Result<Value, MusicError> {
        self.post(url, body)
    }

    fn context(&self) -> Value {
        json!({
            "client": {
                "clientName": "WEB_REMIX",
                "clientVersion": CLIENT_VERSION,
                "hl": "en",
                "gl": "US"
            }
        })
    }

    fn post(&self, url: &str, body: Value) -> Result<Value, MusicError> {
        let mut req = self
            .client
            .post(url)
            .header("Content-Type", "application/json")
            .header("Origin", "https://music.youtube.com")
            .header("Referer", "https://music.youtube.com/");
        if let Some(cookie) = &self.cookie {
            req = req.header("Cookie", cookie);
            if let Some(hash) = sapisid_hash(cookie) {
                req = req.header("Authorization", hash);
                req = req.header("X-Origin", "https://music.youtube.com");
            }
        }
        let resp = req.json(&body).send()?;
        if !resp.status().is_success() {
            return Err(MusicError::Message(format!(
                "innertube HTTP {}",
                resp.status()
            )));
        }
        Ok(resp.json()?)
    }
}

impl MusicApi for InnertubeApi {
    fn search(&self, query: &str) -> Result<SearchResponse, MusicError> {
        let body = json!({
            "context": self.context(),
            "query": query
        });
        let json = self.post(SEARCH_URL, body)?;
        Ok(parse_search_json(&json))
    }

    fn playlist(&self, playlist_id: &str) -> Result<Playlist, MusicError> {
        let browse_id = if playlist_id.starts_with("VL") {
            playlist_id.to_string()
        } else {
            format!("VL{playlist_id}")
        };
        let body = json!({
            "context": self.context(),
            "browseId": browse_id
        });
        let json = self.post(BROWSE_URL, body)?;
        Ok(Playlist {
            playlist_id: playlist_id.to_string(),
            name: crate::parsers::parse_playlist_title(&json)
                .unwrap_or_else(|| playlist_id.to_string()),
            tracks: parse_tracks_from_browse(&json),
            ..Playlist::default()
        })
    }

    fn suggestions(&self, video_id: &str) -> Result<Vec<Track>, MusicError> {
        let body = json!({
            "context": self.context(),
            "videoId": video_id,
            "isAudioOnly": true
        });
        let json = self.post(NEXT_URL, body)?;
        Ok(parse_tracks_from_browse(&json))
    }

    fn radio(&self, video_id: &str) -> Result<Vec<Track>, MusicError> {
        let body = json!({
            "context": self.context(),
            "videoId": video_id,
            "playlistId": format!("RDAMVM{video_id}"),
            "isAudioOnly": true
        });
        let json = self.post(NEXT_URL, body)?;
        Ok(parse_tracks_from_browse(&json))
    }
}

impl InnertubeApi {
    pub fn browse(&self, browse_id: &str) -> Result<Value, MusicError> {
        let body = json!({
            "context": self.context(),
            "browseId": browse_id
        });
        self.post(BROWSE_URL, body)
    }

    pub fn get_track(&self, video_id: &str) -> Result<Option<Track>, MusicError> {
        let json = self.post(
            NEXT_URL,
            json!({
                "context": self.context(),
                "videoId": video_id,
                "isAudioOnly": true
            }),
        )?;
        Ok(parse_tracks_from_browse(&json)
            .into_iter()
            .find(|t| t.video_id == video_id)
            .or_else(|| parse_tracks_from_browse(&json).into_iter().next()))
    }

    pub fn get_album(&self, album_id: &str) -> Result<ymc_core::types::Album, MusicError> {
        let json = self.browse(album_id)?;
        let tracks = parse_tracks_from_browse(&json);
        let name = json
            .pointer("/header/musicDetailHeaderRenderer/title")
            .map(|v| v.to_string())
            .unwrap_or_else(|| album_id.to_string());
        Ok(ymc_core::types::Album {
            album_id: album_id.to_string(),
            name: name.trim_matches('"').to_string(),
            artists: tracks
                .first()
                .map(|t| t.artists.clone())
                .unwrap_or_default(),
        })
    }

    pub fn get_artist_tracks(&self, artist_id: &str) -> Result<Vec<Track>, MusicError> {
        Ok(parse_tracks_from_browse(&self.browse(artist_id)?))
    }

    pub fn get_trending(&self) -> Result<Vec<Track>, MusicError> {
        Ok(parse_tracks_from_browse(&self.browse("FEmusic_explore")?))
    }

    pub fn get_explore(&self) -> Result<Vec<Track>, MusicError> {
        self.get_trending()
    }

    pub fn get_genres(&self) -> Result<Vec<(String, String)>, MusicError> {
        let json = self.browse("FEmusic_moods_and_genres")?;
        let mut out = Vec::new();
        collect_genres(&json, &mut out);
        Ok(out)
    }

    pub fn get_new_releases(&self) -> Result<Vec<Track>, MusicError> {
        Ok(parse_tracks_from_browse(
            &self.browse("FEmusic_new_releases")?,
        ))
    }

    pub fn search_playlists(&self, query: &str) -> Result<Vec<Playlist>, MusicError> {
        let body = json!({
            "context": self.context(),
            "query": query,
            "params": "EgWKAQIoAWoKEAkQChAFEAMQBA=="
        });
        let json = self.post(SEARCH_URL, body)?;
        Ok(crate::parsers::parse_account_playlists(&json))
    }

    pub fn account_name(&self) -> Result<Option<String>, MusicError> {
        let json = self.post(
            "https://music.youtube.com/youtubei/v1/account/account_menu?prettyPrint=false",
            json!({ "context": self.context() }),
        )?;
        Ok(find_account_name(&json))
    }

    pub fn edit_playlist_membership(
        &self,
        playlist_id: &str,
        adds: &[String],
        removes: &[String],
    ) -> Result<(), MusicError> {
        let mut actions = Vec::new();
        for id in adds {
            actions.push(json!({"action":"ACTION_ADD_VIDEO","addedVideoId": id}));
        }
        if !removes.is_empty() {
            let browse = self.playlist(playlist_id)?;
            let json = self.browse(&format!("VL{}", playlist_id.trim_start_matches("VL")))?;
            let set_ids = collect_set_video_ids(&json);
            for id in removes {
                if let Some(set_id) = set_ids.get(id) {
                    actions.push(json!({
                        "action":"ACTION_REMOVE_VIDEO",
                        "removedVideoId": id,
                        "setVideoId": set_id
                    }));
                }
            }
            let _ = browse;
        }
        if actions.is_empty() {
            return Ok(());
        }
        self.post(
            "https://music.youtube.com/youtubei/v1/browse/edit_playlist?prettyPrint=false",
            json!({
                "context": self.context(),
                "playlistId": playlist_id.trim_start_matches("VL"),
                "actions": actions
            }),
        )?;
        Ok(())
    }
}

fn collect_genres(value: &Value, out: &mut Vec<(String, String)>) {
    match value {
        Value::Array(arr) => {
            for item in arr {
                collect_genres(item, out);
            }
        }
        Value::Object(map) => {
            if let Some(btn) = map.get("musicNavigationButtonRenderer") {
                let title = btn
                    .pointer("/buttonText/runs/0/text")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let browse = btn
                    .pointer("/clickCommand/browseEndpoint/browseId")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if !title.is_empty() && !browse.is_empty() {
                    out.push((title.to_string(), browse.to_string()));
                }
            }
            for child in map.values() {
                collect_genres(child, out);
            }
        }
        _ => {}
    }
}

fn sapisid_hash(cookie: &str) -> Option<String> {
    let sapisid = cookie.split(';').find_map(|part| {
        let part = part.trim();
        part.strip_prefix("SAPISID=")
            .or_else(|| part.strip_prefix("__Secure-3PAPISID="))
    })?;
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    let payload = format!("{ts} {sapisid} https://music.youtube.com");
    let digest = sha1::Sha1::digest(payload.as_bytes());
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    Some(format!("SAPISIDHASH {ts}_{hex}"))
}

fn find_account_name(value: &Value) -> Option<String> {
    match value {
        Value::Object(map) => {
            if let Some(name) = map.get("accountName").and_then(|v| v.as_str()) {
                if !name.is_empty() {
                    return Some(name.to_string());
                }
            }
            if let Some(text) = map
                .get("accountName")
                .and_then(|v| v.get("simpleText"))
                .and_then(|v| v.as_str())
            {
                return Some(text.to_string());
            }
            for child in map.values() {
                if let Some(found) = find_account_name(child) {
                    return Some(found);
                }
            }
            None
        }
        Value::Array(arr) => arr.iter().find_map(find_account_name),
        _ => None,
    }
}

fn collect_set_video_ids(value: &Value) -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    collect_set_video_ids_inner(value, &mut map);
    map
}

fn collect_set_video_ids_inner(value: &Value, map: &mut std::collections::HashMap<String, String>) {
    match value {
        Value::Array(arr) => {
            for item in arr {
                collect_set_video_ids_inner(item, map);
            }
        }
        Value::Object(obj) => {
            let video = obj
                .get("playlistItemData")
                .and_then(|v| v.get("videoId"))
                .and_then(|v| v.as_str());
            let set_id = obj
                .get("playlistItemData")
                .and_then(|v| v.get("playlistSetVideoId"))
                .and_then(|v| v.as_str());
            if let (Some(video), Some(set_id)) = (video, set_id) {
                map.insert(video.to_string(), set_id.to_string());
            }
            for child in obj.values() {
                collect_set_video_ids_inner(child, map);
            }
        }
        _ => {}
    }
}
