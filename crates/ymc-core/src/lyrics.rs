use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LyricWord {
    pub text: String,
    pub time: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LyricLine {
    pub time: f64,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_time: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<Vec<LyricWord>>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Lyrics {
    pub synced: Option<Vec<LyricLine>>,
    pub plain: Option<String>,
}

pub fn clean_track_name(title: &str, artist: &str) -> String {
    let mut cleaned = String::new();
    let mut chars = title.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '(' || ch == '[' {
            let close = if ch == '(' { ')' } else { ']' };
            let mut inner = String::new();
            let mut closed = false;
            while let Some(next) = chars.next() {
                if next == close {
                    closed = true;
                    break;
                }
                inner.push(next);
            }
            let lower = inner.to_ascii_lowercase();
            let noisy = [
                "official",
                "lyric",
                "lyrics",
                "audio",
                "video",
                "mv",
                "visualizer",
                "hd",
                "4k",
                "remaster",
                "remastered",
            ]
            .iter()
            .any(|w| {
                lower
                    .split(|c: char| !c.is_ascii_alphanumeric())
                    .any(|p| p == *w)
            });
            if !closed || !noisy {
                cleaned.push(ch);
                cleaned.push_str(&inner);
                if closed {
                    cleaned.push(close);
                }
            }
            continue;
        }
        cleaned.push(ch);
    }
    let cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    if !artist.is_empty() {
        let prefix_candidates = [" - ", " – ", " — ", ": "];
        for sep in prefix_candidates {
            let prefix = format!("{artist}{sep}");
            if cleaned
                .to_ascii_lowercase()
                .starts_with(&prefix.to_ascii_lowercase())
            {
                return cleaned[prefix.len()..].trim().to_string();
            }
        }
    }
    if cleaned.is_empty() {
        title.to_string()
    } else {
        cleaned
    }
}

pub fn parse_lrc(raw: &str) -> Vec<LyricLine> {
    let mut lines = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with('[') {
            continue;
        }
        let Some(end) = trimmed.find(']') else {
            continue;
        };
        let stamp = &trimmed[1..end];
        let text = trimmed[end + 1..].trim().to_string();
        if let Some(time) = parse_lrc_time(stamp) {
            lines.push(LyricLine {
                time,
                text,
                end_time: None,
                words: None,
            });
        }
    }
    lines.sort_by(|a, b| {
        a.time
            .partial_cmp(&b.time)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    lines
}

fn parse_lrc_time(stamp: &str) -> Option<f64> {
    let (min, rest) = stamp.split_once(':')?;
    let minutes: f64 = min.parse().ok()?;
    let seconds: f64 = rest.parse().ok()?;
    Some(minutes * 60.0 + seconds)
}

pub fn format_lyric_line(line: &LyricLine, timed: bool) -> String {
    if !timed {
        return line.text.clone();
    }
    let total = line.time.max(0.0).floor() as u64;
    let minutes = total / 60;
    let seconds = total % 60;
    format!("[{minutes:02}:{seconds:02}] {}", line.text)
}

pub fn current_line_index(lines: &[LyricLine], current_time: f64) -> Option<usize> {
    let mut idx = None;
    for (i, line) in lines.iter().enumerate() {
        if line.time <= current_time {
            idx = Some(i);
        } else {
            break;
        }
    }
    idx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_official_video_noise() {
        assert_eq!(
            clean_track_name("Never Gonna Give You Up (Official Lyric Video)", ""),
            "Never Gonna Give You Up"
        );
    }

    #[test]
    fn parses_lrc_timestamps() {
        let lines = parse_lrc("[00:12.00]Hello\n[00:15.50]World");
        assert_eq!(lines.len(), 2);
        assert_eq!(current_line_index(&lines, 13.0), Some(0));
        assert_eq!(current_line_index(&lines, 16.0), Some(1));
    }

    #[test]
    fn formats_timed_lyric_lines() {
        let line = LyricLine {
            time: 75.4,
            text: "Hello".into(),
            end_time: None,
            words: None,
        };
        assert_eq!(format_lyric_line(&line, true), "[01:15] Hello");
        assert_eq!(format_lyric_line(&line, false), "Hello");
    }
}
