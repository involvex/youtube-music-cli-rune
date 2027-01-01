use crate::StoreError;
use crate::atomic::atomic_write;
use crate::paths::player_state_file;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use ymc_core::types::{PlaybackMode, RadioStation, RepeatMode, Track};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersistedPlayerState {
    #[serde(default = "schema")]
    pub schema_version: u32,
    #[serde(default)]
    pub current_track: Option<Track>,
    #[serde(default)]
    pub queue: Vec<Track>,
    #[serde(default)]
    pub queue_position: usize,
    #[serde(default)]
    pub progress: f64,
    #[serde(default = "vol")]
    pub volume: f32,
    #[serde(default)]
    pub shuffle: bool,
    #[serde(default)]
    pub repeat: RepeatMode,
    #[serde(default)]
    pub autoplay: Option<bool>,
    #[serde(default)]
    pub playback_mode: Option<PlaybackMode>,
    #[serde(default)]
    pub current_station: Option<RadioStation>,
    #[serde(default)]
    pub ipc_path: Option<String>,
    #[serde(
        default,
        deserialize_with = "ymc_core::timestamps::deserialize_timestamp"
    )]
    pub last_updated: String,
}

fn schema() -> u32 {
    1
}
fn vol() -> f32 {
    70.0
}

impl Default for PersistedPlayerState {
    fn default() -> Self {
        Self {
            schema_version: 1,
            current_track: None,
            queue: Vec::new(),
            queue_position: 0,
            progress: 0.0,
            volume: 70.0,
            shuffle: false,
            repeat: RepeatMode::Off,
            autoplay: Some(true),
            playback_mode: Some(PlaybackMode::Youtube),
            current_station: None,
            ipc_path: None,
            last_updated: now_iso(),
        }
    }
}

pub use ymc_core::timestamps::now_iso;

pub struct PlayerStateStore {
    path: PathBuf,
}

impl PlayerStateStore {
    pub fn open() -> Self {
        Self {
            path: player_state_file(),
        }
    }

    pub fn open_at(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn load(&self) -> Result<PersistedPlayerState, StoreError> {
        if !self.path.exists() {
            return Ok(PersistedPlayerState::default());
        }
        let raw = std::fs::read_to_string(&self.path)?;
        Ok(serde_json::from_str(&raw).unwrap_or_default())
    }

    pub fn save(&self, state: &PersistedPlayerState) -> Result<(), StoreError> {
        let mut state = state.clone();
        state.last_updated = now_iso();
        atomic_write(&self.path, &serde_json::to_vec_pretty(&state)?)?;
        Ok(())
    }
}
