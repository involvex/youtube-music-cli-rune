use crate::paths::{config_dir, config_file};
use std::path::PathBuf;

pub fn list_backups() -> Vec<PathBuf> {
    let dir = config_dir();
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut backups: Vec<_> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("config.json.bak."))
        })
        .collect();
    backups.sort();
    backups
}

pub fn restore_backup(name: &str) -> std::io::Result<PathBuf> {
    let path = if name.contains(['/', '\\']) {
        PathBuf::from(name)
    } else {
        config_dir().join(name)
    };
    if !path.exists() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("backup {name} not found"),
        ));
    }
    std::fs::copy(&path, config_file())?;
    Ok(path)
}

pub fn clean_backups(keep: usize) -> std::io::Result<usize> {
    let mut backups = list_backups();
    backups.sort_by_key(|p| p.metadata().and_then(|m| m.modified()).ok());
    let mut removed = 0;
    while backups.len() > keep {
        if let Some(old) = backups.first() {
            std::fs::remove_file(old)?;
            removed += 1;
        }
        backups.remove(0);
    }
    Ok(removed)
}
