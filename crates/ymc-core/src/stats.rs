use crate::smart::{HistoryEntry, aggregate_history};
use crate::timestamps::parse_timestamp_ms;
use crate::types::Track;
use std::collections::HashMap;

#[derive(Debug, Clone, Default)]
pub struct ListeningStats {
    pub total_plays: usize,
    pub unique_tracks: usize,
    pub listening_seconds: f64,
    pub top_tracks: Vec<(Track, usize)>,
    pub top_artists: Vec<(String, usize)>,
}

pub fn compute_stats(entries: &[HistoryEntry]) -> ListeningStats {
    compute_stats_since(entries, None)
}

pub fn compute_stats_since(entries: &[HistoryEntry], since_ms: Option<i64>) -> ListeningStats {
    let filtered: Vec<HistoryEntry> = entries
        .iter()
        .filter(|entry| match since_ms {
            Some(since) => parse_timestamp_ms(&entry.played_at).is_some_and(|ms| ms >= since),
            None => true,
        })
        .cloned()
        .collect();
    let aggs = aggregate_history(&filtered, since_ms);
    let mut artists: HashMap<String, usize> = HashMap::new();
    let mut listening_seconds = 0.0;
    for entry in &filtered {
        let name = entry.track.artist_names();
        if !name.is_empty() {
            *artists.entry(name).or_default() += 1;
        }
        if let Some(duration) = entry.track.duration {
            if duration.is_finite() && duration > 0.0 {
                listening_seconds += duration;
            }
        }
    }
    let mut top_artists: Vec<_> = artists.into_iter().collect();
    top_artists.sort_by(|a, b| b.1.cmp(&a.1));
    top_artists.truncate(10);
    ListeningStats {
        total_plays: filtered.len(),
        unique_tracks: aggs.len(),
        listening_seconds,
        top_tracks: aggs
            .iter()
            .take(10)
            .map(|a| (a.track.clone(), a.play_count))
            .collect(),
        top_artists,
    }
}

pub fn format_listening_time(seconds: f64) -> String {
    if !seconds.is_finite() || seconds <= 0.0 {
        return "0m".into();
    }
    let total = seconds as i64;
    let hours = total / 3600;
    let minutes = (total % 3600) / 60;
    if hours > 0 {
        format!("{hours}h {minutes}m")
    } else {
        format!("{minutes}m")
    }
}

pub fn share_text(stats: &ListeningStats) -> String {
    let mut out = format!(
        "youtube-music-cli stats\n{} plays · {} unique tracks\n",
        stats.total_plays, stats.unique_tracks
    );
    if let Some((track, count)) = stats.top_tracks.first() {
        out.push_str(&format!(
            "Top track: {} — {} ({count} plays)\n",
            track.title,
            track.artist_names()
        ));
    }
    out
}

pub fn recap_html(stats: &ListeningStats, year: i32) -> String {
    let mut rows = String::new();
    for (track, count) in &stats.top_tracks {
        rows.push_str(&format!(
            "<tr><td>{}</td><td>{}</td><td>{count}</td></tr>",
            html_escape(&track.title),
            html_escape(&track.artist_names())
        ));
    }
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>YMC recap {year}</title>\
         <style>body{{font-family:Inter,sans-serif;background:#111;color:#eee;padding:32px}}\
         table{{border-collapse:collapse;width:100%}}td,th{{border-bottom:1px solid #333;padding:8px;text-align:left}}</style>\
         </head><body><h1>{year} listening recap</h1><p>{} plays · {} unique tracks</p>\
         <table><thead><tr><th>Track</th><th>Artist</th><th>Plays</th></tr></thead><tbody>{rows}</tbody></table></body></html>",
        stats.total_plays, stats.unique_tracks
    )
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Track;

    fn entry(id: &str, played_at: &str, duration: f64) -> HistoryEntry {
        let mut track = Track::from_id(id);
        track.duration = Some(duration);
        track.artists = vec![crate::types::Artist {
            artist_id: String::new(),
            name: "Artist".into(),
        }];
        HistoryEntry {
            track,
            played_at: played_at.into(),
        }
    }

    #[test]
    fn since_filter_and_listening_time() {
        let entries = vec![
            entry("new", "2026-12-20T00:00:00.000Z", 120.0),
            entry("old", "2026-01-01T00:00:00.000Z", 60.0),
        ];
        let all = compute_stats(&entries);
        assert_eq!(all.total_plays, 2);
        assert_eq!(all.listening_seconds, 180.0);
        let since = parse_timestamp_ms("2026-12-01T00:00:00.000Z");
        let recent = compute_stats_since(&entries, since);
        assert_eq!(recent.total_plays, 1);
        assert_eq!(recent.unique_tracks, 1);
        assert_eq!(recent.listening_seconds, 120.0);
        assert_eq!(format_listening_time(recent.listening_seconds), "2m");
        assert!(share_text(&all).contains("2 plays"));
    }
}
