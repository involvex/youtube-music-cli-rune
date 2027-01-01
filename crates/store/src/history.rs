use crate::atomic::atomic_write;
use crate::paths::history_file;
use crate::player_state::now_iso;
use crate::StoreError;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::UNIX_EPOCH;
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

    pub fn signature(&self) -> Option<(u64, u64)> {
        let meta = std::fs::metadata(&self.path).ok()?;
        let mtime = meta
            .modified()
            .ok()?
            .duration_since(UNIX_EPOCH)
            .ok()?
            .as_nanos();
        Some((mtime.min(u128::from(u64::MAX)) as u64, meta.len()))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signature_missing_then_changes_on_rewrite() {
        let dir = std::env::temp_dir().join(format!("ymc-hist-sig-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("history.json");
        let _ = std::fs::remove_file(&path);
        let store = HistoryStore::open_at(&path);
        assert_eq!(store.signature(), None);

        std::fs::write(&path, b"{}").unwrap();
        let first = store.signature().expect("signature after write");
        assert_eq!(first.1, 2);

        std::fs::write(&path, b"{\"entries\":[]}").unwrap();
        let second = store.signature().expect("signature after rewrite");
        assert_ne!(first, second);
        assert_eq!(second.1, 14);

        let _ = std::fs::remove_dir_all(dir);
    }
}
