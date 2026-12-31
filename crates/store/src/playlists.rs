use crate::StoreError;
use crate::config::ConfigStore;
use crate::paths::config_file;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use ymc_core::types::{Playlist, Track};

pub struct PlaylistsStore {
    path: PathBuf,
}

impl PlaylistsStore {
    pub fn open() -> Self {
        Self {
            path: config_file(),
        }
    }

    pub fn open_at(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    fn config(&self) -> Result<ConfigStore, StoreError> {
        ConfigStore::open_at(&self.path)
    }

    pub fn load(&self) -> Result<Vec<Playlist>, StoreError> {
        let store = self.config()?;
        Ok(store
            .config
            .playlists
            .into_iter()
            .map(|mut playlist| {
                playlist.tracks = playlist.tracks.into_iter().map(Track::normalize).collect();
                playlist
            })
            .collect())
    }

    pub fn save_all(&self, playlists: &[Playlist]) -> Result<(), StoreError> {
        let mut store = self.config()?;
        store.config.playlists = playlists.to_vec();
        store.save()
    }

    pub fn upsert(&self, playlist: &Playlist) -> Result<(), StoreError> {
        let mut playlists = self.load()?;
        if let Some(existing) = playlists
            .iter_mut()
            .find(|item| item.playlist_id == playlist.playlist_id)
        {
            *existing = playlist.clone();
        } else {
            playlists.push(playlist.clone());
        }
        self.save_all(&playlists)
    }

    pub fn create(&self, name: &str) -> Result<Playlist, StoreError> {
        let playlist = Playlist {
            playlist_id: format!("local-{}", now_ms()),
            name: name.trim().to_string(),
            tracks: Vec::new(),
            ..Playlist::default()
        };
        let mut playlists = self.load()?;
        playlists.push(playlist.clone());
        self.save_all(&playlists)?;
        Ok(playlist)
    }

    pub fn rename(&self, id: &str, name: &str) -> Result<bool, StoreError> {
        let mut playlists = self.load()?;
        let Some(playlist) = playlists.iter_mut().find(|item| item.playlist_id == id) else {
            return Ok(false);
        };
        playlist.name = name.trim().to_string();
        self.save_all(&playlists)?;
        Ok(true)
    }

    pub fn delete(&self, id: &str) -> Result<bool, StoreError> {
        let mut playlists = self.load()?;
        let before = playlists.len();
        playlists.retain(|item| item.playlist_id != id);
        if playlists.len() == before {
            return Ok(false);
        }
        self.save_all(&playlists)?;
        Ok(true)
    }

    pub fn add_track(&self, id: &str, track: &Track) -> Result<bool, StoreError> {
        let mut playlists = self.load()?;
        let Some(playlist) = playlists.iter_mut().find(|item| item.playlist_id == id) else {
            return Ok(false);
        };
        if playlist
            .tracks
            .iter()
            .any(|existing| existing.video_id == track.video_id)
        {
            return Ok(false);
        }
        playlist.tracks.push(track.clone().normalize());
        self.save_all(&playlists)?;
        Ok(true)
    }

    pub fn remove_track(&self, id: &str, video_id: &str) -> Result<bool, StoreError> {
        let mut playlists = self.load()?;
        let Some(playlist) = playlists.iter_mut().find(|item| item.playlist_id == id) else {
            return Ok(false);
        };
        let before = playlist.tracks.len();
        playlist.tracks.retain(|track| track.video_id != video_id);
        if playlist.tracks.len() == before {
            return Ok(false);
        }
        self.save_all(&playlists)?;
        Ok(true)
    }
}

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_store() -> (PathBuf, PlaylistsStore) {
        let dir =
            std::env::temp_dir().join(format!("ymc-playlists-{}-{}", std::process::id(), now_ms()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("config.json");
        (dir, PlaylistsStore::open_at(path))
    }

    #[test]
    fn create_rename_add_remove_delete_upsert() {
        let (dir, store) = temp_store();
        let created = store.create("Road trip").unwrap();
        assert!(created.playlist_id.starts_with("local-"));
        assert_eq!(store.load().unwrap().len(), 1);
        assert!(store.rename(&created.playlist_id, "Night drive").unwrap());
        let track = Track::from_id("dQw4w9wgGcQ");
        assert!(store.add_track(&created.playlist_id, &track).unwrap());
        assert!(!store.add_track(&created.playlist_id, &track).unwrap());
        let loaded = store.load().unwrap();
        assert_eq!(loaded[0].name, "Night drive");
        assert_eq!(loaded[0].tracks.len(), 1);
        assert_eq!(
            loaded[0].tracks[0].thumbnail.as_deref(),
            Some("https://i.ytimg.com/vi/dQw4w9wgGcQ/hqdefault.jpg")
        );
        assert!(
            store
                .remove_track(&created.playlist_id, "dQw4w9wgGcQ")
                .unwrap()
        );
        assert!(store.load().unwrap()[0].tracks.is_empty());

        let imported = Playlist {
            playlist_id: "PLabc".into(),
            name: "Imported".into(),
            tracks: vec![Track::from_id("oHg5SJYRHA0")],
            ..Playlist::default()
        };
        store.upsert(&imported).unwrap();
        store
            .upsert(&Playlist {
                name: "Imported again".into(),
                ..imported.clone()
            })
            .unwrap();
        let loaded = store.load().unwrap();
        assert_eq!(loaded.len(), 2);
        assert_eq!(
            loaded
                .iter()
                .find(|p| p.playlist_id == "PLabc")
                .map(|p| p.name.as_str()),
            Some("Imported again")
        );
        assert!(store.delete(&created.playlist_id).unwrap());
        assert_eq!(store.load().unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }
}
