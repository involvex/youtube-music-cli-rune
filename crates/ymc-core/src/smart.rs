use crate::types::Track;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub track: Track,
    #[serde(default, deserialize_with = "crate::timestamps::deserialize_timestamp")]
    pub played_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SmartRule {
    TopTracks7d,
    TopTracksAll,
    Rediscover,
    TopArtistDeepDive,
}

impl SmartRule {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "top_tracks_7d" => Some(Self::TopTracks7d),
            "top_tracks_all" => Some(Self::TopTracksAll),
            "rediscover" => Some(Self::Rediscover),
            "top_artist_deep_dive" => Some(Self::TopArtistDeepDive),
            _ => None,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::TopTracks7d => "top_tracks_7d",
            Self::TopTracksAll => "top_tracks_all",
            Self::Rediscover => "rediscover",
            Self::TopArtistDeepDive => "top_artist_deep_dive",
        }
    }

    fn default_limit(self) -> usize {
        match self {
            Self::TopTracks7d => 25,
            Self::TopTracksAll => 40,
            Self::Rediscover => 25,
            Self::TopArtistDeepDive => 30,
        }
    }
}

#[derive(Debug, Clone)]
pub struct TrackAggregate {
    pub track: Track,
    pub play_count: usize,
    pub last_played_at: String,
}

pub fn aggregate_history(entries: &[HistoryEntry], since_ms: Option<i64>) -> Vec<TrackAggregate> {
    let mut by_id: HashMap<String, TrackAggregate> = HashMap::new();
    for entry in entries {
        if let Some(since) = since_ms {
            if parse_iso_ms(&entry.played_at).is_some_and(|ms| ms < since) {
                continue;
            }
        }
        let slot = by_id
            .entry(entry.track.video_id.clone())
            .or_insert(TrackAggregate {
                track: entry.track.clone(),
                play_count: 0,
                last_played_at: entry.played_at.clone(),
            });
        slot.play_count += 1;
        if entry.played_at > slot.last_played_at {
            slot.last_played_at = entry.played_at.clone();
            slot.track = entry.track.clone();
        }
    }
    let mut out: Vec<_> = by_id.into_values().collect();
    out.sort_by(|a, b| b.play_count.cmp(&a.play_count));
    out
}

fn parse_iso_ms(raw: &str) -> Option<i64> {
    crate::timestamps::parse_timestamp_ms(raw)
}

pub fn apply_smart_rule(
    entries: &[HistoryEntry],
    rule: SmartRule,
    limit: Option<usize>,
    now_ms: i64,
) -> Vec<Track> {
    let limit = limit.unwrap_or_else(|| rule.default_limit()).max(1);
    match rule {
        SmartRule::TopTracks7d => aggregate_history(entries, Some(now_ms - 7 * 86_400_000))
            .into_iter()
            .take(limit)
            .map(|a| a.track)
            .collect(),
        SmartRule::TopTracksAll => aggregate_history(entries, None)
            .into_iter()
            .take(limit)
            .map(|a| a.track)
            .collect(),
        SmartRule::Rediscover => {
            let cutoff = now_ms - 30 * 86_400_000;
            let mut aggs = aggregate_history(entries, None);
            aggs.retain(|a| parse_iso_ms(&a.last_played_at).is_some_and(|ms| ms < cutoff));
            aggs.into_iter().take(limit).map(|a| a.track).collect()
        }
        SmartRule::TopArtistDeepDive => {
            let aggs = aggregate_history(entries, None);
            let Some(top) = aggs.first() else {
                return Vec::new();
            };
            let artist = top.track.artist_names();
            aggs.into_iter()
                .filter(|a| a.track.artist_names() == artist)
                .take(limit)
                .map(|a| a.track)
                .collect()
        }
    }
}
