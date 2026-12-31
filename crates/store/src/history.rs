use crate::StoreError;
use crate::atomic::atomic_write;
use crate::paths::history_file;
use crate::player_state::now_iso;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use ymc_core::smart::HistoryEntry;
use ymc_core::types::Track;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct HistoryFile {
    #[serde(default = "schema")]
    schema_version: u32,
    #[serde(default)]
    entries: Vec<HistoryEntry>,
    #[serde(
        default,
        deserialize_with = "ymc_core::timestamps::deserialize_timestamp"
    )]
    last_updated: String,
}

fn schema() -> u32 {
    1
}

pub struct HistoryStore {
    path: PathBuf,
}

impl HistoryStore {
    pub fn open() -> Self {
        Self {
            path: history_file(),
        }
    }

    pub fn open_at(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn load(&self) -> Result<Vec<HistoryEntry>, StoreError> {
        if !self.path.exists() {
            return Ok(Vec::new());
        }
        let raw = std::fs::read_to_string(&self.path)?;
        Ok(serde_json::from_str::<HistoryFile>(&raw)
            .map(|f| {
                f.entries
                    .into_iter()
                    .map(|mut entry| {
                        entry.track = entry.track.normalize();
                        entry
                    })
                    .collect()
            })
            .unwrap_or_default())
    }

    pub fn push(&self, track: Track, max_entries: usize) -> Result<(), StoreError> {
        let mut entries = self.load()?;
        entries.insert(
            0,
            HistoryEntry {
                track,
                played_at: now_iso(),
            },
        );
        if max_entries > 0 && entries.len() > max_entries {
            entries.truncate(max_entries);
        }
        let file = HistoryFile {
            schema_version: 1,
            entries,
            last_updated: now_iso(),
        };
        atomic_write(&self.path, &serde_json::to_vec_pretty(&file)?)?;
        Ok(())
    }
}
