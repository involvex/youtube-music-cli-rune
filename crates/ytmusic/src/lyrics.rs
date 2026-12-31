use crate::MusicError;
use serde_json::Value;
use ymc_core::lyrics::{LyricLine, LyricWord, Lyrics, clean_track_name, parse_lrc};

const MUSIXMATCH_BASE: &str = "https://apic-desktop.musixmatch.com/ws/1.1";
const APP_ID: &str = "web-desktop-app-v1.0";

pub fn fetch_lyrics(
    title: &str,
    artist: &str,
    duration: Option<f64>,
) -> Result<Lyrics, MusicError> {
    let cleaned = clean_track_name(title, artist);
    if let Ok(rich) = fetch_musixmatch(&cleaned, artist, duration) {
        if rich.synced.as_ref().is_some_and(|l| !l.is_empty()) {
            return Ok(rich);
        }
    }
    fetch_lrclib(&cleaned, artist, duration)
}

fn fetch_lrclib(title: &str, artist: &str, duration: Option<f64>) -> Result<Lyrics, MusicError> {
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()?;
    let mut url = format!(
        "https://lrclib.net/api/get?track_name={}&artist_name={}",
        urlencoding_lite(title),
        urlencoding_lite(artist)
    );
    if let Some(d) = duration {
        url.push_str(&format!("&duration={}", d.round() as i64));
    }
    let resp = client.get(&url).send()?;
    if !resp.status().is_success() {
        return Ok(Lyrics::default());
    }
    let json: Value = resp.json()?;
    let synced = json
        .get("syncedLyrics")
        .and_then(|v| v.as_str())
        .map(parse_lrc)
        .filter(|l| !l.is_empty());
    let plain = json
        .get("plainLyrics")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    Ok(Lyrics { synced, plain })
}

fn fetch_musixmatch(
    title: &str,
    artist: &str,
    duration: Option<f64>,
) -> Result<Lyrics, MusicError> {
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .user_agent("Mozilla/5.0")
        .build()?;
    let token_url = format!("{MUSIXMATCH_BASE}/token.get?app_id={APP_ID}&user_language=en");
    let token_json: Value = client.get(token_url).send()?.json()?;
    let token = token_json
        .pointer("/message/body/user_token")
        .and_then(|v| v.as_str())
        .ok_or_else(|| MusicError::Message("musixmatch token missing".into()))?;
    let mut search = format!(
        "{MUSIXMATCH_BASE}/track.search?app_id={APP_ID}&usertoken={}&q_track={}&q_artist={}&page_size=5&page=1",
        urlencoding_lite(token),
        urlencoding_lite(title),
        urlencoding_lite(artist)
    );
    if let Some(d) = duration {
        search.push_str(&format!("&q_duration={}", d.round() as i64));
    }
    let search_json: Value = client.get(search).send()?.json()?;
    let track_id = search_json
        .pointer("/message/body/track_list/0/track/track_id")
        .and_then(|v| v.as_i64())
        .ok_or_else(|| MusicError::Message("musixmatch track missing".into()))?;
    let rich_url = format!(
        "{MUSIXMATCH_BASE}/track.richsync.get?app_id={APP_ID}&usertoken={}&track_id={track_id}",
        urlencoding_lite(token)
    );
    let rich_json: Value = client.get(rich_url).send()?.json()?;
    let body = rich_json
        .pointer("/message/body/richsync/richsync_body")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let lines = parse_richsync(body);
    if lines.is_empty() {
        return Ok(Lyrics::default());
    }
    Ok(Lyrics {
        synced: Some(lines),
        plain: None,
    })
}

fn parse_richsync(raw: &str) -> Vec<LyricLine> {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    let mut lines = Vec::new();
    for item in items {
        let start = item.get("ts").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let end = item.get("te").and_then(|v| v.as_f64());
        let text = item
            .get("x")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let mut words = Vec::new();
        if let Some(list) = item.get("l").and_then(|v| v.as_array()) {
            for word in list {
                let label = word.get("c").and_then(|v| v.as_str()).unwrap_or("");
                let offset = word.get("o").and_then(|v| v.as_f64()).unwrap_or(0.0);
                if !label.is_empty() {
                    words.push(LyricWord {
                        text: label.to_string(),
                        time: start + offset,
                    });
                }
            }
        }
        if text.is_empty() && words.is_empty() {
            continue;
        }
        lines.push(LyricLine {
            time: start,
            text,
            end_time: end,
            words: if words.is_empty() { None } else { Some(words) },
        });
    }
    lines
}

fn urlencoding_lite(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}
