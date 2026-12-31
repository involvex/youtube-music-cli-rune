use crate::StoreError;
use crate::atomic::atomic_write;
use crate::paths::downloads_index_file;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use ymc_core::types::Track;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadEntry {
    pub track: Track,
    pub path: String,
    #[serde(
        default,
        deserialize_with = "ymc_core::timestamps::deserialize_timestamp"
    )]
    pub downloaded_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct IndexFile {
    #[serde(default)]
    entries: Vec<DownloadEntry>,
}

pub struct DownloadsIndex {
    path: PathBuf,
}

impl DownloadsIndex {
    pub fn open() -> Self {
        Self {
            path: downloads_index_file(),
        }
    }

    pub fn load(&self) -> Result<Vec<DownloadEntry>, StoreError> {
        if !self.path.exists() {
            return Ok(Vec::new());
        }
        let raw = std::fs::read_to_string(&self.path)?;
        Ok(serde_json::from_str::<IndexFile>(&raw)
            .map(|f| f.entries)
            .unwrap_or_default())
    }

    pub fn upsert(&self, track: Track, path: String) -> Result<(), StoreError> {
        let mut entries = self.load()?;
        entries.retain(|e| e.track.video_id != track.video_id);
        entries.insert(
            0,
            DownloadEntry {
                track,
                path,
                downloaded_at: crate::player_state::now_iso(),
            },
        );
        let file = IndexFile { entries };
        atomic_write(&self.path, &serde_json::to_vec_pretty(&file)?)?;
        Ok(())
    }
}
