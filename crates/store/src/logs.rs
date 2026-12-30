use crate::atomic::atomic_write;
use crate::paths::{log_path_override_file, logs_dir};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_BYTES: u64 = 1_000_000;
const KEEP: usize = 5;

pub fn log_path() -> PathBuf {
    if let Ok(raw) = fs::read_to_string(log_path_override_file()) {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) {
            if let Some(path) = value.get("path").and_then(|v| v.as_str()) {
                if !path.is_empty() {
                    return PathBuf::from(path);
                }
            }
        }
    }
    logs_dir().join("ymc.log")
}

pub fn set_log_path(path: &str) -> std::io::Result<()> {
    atomic_write(
        &log_path_override_file(),
        serde_json::json!({ "path": path }).to_string().as_bytes(),
    )
}

pub fn append(line: &str) -> std::io::Result<()> {
    let path = log_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    rotate_if_needed()?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(file, "{stamp} {line}")
}

pub fn read_tail(max_lines: usize) -> std::io::Result<String> {
    let path = log_path();
    if !path.exists() {
        return Ok(String::new());
    }
    let raw = fs::read_to_string(path)?;
    let lines: Vec<_> = raw.lines().collect();
    let start = lines.len().saturating_sub(max_lines);
    Ok(lines[start..].join("\n"))
}

fn rotate_if_needed() -> std::io::Result<()> {
    let path = log_path();
    if !path.exists() {
        return Ok(());
    }
    if fs::metadata(&path)?.len() < MAX_BYTES {
        return Ok(());
    }
    let dir = path.parent().unwrap_or(path.as_path());
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("ymc.log");
    for i in (1..KEEP).rev() {
        let from = dir.join(format!("{name}.{i}"));
        let to = dir.join(format!("{name}.{}", i + 1));
        if from.exists() {
            let _ = fs::rename(&from, &to);
        }
    }
    let _ = fs::rename(&path, dir.join(format!("{name}.1")));
    Ok(())
}
