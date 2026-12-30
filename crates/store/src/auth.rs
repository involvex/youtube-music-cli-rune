use crate::atomic::atomic_write;
use crate::paths::credentials_file;
use crate::player_state::now_iso;
use crate::StoreError;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthCredentials {
    #[serde(default = "schema")]
    pub schema_version: u32,
    #[serde(default)]
    pub method: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cookie: Option<String>,
    #[serde(default, deserialize_with = "ymc_core::timestamps::deserialize_timestamp")]
    pub signed_in_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_name: Option<String>,
}

fn schema() -> u32 {
    1
}

pub struct AuthStore {
    path: PathBuf,
}

impl AuthStore {
    pub fn open() -> Self {
        Self {
            path: credentials_file(),
        }
    }

    pub fn open_at(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn load(&self) -> Result<Option<AuthCredentials>, StoreError> {
        if !self.path.exists() {
            return Ok(None);
        }
        let raw = std::fs::read_to_string(&self.path)?;
        Ok(serde_json::from_str(&raw).ok())
    }

    pub fn cookie(&self) -> Option<String> {
        self.load().ok().flatten().and_then(|c| {
            if c.method == "cookie" {
                c.cookie
            } else {
                None
            }
        })
    }

    pub fn save_cookie(&self, cookie: &str) -> Result<(), StoreError> {
        self.save_cookie_named(cookie, None)
    }

    pub fn save_cookie_named(
        &self,
        cookie: &str,
        account_name: Option<String>,
    ) -> Result<(), StoreError> {
        let creds = AuthCredentials {
            schema_version: 1,
            method: "cookie".into(),
            cookie: Some(cookie.trim().to_string()),
            signed_in_at: now_iso(),
            account_name,
        };
        atomic_write(&self.path, &serde_json::to_vec_pretty(&creds)?)?;
        Ok(())
    }

    pub fn logout(&self) -> Result<(), StoreError> {
        if self.path.exists() {
            std::fs::remove_file(&self.path)?;
        }
        Ok(())
    }
}
