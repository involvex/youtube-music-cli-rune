use crate::types::Track;
use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistTrackDiff {
    pub added: usize,
    pub removed: usize,
    pub unchanged: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistMembershipDiff {
    pub local_adds: Vec<String>,
    pub local_removes: Vec<String>,
    pub remote_adds: Vec<String>,
    pub remote_removes: Vec<String>,
}

pub fn track_video_ids(tracks: &[Track]) -> Vec<String> {
    let mut ids = Vec::new();
    let mut seen = HashSet::new();
    for track in tracks {
        let id = track.video_id.trim();
        if id.is_empty() || !seen.insert(id.to_string()) {
            continue;
        }
        ids.push(id.to_string());
    }
    ids
}

pub fn diff_playlist_tracks(previous: &[Track], incoming: &[Track]) -> PlaylistTrackDiff {
    let prev: HashSet<_> = track_video_ids(previous).into_iter().collect();
    let next: HashSet<_> = track_video_ids(incoming).into_iter().collect();
    let mut added = 0;
    let mut unchanged = 0;
    for id in &next {
        if prev.contains(id) {
            unchanged += 1;
        } else {
            added += 1;
        }
    }
    let removed = prev.iter().filter(|id| !next.contains(*id)).count();
    PlaylistTrackDiff {
        added,
        removed,
        unchanged,
    }
}

pub fn diff_playlist_membership(
    baseline_ids: &[String],
    local_ids: &[String],
    remote_ids: &[String],
) -> PlaylistMembershipDiff {
    let baseline: HashSet<_> = baseline_ids
        .iter()
        .filter(|id| !id.is_empty())
        .cloned()
        .collect();
    let local: HashSet<_> = local_ids
        .iter()
        .filter(|id| !id.is_empty())
        .cloned()
        .collect();
    let remote: HashSet<_> = remote_ids
        .iter()
        .filter(|id| !id.is_empty())
        .cloned()
        .collect();
    PlaylistMembershipDiff {
        local_adds: local.difference(&baseline).cloned().collect(),
        local_removes: baseline.difference(&local).cloned().collect(),
        remote_adds: remote.difference(&baseline).cloned().collect(),
        remote_removes: baseline.difference(&remote).cloned().collect(),
    }
}

pub fn has_local_membership_changes(diff: &PlaylistMembershipDiff) -> bool {
    !diff.local_adds.is_empty() || !diff.local_removes.is_empty()
}

pub fn has_membership_conflict(diff: &PlaylistMembershipDiff) -> bool {
    has_local_membership_changes(diff)
        && (!diff.remote_adds.is_empty() || !diff.remote_removes.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_way_local_add() {
        let diff = diff_playlist_membership(
            &["a".into(), "b".into()],
            &["a".into(), "b".into(), "c".into()],
            &["a".into(), "b".into()],
        );
        assert_eq!(diff.local_adds, vec!["c".to_string()]);
        assert!(!has_membership_conflict(&diff));
    }
}
