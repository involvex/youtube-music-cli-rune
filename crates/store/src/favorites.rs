use crate::StoreError;
use crate::atomic::atomic_write;
use crate::paths::favorites_file;
use crate::player_state::now_iso;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use ymc_core::types::Track;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct FavoritesFile {
    #[serde(default = "schema")]
    schema_version: u32,
    #[serde(default)]
    tracks: Vec<Track>,
    #[serde(
        default,
        deserialize_with = "ymc_core::timestamps::deserialize_timestamp"
    )]
    last_updated: String,
}

fn schema() -> u32 {
    1
}

pub struct FavoritesStore {
    path: PathBuf,
}

impl FavoritesStore {
    pub fn open() -> Self {
        Self {
            path: favorites_file(),
        }
    }

    pub fn open_at(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn load(&self) -> Result<Vec<Track>, StoreError> {
        if !self.path.exists() {
            return Ok(Vec::new());
        }
        let raw = std::fs::read_to_string(&self.path)?;
        if let Ok(file) = serde_json::from_str::<FavoritesFile>(&raw) {
            return Ok(file.tracks.into_iter().map(Track::normalize).collect());
        }
        if let Ok(ids) = serde_json::from_str::<Vec<String>>(&raw) {
            return Ok(ids
                .into_iter()
                .map(Track::from_id)
                .map(Track::normalize)
                .collect());
        }
        Ok(Vec::new())
    }

    pub fn save(&self, tracks: &[Track]) -> Result<(), StoreError> {
        let file = FavoritesFile {
            schema_version: 1,
            tracks: tracks.to_vec(),
            last_updated: now_iso(),
        };
        atomic_write(&self.path, &serde_json::to_vec_pretty(&file)?)?;
        Ok(())
    }

    pub fn toggle(&self, track: &Track) -> Result<bool, StoreError> {
        let mut tracks = self.load()?;
        if let Some(pos) = tracks.iter().position(|t| t.video_id == track.video_id) {
            tracks.remove(pos);
            self.save(&tracks)?;
            Ok(false)
        } else {
            tracks.insert(0, track.clone());
            self.save(&tracks)?;
            Ok(true)
        }
    }
}
