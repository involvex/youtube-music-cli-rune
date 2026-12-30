//! In-place repair of timestamps written as Unix epoch strings.

use crate::atomic::{atomic_write, backup_rotate};
use crate::paths::{
    config_dir, credentials_file, downloads_index_file, favorites_file, history_file,
    player_state_file, snapshots_file,
};
use crate::StoreError;
use serde_json::Value;
use std::path::{Path, PathBuf};
use ymc_core::timestamps::normalize_timestamp_value;

const TIMESTAMP_KEYS: &[&str] = &[
    "playedAt",
    "lastUpdated",
    "signedInAt",
    "savedAt",
    "downloadedAt",
    "syncedAt",
];

/// Rewrite numeric/epoch timestamps in the shared TypeScript state files to ISO-8601.
/// Originals are copied beside the file via [`backup_rotate`] before any write.
pub fn repair_shared_timestamps() -> Result<Vec<PathBuf>, StoreError> {
    let _ = std::fs::create_dir_all(config_dir());
    let files = [
        history_file(),
        favorites_file(),
        credentials_file(),
        player_state_file(),
        snapshots_file(),
        downloads_index_file(),
    ];
    let mut repaired = Vec::new();
    for path in files {
        if repair_file(&path)? {
            repaired.push(path);
        }
    }
    Ok(repaired)
}

pub fn repair_file(path: &Path) -> Result<bool, StoreError> {
    if !path.exists() {
        return Ok(false);
    }
    let raw = std::fs::read_to_string(path)?;
    let mut value: Value = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(_) => return Ok(false),
    };
    if !repair_value(&mut value) {
        return Ok(false);
    }
    let _ = backup_rotate(path, 5);
    atomic_write(path, &serde_json::to_vec_pretty(&value)?)?;
    Ok(true)
}

fn repair_value(value: &mut Value) -> bool {
    match value {
        Value::Object(map) => {
            let mut changed = false;
            for (key, child) in map.iter_mut() {
                if TIMESTAMP_KEYS.contains(&key.as_str()) {
                    if let Some(iso) = normalize_timestamp_value(child) {
                        let already = child.as_str() == Some(iso.as_str());
                        if !already {
                            *child = Value::String(iso);
                            changed = true;
                        }
                    }
                } else {
                    changed |= repair_value(child);
                }
            }
            changed
        }
        Value::Array(items) => {
            let mut changed = false;
            for item in items {
                changed |= repair_value(item);
            }
            changed
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ymc_core::timestamps::iso_from_millis;

    #[test]
    fn repair_converts_numeric_played_at() {
        let dir = std::env::temp_dir().join(format!("ymc-ts-hist-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("history.json");
        std::fs::write(
            &path,
            r#"{"schemaVersion":1,"entries":[{"track":{"videoId":"abc","title":"Song"},"playedAt":"1798654487"}],"lastUpdated":"1798654487"}"#,
        )
        .unwrap();
        assert!(repair_file(&path).unwrap());
        let raw = std::fs::read_to_string(&path).unwrap();
        let value: Value = serde_json::from_str(&raw).unwrap();
        let played = value["entries"][0]["playedAt"].as_str().unwrap();
        assert_eq!(played, iso_from_millis(1_798_654_487_000));
        assert!(played.contains('T') && played.ends_with('Z'));
        let _ = std::fs::remove_dir_all(dir);
    }
}
