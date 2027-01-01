use crate::StoreError;
use crate::atomic::atomic_write;
use crate::paths::radio_history_file;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use ymc_core::types::RadioStation;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RadioHistoryFile {
    #[serde(default)]
    stations: Vec<RadioStation>,
}

pub struct RadioHistoryStore {
    path: PathBuf,
}

impl RadioHistoryStore {
    pub fn open() -> Self {
        Self {
            path: radio_history_file(),
        }
    }

    pub fn load(&self) -> Result<Vec<RadioStation>, StoreError> {
        if !self.path.exists() {
            return Ok(Vec::new());
        }
        let raw = std::fs::read_to_string(&self.path)?;
        Ok(serde_json::from_str::<RadioHistoryFile>(&raw)
            .unwrap_or_default()
            .stations)
    }

    pub fn push(&self, station: RadioStation) -> Result<(), StoreError> {
        let mut stations = self.load().unwrap_or_default();
        stations.retain(|s| s.id != station.id);
        stations.insert(0, station);
        stations.truncate(40);
        atomic_write(
            &self.path,
            &serde_json::to_vec_pretty(&RadioHistoryFile { stations })?,
        )?;
        Ok(())
    }
}
