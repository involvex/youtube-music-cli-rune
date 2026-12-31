use crate::{InnertubeApi, MusicError, default_api};
use store::{AuthStore, ConfigStore};
use ymc_core::parse::parse_playlist_id;
use ymc_core::sync::{
    diff_playlist_membership, diff_playlist_tracks, has_local_membership_changes,
    has_membership_conflict, track_video_ids,
};
use ymc_core::types::Playlist;

pub fn pull_playlist(id_or_url: &str, name: Option<&str>) -> Result<Playlist, MusicError> {
    let id = parse_playlist_id(id_or_url).unwrap_or_else(|| id_or_url.to_string());
    let mut remote = default_api().playlist(&id)?;
    if let Some(name) = name {
        remote.name = name.to_string();
    }
    remote.sync_baseline = Some(track_video_ids(&remote.tracks));
    remote.synced_at = Some(store::now_iso());
    let mut store = ConfigStore::open().map_err(|e| MusicError::Message(e.to_string()))?;
    if let Some(existing) = store
        .config
        .playlists
        .iter_mut()
        .find(|p| p.playlist_id == remote.playlist_id)
    {
        let _ = diff_playlist_tracks(&existing.tracks, &remote.tracks);
        *existing = remote.clone();
    } else {
        store.config.playlists.push(remote.clone());
    }
    store
        .save()
        .map_err(|e| MusicError::Message(e.to_string()))?;
    Ok(remote)
}

pub fn push_playlist(id_or_url: &str, on_conflict: &str) -> Result<String, MusicError> {
    if AuthStore::open().cookie().is_none() {
        return Err(MusicError::Message(
            "You must be signed in to sync playlists.".into(),
        ));
    }
    let id = parse_playlist_id(id_or_url).unwrap_or_else(|| id_or_url.to_string());
    let store = ConfigStore::open().map_err(|e| MusicError::Message(e.to_string()))?;
    let local = store
        .config
        .playlists
        .iter()
        .find(|p| p.playlist_id == id)
        .cloned()
        .ok_or_else(|| MusicError::Message(format!("No local playlist {id}. Pull first.")))?;
    let baseline = local
        .sync_baseline
        .clone()
        .ok_or_else(|| MusicError::Message("Playlist has no sync baseline. Pull first.".into()))?;
    let remote = default_api().playlist(&id)?;
    let diff = diff_playlist_membership(
        &baseline,
        &track_video_ids(&local.tracks),
        &track_video_ids(&remote.tracks),
    );
    if !has_local_membership_changes(&diff) {
        if !diff.remote_adds.is_empty() || !diff.remote_removes.is_empty() {
            pull_playlist(&id, Some(&local.name))?;
            return Ok("pulled".into());
        }
        return Ok("noop".into());
    }
    if has_membership_conflict(&diff) {
        match on_conflict {
            "abort" => return Ok("conflict".into()),
            "remote" => {
                pull_playlist(&id, Some(&local.name))?;
                return Ok("pulled".into());
            }
            "local" => {}
            other => {
                return Err(MusicError::Message(format!(
                    "unknown --on-conflict {other}; use abort, remote, or local"
                )));
            }
        }
    }
    let api = InnertubeApi::new(AuthStore::open().cookie())?;
    api.edit_playlist_membership(&id, &diff.local_adds, &diff.local_removes)?;
    pull_playlist(&id, Some(&local.name))?;
    Ok("pushed".into())
}
