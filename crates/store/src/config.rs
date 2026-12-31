use crate::StoreError;
use crate::atomic::{atomic_write, backup_rotate};
use crate::paths::{config_dir, config_file};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use ymc_core::types::{Playlist, RepeatMode};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_volume")]
    pub volume: f32,
    #[serde(default)]
    pub playlists: Vec<Playlist>,
    #[serde(default)]
    pub history: Vec<String>,
    #[serde(default)]
    pub search_history: Vec<String>,
    #[serde(default)]
    pub repeat: RepeatMode,
    #[serde(default)]
    pub shuffle: bool,
    #[serde(default)]
    pub stream_quality: Option<String>,
    #[serde(default)]
    pub audio_normalization: Option<bool>,
    #[serde(default)]
    pub gapless_playback: Option<bool>,
    #[serde(default)]
    pub crossfade_duration: Option<f32>,
    #[serde(default)]
    pub volume_fade_duration: Option<f32>,
    #[serde(default)]
    pub equalizer_preset: Option<String>,
    #[serde(default)]
    pub notifications: Option<bool>,
    #[serde(default)]
    pub discord_rich_presence: Option<bool>,
    #[serde(default)]
    pub proxy: Option<String>,
    #[serde(default)]
    pub cookies_file: Option<String>,
    #[serde(default)]
    pub cookies_from_browser: Option<String>,
    #[serde(default)]
    pub downloads_enabled: Option<bool>,
    #[serde(default)]
    pub download_directory: Option<String>,
    #[serde(default)]
    pub download_format: Option<String>,
    #[serde(default)]
    pub prefer_local_playback: Option<bool>,
    #[serde(default)]
    pub mpv_extra_args: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mpv_path: Option<String>,
    #[serde(default)]
    pub subtitles_enabled: Option<bool>,
    #[serde(default)]
    pub llm_enabled: Option<bool>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, Value>,
}

fn default_theme() -> String {
    "dark".into()
}
fn default_volume() -> f32 {
    70.0
}

impl Default for Config {
    fn default() -> Self {
        Self {
            theme: default_theme(),
            volume: default_volume(),
            playlists: Vec::new(),
            history: Vec::new(),
            search_history: Vec::new(),
            repeat: RepeatMode::Off,
            shuffle: false,
            stream_quality: Some("high".into()),
            audio_normalization: Some(false),
            gapless_playback: Some(true),
            crossfade_duration: Some(0.0),
            volume_fade_duration: Some(0.0),
            equalizer_preset: Some("flat".into()),
            notifications: Some(false),
            discord_rich_presence: Some(false),
            proxy: None,
            cookies_file: None,
            cookies_from_browser: None,
            downloads_enabled: Some(false),
            download_directory: Some(config_dir().join("downloads").to_string_lossy().into()),
            download_format: Some("mp3".into()),
            prefer_local_playback: Some(true),
            mpv_extra_args: None,
            mpv_path: None,
            subtitles_enabled: Some(false),
            llm_enabled: Some(false),
            extra: serde_json::Map::new(),
        }
    }
}

pub struct ConfigStore {
    path: PathBuf,
    pub config: Config,
}

impl ConfigStore {
    pub fn open() -> Result<Self, StoreError> {
        Self::open_at(config_file())
    }

    pub fn open_at(path: impl Into<PathBuf>) -> Result<Self, StoreError> {
        let path = path.into();
        let config = if path.exists() {
            let raw = std::fs::read_to_string(&path)?;
            serde_json::from_str(&raw).unwrap_or_default()
        } else {
            Config::default()
        };
        Ok(Self { path, config })
    }

    pub fn save(&self) -> Result<(), StoreError> {
        let _ = backup_rotate(&self.path, 5);
        let json = serde_json::to_vec_pretty(&self.config)?;
        atomic_write(&self.path, &json)?;
        Ok(())
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_ts_written_config_fixture() {
        let fixture = include_str!("../tests/fixtures/ts-config.json");
        let dir = std::env::temp_dir().join(format!("ymc-ts-cfg-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("config.json");
        std::fs::write(&path, fixture).unwrap();
        let store = ConfigStore::open_at(&path).unwrap();
        assert_eq!(store.config.theme, "matrix");
        assert_eq!(store.config.volume, 35.0);
        assert_eq!(store.config.playlists.len(), 1);
        assert_eq!(
            store.config.extra.get("showAlbumArt"),
            Some(&Value::Bool(true))
        );
        store.save().unwrap();
        let again = ConfigStore::open_at(&path).unwrap();
        assert_eq!(again.config.theme, "matrix");
        assert_eq!(
            again.config.extra.get("showAlbumArt"),
            Some(&Value::Bool(true))
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn round_trip_unknown_fields() {
        let dir = std::env::temp_dir().join(format!("ymc-cfg-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("config.json");
        std::fs::write(
            &path,
            r#"{"theme":"matrix","volume":42,"playlists":[],"history":[],"searchHistory":[],"repeat":"off","shuffle":false,"futureFlag":true}"#,
        )
        .unwrap();
        let store = ConfigStore::open_at(&path).unwrap();
        assert_eq!(store.config.theme, "matrix");
        assert_eq!(store.config.volume, 42.0);
        assert_eq!(
            store.config.extra.get("futureFlag"),
            Some(&Value::Bool(true))
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
