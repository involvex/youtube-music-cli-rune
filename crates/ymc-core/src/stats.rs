use crate::smart::{aggregate_history, HistoryEntry};
use crate::types::Track;
use std::collections::HashMap;

#[derive(Debug, Clone, Default)]
pub struct ListeningStats {
    pub total_plays: usize,
    pub unique_tracks: usize,
    pub top_tracks: Vec<(Track, usize)>,
    pub top_artists: Vec<(String, usize)>,
}

pub fn compute_stats(entries: &[HistoryEntry]) -> ListeningStats {
    let aggs = aggregate_history(entries, None);
    let mut artists: HashMap<String, usize> = HashMap::new();
    for entry in entries {
        let name = entry.track.artist_names();
        if !name.is_empty() {
            *artists.entry(name).or_default() += 1;
        }
    }
    let mut top_artists: Vec<_> = artists.into_iter().collect();
    top_artists.sort_by(|a, b| b.1.cmp(&a.1));
    top_artists.truncate(10);
    ListeningStats {
        total_plays: entries.len(),
        unique_tracks: aggs.len(),
        top_tracks: aggs.iter().take(10).map(|a| (a.track.clone(), a.play_count)).collect(),
        top_artists,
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
