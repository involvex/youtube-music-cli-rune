use std::path::PathBuf;

pub fn config_dir() -> PathBuf {
    if cfg!(windows) {
        let home = std::env::var("USERPROFILE").unwrap_or_else(|_| ".".into());
        PathBuf::from(home).join(".youtube-music-cli")
    } else {
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
        PathBuf::from(home).join(".youtube-music-cli")
    }
}

pub fn config_file() -> PathBuf {
    config_dir().join("config.json")
}

pub fn player_state_file() -> PathBuf {
    config_dir().join("player-state.json")
}

pub fn favorites_file() -> PathBuf {
    config_dir().join("favorites.json")
}

pub fn history_file() -> PathBuf {
    config_dir().join("history.json")
}

pub fn credentials_file() -> PathBuf {
    config_dir().join("credentials.json")
}

pub fn snapshots_file() -> PathBuf {
    config_dir().join("queue-snapshots.json")
}

pub fn downloads_index_file() -> PathBuf {
    config_dir().join("downloads-index.json")
}

pub fn album_art_dir() -> PathBuf {
    config_dir().join("album-art")
}

pub fn logs_dir() -> PathBuf {
    config_dir().join("logs")
}

pub fn radio_history_file() -> PathBuf {
    config_dir().join("radio-history.json")
}

pub fn sleep_file() -> PathBuf {
    config_dir().join("sleep.json")
}

pub fn log_path_override_file() -> PathBuf {
    config_dir().join("log-path.json")
}

pub fn plugins_state_file() -> PathBuf {
    config_dir().join("plugins-state.json")
}
