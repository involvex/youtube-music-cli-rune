mod album_art;
mod atomic;
mod auth;
mod backup;
mod config;
mod downloads_index;
mod favorites;
mod history;
mod logs;
mod paths;
mod player_state;
mod playlists;
mod radio_history;
mod sleep;
mod snapshots;
mod timestamps;

pub use album_art::{
    cache_path as album_art_path, cached as cached_album_art, remove as remove_album_art,
    store_bytes as store_album_art,
};
pub use atomic::{atomic_write, backup_rotate};
pub use auth::{AuthCredentials, AuthStore};
pub use backup::{clean_backups, list_backups, restore_backup};
pub use config::{Config, ConfigStore};
pub use downloads_index::{DownloadEntry, DownloadsIndex};
pub use favorites::FavoritesStore;
pub use history::HistoryStore;
pub use logs::{append as log_append, log_path, read_tail as log_tail, set_log_path};
pub use paths::{
    config_dir, config_file, credentials_file, downloads_index_file, favorites_file, history_file,
    logs_dir, player_state_file, plugins_state_file, radio_history_file, sleep_file,
    snapshots_file,
};
pub use player_state::{PersistedPlayerState, PlayerStateStore, now_iso};
pub use playlists::PlaylistsStore;
pub use radio_history::RadioHistoryStore;
pub use sleep::{
    arm_minutes as sleep_arm_minutes, clear as sleep_clear, deadline as sleep_deadline,
    expired as sleep_expired,
};
pub use snapshots::{QueueSnapshot, SnapshotStore};
pub use timestamps::{repair_file as repair_timestamp_file, repair_shared_timestamps};

use thiserror::Error;

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
}
