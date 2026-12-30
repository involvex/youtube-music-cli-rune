use serde_json::Value;
use ymc_core::types::{Artist, Playlist, SearchHit, SearchResponse, Track};

fn as_str<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(|v| v.as_str())
}

fn text_runs(value: &Value) -> String {
    if let Some(s) = value.as_str() {
        return s.to_string();
    }
    if let Some(simple) = value.get("simpleText").and_then(|v| v.as_str()) {
        return simple.to_string();
    }
    if let Some(runs) = value.get("runs").and_then(|v| v.as_array()) {
        return runs
            .iter()
            .filter_map(|r| r.get("text").and_then(|t| t.as_str()))
            .collect::<Vec<_>>()
            .join("");
    }
    String::new()
}

fn video_id_from(value: &Value) -> Option<String> {
    if let Some(id) = as_str(value, "videoId") {
        return Some(id.to_string());
    }
    value
        .pointer("/playlistItemData/videoId")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .or_else(|| {
            value
                .pointer("/navigationEndpoint/watchEndpoint/videoId")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
        })
}

fn collect_tracks(value: &Value, out: &mut Vec<Track>, seen: &mut std::collections::HashSet<String>) {
    match value {
        Value::Array(arr) => {
            for item in arr {
                collect_tracks(item, out, seen);
            }
        }
        Value::Object(_) => {
            if let Some(id) = video_id_from(value) {
                if seen.insert(id.clone()) {
                    let title = value
                        .get("title")
                        .map(text_runs)
                        .filter(|s| !s.is_empty())
                        .or_else(|| {
                            value
                                .pointer("/flexColumns/0/musicResponsiveListItemFlexColumnRenderer/text")
                                .map(text_runs)
                        })
                        .unwrap_or_else(|| id.clone());
                    let artist = value
                        .get("artists")
                        .and_then(|a| a.as_array())
                        .and_then(|a| a.first())
                        .and_then(|a| a.get("name"))
                        .and_then(|n| n.as_str())
                        .map(|s| s.to_string())
                        .or_else(|| {
                            value
                                .pointer("/flexColumns/1/musicResponsiveListItemFlexColumnRenderer/text")
                                .map(text_runs)
                        })
                        .unwrap_or_default();
                    out.push(Track {
                        video_id: id,
                        title,
                        artists: if artist.is_empty() {
                            Vec::new()
                        } else {
                            vec![Artist {
                                artist_id: String::new(),
                                name: artist,
                            }]
                        },
                        album: None,
                        duration: None,
                        thumbnail: None,
                    });
                }
            }
            if let Some(obj) = value.as_object() {
                for child in obj.values() {
                    collect_tracks(child, out, seen);
                }
            }
        }
        _ => {}
    }
}

pub fn parse_tracks_from_browse(root: &Value) -> Vec<Track> {
    let mut tracks = Vec::new();
    collect_tracks(root, &mut tracks, &mut std::collections::HashSet::new());
    tracks.truncate(500);
    tracks
}

pub fn parse_search_json(root: &Value) -> SearchResponse {
    let mut results: Vec<SearchHit> = parse_tracks_from_browse(root)
        .into_iter()
        .map(SearchHit::Song)
        .collect();
    for playlist in parse_account_playlists(root) {
        results.push(SearchHit::Playlist(playlist));
    }
    SearchResponse { results }
}

fn collect_playlist_nodes(value: &Value, out: &mut Vec<Playlist>, seen: &mut std::collections::HashSet<String>) {
    match value {
        Value::Array(arr) => {
            for item in arr {
                collect_playlist_nodes(item, out, seen);
            }
        }
        Value::Object(_) => {
            let playlist_id = value
                .get("playlistId")
                .and_then(|v| v.as_str())
                .or_else(|| {
                    value
                        .pointer("/navigationEndpoint/browseEndpoint/browseId")
                        .and_then(|v| v.as_str())
                        .map(|id| id.trim_start_matches("VL"))
                });
            if let Some(id) = playlist_id {
                let looks_like = id.starts_with("PL")
                    || id.starts_with("OL")
                    || id.starts_with("RD")
                    || id.starts_with("VL")
                    || id == "LM";
                if looks_like && seen.insert(id.to_string()) {
                    let name = value
                        .get("title")
                        .map(text_runs)
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| id.to_string());
                    out.push(Playlist {
                        playlist_id: id.trim_start_matches("VL").to_string(),
                        name,
                        tracks: Vec::new(),
                        ..Playlist::default()
                    });
                }
            }
            if let Some(obj) = value.as_object() {
                for child in obj.values() {
                    collect_playlist_nodes(child, out, seen);
                }
            }
        }
        _ => {}
    }
}

pub fn parse_account_playlists(root: &Value) -> Vec<Playlist> {
    let mut playlists = Vec::new();
    collect_playlist_nodes(root, &mut playlists, &mut std::collections::HashSet::new());
    playlists.truncate(200);
    playlists
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn walks_video_ids() {
        let doc = json!({
            "contents": [{
                "musicResponsiveListItemRenderer": {
                    "playlistItemData": { "videoId": "dQw4w9wgGcQ" },
                    "flexColumns": [
                        { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Never Gonna Give You Up" }] } } },
                        { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Rick Astley" }] } } }
                    ]
                }
            }]
        });
        let tracks = parse_tracks_from_browse(&doc);
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].video_id, "dQw4w9wgGcQ");
        assert_eq!(tracks[0].title, "Never Gonna Give You Up");
    }
}
