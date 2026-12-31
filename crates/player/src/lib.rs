mod desktop;
pub mod discord;
mod ipc;
mod mpv_path;
mod session;
mod sleep;

#[cfg(windows)]
mod smtc;

pub use desktop::{media_keys_supported, notify, set_now_playing, start_desktop_integration};

pub use sleep::SleepTimer;

pub use mpv_path::{MpvResolveError, ResolvedMpv, resolve_mpv};
pub use session::{PlayerEvent, PlayerSession, SessionSnapshot, set_url_transform};

use thiserror::Error;

#[derive(Debug, Error)]
pub enum PlayerError {
    #[error("{0}")]
    Message(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Store(#[from] store::StoreError),
}
