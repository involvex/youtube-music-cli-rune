use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, bytes)?;
    if cfg!(windows) && path.exists() {
        let _ = fs::remove_file(path);
    }
    fs::rename(&tmp, path)?;
    Ok(())
}

pub fn backup_rotate(path: &Path, keep: usize) -> io::Result<Option<PathBuf>> {
    if !path.exists() {
        return Ok(None);
    }
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let backup = path.with_file_name(format!(
        "{}.bak.{stamp}",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("config.json")
    ));
    fs::copy(path, &backup)?;
    if let Some(parent) = path.parent() {
        let prefix = format!(
            "{}.bak.",
            path.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("config.json")
        );
        let mut backups: Vec<_> = fs::read_dir(parent)?
            .filter_map(|e| e.ok())
            .filter(|e| {
                e.file_name()
                    .to_str()
                    .is_some_and(|n| n.starts_with(&prefix))
            })
            .collect();
        backups.sort_by_key(|e| e.metadata().and_then(|m| m.modified()).ok());
        while backups.len() > keep {
            if let Some(old) = backups.first() {
                let _ = fs::remove_file(old.path());
            }
            backups.remove(0);
        }
    }
    Ok(Some(backup))
}
