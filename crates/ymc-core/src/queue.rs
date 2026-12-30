use crate::parse::parse_play_target_line;
use crate::types::{Playlist, Track};
use serde_json::Value;

fn is_track_value(value: &Value) -> Option<Track> {
    let track: Track = serde_json::from_value(value.clone()).ok()?;
    if track.video_id.is_empty() {
        None
    } else {
        Some(track.normalize())
    }
}

pub fn parse_queue_json(raw: &str) -> Vec<Track> {
    let Ok(parsed) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    if let Some(arr) = parsed.as_array() {
        return arr.iter().filter_map(is_track_value).collect();
    }
    if let Some(obj) = parsed.as_object() {
        let tracks = obj.get("tracks").or_else(|| obj.get("queue"));
        if let Some(arr) = tracks.and_then(|v| v.as_array()) {
            return arr.iter().filter_map(is_track_value).collect();
        }
    }
    Vec::new()
}

pub fn parse_queue_m3u8(raw: &str) -> Vec<Track> {
    let mut tracks = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut pending_title = String::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("#EXTINF:") {
            pending_title = rest
                .split_once(',')
                .map(|(_, title)| title.trim().to_string())
                .unwrap_or_default();
            continue;
        }
        if trimmed.starts_with('#') {
            continue;
        }
        let Some(video_id) = parse_play_target_line(trimmed) else {
            pending_title.clear();
            continue;
        };
        if !seen.insert(video_id.clone()) {
            pending_title.clear();
            continue;
        }
        tracks.push(Track {
            title: if pending_title.is_empty() {
                video_id.clone()
            } else {
                pending_title.clone()
            },
            video_id,
            ..Track::default()
        });
        pending_title.clear();
    }
    tracks
}

pub fn parse_queue_file(path: &str, raw: &str) -> Vec<Track> {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".m3u8") || lower.ends_with(".m3u") {
        return parse_queue_m3u8(raw);
    }
    if lower.ends_with(".json") {
        return parse_queue_json(raw);
    }
    let trimmed = raw.trim();
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        parse_queue_json(raw)
    } else {
        parse_queue_m3u8(raw)
    }
}

pub fn tracks_to_queue_playlist(tracks: Vec<Track>, name: &str) -> Playlist {
    Playlist {
        playlist_id: "queue-import".into(),
        name: name.into(),
        tracks,
        ..Playlist::default()
    }
}

pub fn collect_queue_tracks(
    queue: &[Track],
    queue_position: usize,
    current: Option<&Track>,
) -> Vec<Track> {
    if !queue.is_empty() {
        let start = queue_position.min(queue.len() - 1);
        return queue[start..].to_vec();
    }
    current.cloned().into_iter().collect()
}

pub fn queue_to_m3u8(tracks: &[Track]) -> String {
    let mut out = String::from("#EXTM3U\n");
    for track in tracks {
        out.push_str(&format!(
            "#EXTINF:{},{}\n{}\n",
            track.duration.unwrap_or(-1.0) as i64,
            track.title,
            track.watch_url()
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_playlist_object() {
        let parsed = parse_queue_json(r#"{"tracks":[{"videoId":"dQw4w9wgGcQ","title":"Song"}]}"#);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].video_id, "dQw4w9wgGcQ");
        assert_eq!(parsed[0].title, "Song");
    }

    #[test]
    fn m3u8_youtube_urls() {
        let parsed = parse_queue_m3u8(
            "#EXTM3U\n#EXTINF:-1,Never Gonna Give You Up\nhttps://www.youtube.com/watch?v=dQw4w9wgGcQ\n",
        );
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].video_id, "dQw4w9wgGcQ");
        assert_eq!(parsed[0].title, "Never Gonna Give You Up");
    }

    #[test]
    fn detects_json_from_path() {
        let tracks = r#"{"queue":[{"videoId":"dQw4w9wgGcQ","title":"A","artists":[]},{"videoId":"oHg5SJYRHA0","title":"B","artists":[]}]}"#;
        let ids: Vec<_> = parse_queue_file("queue.json", tracks)
            .into_iter()
            .map(|t| t.video_id)
            .collect();
        assert_eq!(ids, vec!["dQw4w9wgGcQ", "oHg5SJYRHA0"]);
    }

    #[test]
    fn collect_from_position() {
        let tracks = vec![
            Track::from_id("a"),
            Track::from_id("b"),
            Track::from_id("c"),
        ];
        let ids: Vec<_> = collect_queue_tracks(&tracks, 1, None)
            .into_iter()
            .map(|t| t.video_id)
            .collect();
        assert_eq!(ids, vec!["b", "c"]);
    }
}
