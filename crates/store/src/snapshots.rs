use crate::StoreError;
use crate::atomic::atomic_write;
use crate::paths::snapshots_file;
use crate::player_state::now_iso;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use ymc_core::types::Track;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueSnapshot {
    pub name: String,
    pub tracks: Vec<Track>,
    #[serde(
        default,
        deserialize_with = "ymc_core::timestamps::deserialize_timestamp"
    )]
    pub saved_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct SnapshotFile {
    #[serde(default = "schema")]
    schema_version: u32,
    #[serde(default)]
    snapshots: Vec<QueueSnapshot>,
}

fn schema() -> u32 {
    1
}

pub struct SnapshotStore {
    path: PathBuf,
}

impl SnapshotStore {
    pub fn open() -> Self {
        Self {
            path: snapshots_file(),
        }
    }

    pub fn open_at(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    fn load_file(&self) -> Result<SnapshotFile, StoreError> {
        if !self.path.exists() {
            return Ok(SnapshotFile {
                schema_version: 1,
                snapshots: Vec::new(),
            });
        }
        let raw = std::fs::read_to_string(&self.path)?;
        Ok(serde_json::from_str(&raw).unwrap_or_default())
    }

    pub fn list(&self) -> Result<Vec<QueueSnapshot>, StoreError> {
        Ok(self.load_file()?.snapshots)
    }

    pub fn save(&self, name: &str, tracks: Vec<Track>) -> Result<QueueSnapshot, StoreError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(StoreError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "snapshot name is required",
            )));
        }
        let mut file = self.load_file()?;
        let snapshot = QueueSnapshot {
            name: name.to_string(),
            tracks,
            saved_at: now_iso(),
        };
        if let Some(existing) = file
            .snapshots
            .iter_mut()
            .find(|s| s.name.eq_ignore_ascii_case(name))
        {
            *existing = snapshot.clone();
        } else {
            file.snapshots.push(snapshot.clone());
        }
        atomic_write(&self.path, &serde_json::to_vec_pretty(&file)?)?;
        Ok(snapshot)
    }

    pub fn load_named(&self, name: &str) -> Result<Option<QueueSnapshot>, StoreError> {
        Ok(self
            .load_file()?
            .snapshots
            .into_iter()
            .find(|s| s.name.eq_ignore_ascii_case(name)))
    }
}
