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

fn last_thumbnail_url(thumbs: Option<&Value>) -> Option<String> {
    thumbs?.as_array()?.iter().rev().find_map(|thumb| {
        thumb
            .get("url")
            .and_then(|url| url.as_str())
            .filter(|url| !url.is_empty())
            .map(|url| url.to_string())
    })
}

fn thumbnail_from(value: &Value) -> Option<String> {
    const POINTERS: &[&str] = &[
        "/thumbnail/musicThumbnailRenderer/thumbnail/thumbnails",
        "/thumbnailRenderer/musicThumbnailRenderer/thumbnail/thumbnails",
        "/thumbnail/thumbnails",
        "/thumbnailRenderer/thumbnail/thumbnails",
    ];
    for pointer in POINTERS {
        if let Some(url) = last_thumbnail_url(value.pointer(pointer)) {
            return Some(url);
        }
    }
    value
        .get("thumbnail")
        .and_then(|thumb| thumb.as_str())
        .filter(|url| !url.is_empty())
        .map(|url| url.to_string())
}

fn parse_clock_seconds(raw: &str) -> Option<f64> {
    let parts: Vec<&str> = raw.trim().split(':').collect();
    if parts.len() < 2 || parts.len() > 3 {
        return None;
    }
    let mut nums = Vec::with_capacity(parts.len());
    for part in parts {
        nums.push(part.parse::<u64>().ok()?);
    }
    let seconds = if nums.len() == 2 {
        nums[0] * 60 + nums[1]
    } else {
        nums[0] * 3600 + nums[1] * 60 + nums[2]
    };
    Some(seconds as f64)
}

fn duration_from(value: &Value) -> Option<f64> {
    if let Some(seconds) = value.get("duration").and_then(|v| v.as_f64()) {
        return Some(seconds);
    }
    if let Some(seconds) = value
        .get("lengthSeconds")
        .and_then(|v| v.as_str())
        .and_then(|s| s.parse::<f64>().ok())
    {
        return Some(seconds);
    }
    let text = value
        .get("lengthText")
        .map(text_runs)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            value
                .pointer("/fixedColumns/0/musicResponsiveListItemFixedColumnRenderer/text")
                .map(text_runs)
                .filter(|s| !s.is_empty())
        })?;
    parse_clock_seconds(&text)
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

fn collect_tracks(
    value: &Value,
    out: &mut Vec<Track>,
    seen: &mut std::collections::HashSet<String>,
) {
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
                                .pointer(
                                    "/flexColumns/0/musicResponsiveListItemFlexColumnRenderer/text",
                                )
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
                                .pointer(
                                    "/flexColumns/1/musicResponsiveListItemFlexColumnRenderer/text",
                                )
                                .map(text_runs)
                        })
                        .unwrap_or_default();
                    out.push(
                        Track {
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
                            duration: duration_from(value),
                            thumbnail: thumbnail_from(value),
                        }
                        .normalize(),
                    );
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

fn collect_playlist_nodes(
    value: &Value,
    out: &mut Vec<Playlist>,
    seen: &mut std::collections::HashSet<String>,
) {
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

pub fn parse_playlist_title(root: &Value) -> Option<String> {
    const POINTERS: &[&str] = &[
        "/header/musicDetailHeaderRenderer/title",
        "/header/musicResponsiveHeaderRenderer/title",
        "/header/musicEditablePlaylistDetailHeaderRenderer/header/musicResponsiveHeaderRenderer/title",
        "/header/musicHeaderRenderer/title",
    ];
    for pointer in POINTERS {
        if let Some(value) = root.pointer(pointer) {
            let title = text_runs(value);
            if !title.is_empty() {
                return Some(title);
            }
        }
    }
    None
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
        assert_eq!(
            tracks[0].thumbnail.as_deref(),
            Some("https://i.ytimg.com/vi/dQw4w9wgGcQ/hqdefault.jpg")
        );
    }

    #[test]
    fn extracts_list_item_thumbnail_and_duration() {
        let doc = json!({
            "musicResponsiveListItemRenderer": {
                "playlistItemData": { "videoId": "dQw4w9wgGcQ" },
                "flexColumns": [
                    { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Never Gonna Give You Up" }] } } },
                    { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Rick Astley" }] } } }
                ],
                "fixedColumns": [
                    { "musicResponsiveListItemFixedColumnRenderer": { "text": { "runs": [{ "text": "3:32" }] } } }
                ],
                "thumbnail": {
                    "musicThumbnailRenderer": {
                        "thumbnail": {
                            "thumbnails": [
                                { "url": "https://lh3.googleusercontent.com/small", "width": 60, "height": 60 },
                                { "url": "https://lh3.googleusercontent.com/large", "width": 226, "height": 226 }
                            ]
                        }
                    }
                }
            }
        });
        let tracks = parse_tracks_from_browse(&doc);
        assert_eq!(
            tracks[0].thumbnail.as_deref(),
            Some("https://lh3.googleusercontent.com/large")
        );
        assert_eq!(tracks[0].duration, Some(212.0));
    }

    #[test]
    fn extracts_two_row_thumbnail() {
        let doc = json!({
            "musicTwoRowItemRenderer": {
                "title": { "runs": [{ "text": "Song" }] },
                "navigationEndpoint": { "watchEndpoint": { "videoId": "dQw4w9wgGcQ" } },
                "thumbnailRenderer": {
                    "musicThumbnailRenderer": {
                        "thumbnail": {
                            "thumbnails": [
                                { "url": "https://lh3.googleusercontent.com/two-row", "width": 544, "height": 544 }
                            ]
                        }
                    }
                }
            }
        });
        let tracks = parse_tracks_from_browse(&doc);
        assert_eq!(
            tracks[0].thumbnail.as_deref(),
            Some("https://lh3.googleusercontent.com/two-row")
        );
    }

    #[test]
    fn reads_playlist_header_title() {
        let doc = json!({
            "header": {
                "musicDetailHeaderRenderer": {
                    "title": { "runs": [{ "text": "Liked Music" }] }
                }
            }
        });
        assert_eq!(parse_playlist_title(&doc).as_deref(), Some("Liked Music"));
    }
}
