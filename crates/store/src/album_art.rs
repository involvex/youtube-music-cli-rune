use crate::atomic::atomic_write;
use crate::paths::album_art_dir;
use std::path::PathBuf;

pub fn cache_path(video_id: &str) -> PathBuf {
    album_art_dir().join(format!("{video_id}.jpg"))
}

pub fn cached(video_id: &str) -> Option<Vec<u8>> {
    std::fs::read(cache_path(video_id)).ok()
}

pub fn store_bytes(video_id: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
    let path = cache_path(video_id);
    atomic_write(&path, bytes)?;
    Ok(path)
}

pub fn remove(video_id: &str) -> std::io::Result<()> {
    let path = cache_path(video_id);
    if path.exists() {
        std::fs::remove_file(path)?;
    }
    Ok(())
}
