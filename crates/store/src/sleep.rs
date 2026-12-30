use crate::atomic::atomic_write;
use crate::paths::sleep_file;
use crate::StoreError;
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct SleepFile {
    #[serde(default)]
    deadline_unix: Option<u64>,
}

pub fn arm_minutes(minutes: u64) -> Result<u64, StoreError> {
    let now = unix_now();
    let deadline = now.saturating_add(minutes.saturating_mul(60));
    atomic_write(
        &sleep_file(),
        &serde_json::to_vec_pretty(&SleepFile {
            deadline_unix: Some(deadline),
        })?,
    )?;
    Ok(deadline)
}

pub fn clear() -> Result<(), StoreError> {
    atomic_write(
        &sleep_file(),
        &serde_json::to_vec_pretty(&SleepFile {
            deadline_unix: None,
        })?,
    )?;
    Ok(())
}

pub fn expired() -> bool {
    deadline().is_some_and(|deadline| unix_now() >= deadline)
}

pub fn deadline() -> Option<u64> {
    let path = sleep_file();
    if !path.exists() {
        return None;
    }
    let raw = std::fs::read_to_string(path).ok()?;
    serde_json::from_str::<SleepFile>(&raw)
        .ok()
        .and_then(|f| f.deadline_unix)
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
