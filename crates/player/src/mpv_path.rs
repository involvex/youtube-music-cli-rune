//! Locate the mpv binary: config override, PATH, Scoop, `where.exe`, WinGet Links.

use std::path::{Path, PathBuf};
use store::Config;

#[derive(Debug, Clone)]
pub struct ResolvedMpv {
    pub path: PathBuf,
    /// True when the only hit is a `.cmd` shim that must be launched through `cmd /C`.
    pub via_cmd: bool,
}

#[derive(Debug, Clone)]
pub struct MpvResolveError {
    pub searched: Vec<String>,
}

impl std::fmt::Display for MpvResolveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "failed to find mpv (is mpv installed?). Set mpvPath in config.json. Searched {} locations (config, PATH, Scoop apps/shims including mpv-git, where.exe, WinGet Links)",
            self.searched.len()
        )
    }
}

#[derive(Debug, Clone)]
pub struct MpvSearchEnv {
    pub config_path: Option<PathBuf>,
    pub path_var: Option<String>,
    pub scoop_root: Option<PathBuf>,
    pub local_app_data: Option<PathBuf>,
    pub use_where: bool,
}

impl MpvSearchEnv {
    pub fn from_process(config: &Config) -> Self {
        Self {
            config_path: config
                .mpv_path
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(PathBuf::from),
            path_var: std::env::var_os("PATH").map(|v| v.to_string_lossy().into_owned()),
            scoop_root: scoop_root(),
            local_app_data: std::env::var_os("LOCALAPPDATA").map(PathBuf::from),
            use_where: cfg!(windows),
        }
    }
}

pub fn resolve_mpv(config: &Config) -> Result<ResolvedMpv, MpvResolveError> {
    resolve_mpv_with(&MpvSearchEnv::from_process(config))
}

pub fn resolve_mpv_with(env: &MpvSearchEnv) -> Result<ResolvedMpv, MpvResolveError> {
    let mut searched = Vec::new();

    if let Some(path) = &env.config_path {
        searched.push(format!("config mpvPath {}", path.display()));
        if let Some(found) = existing_file(path) {
            return Ok(found);
        }
    }

    if let Some(path_var) = &env.path_var {
        for dir in split_path(path_var) {
            for name in binary_names() {
                let candidate = dir.join(name);
                searched.push(candidate.display().to_string());
                if let Some(found) = existing_file(&candidate) {
                    return Ok(found);
                }
            }
        }
    }

    if let Some(scoop) = &env.scoop_root {
        for candidate in scoop_candidates(scoop) {
            searched.push(candidate.display().to_string());
            if let Some(found) = existing_file(&candidate) {
                return Ok(found);
            }
        }
    }

    if env.use_where {
        searched.push("where.exe mpv".into());
        if let Some(found) = where_mpv() {
            return Ok(found);
        }
    }

    if let Some(local) = &env.local_app_data {
        let candidate = local
            .join("Microsoft")
            .join("WinGet")
            .join("Links")
            .join("mpv.exe");
        searched.push(candidate.display().to_string());
        if let Some(found) = existing_file(&candidate) {
            return Ok(found);
        }
    }

    Err(MpvResolveError { searched })
}

fn scoop_root() -> Option<PathBuf> {
    if let Ok(scoop) = std::env::var("SCOOP") {
        let path = PathBuf::from(scoop);
        if !path.as_os_str().is_empty() {
            return Some(path);
        }
    }
    let home = if cfg!(windows) {
        std::env::var_os("USERPROFILE")
    } else {
        std::env::var_os("HOME")
    }?;
    Some(PathBuf::from(home).join("scoop"))
}

fn binary_names() -> &'static [&'static str] {
    if cfg!(windows) {
        &["mpv.exe", "mpv.com", "mpv", "mpv.cmd"]
    } else {
        &["mpv"]
    }
}

fn scoop_candidates(scoop: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let names = binary_names();
    let apps = scoop.join("apps");
    if let Ok(entries) = std::fs::read_dir(&apps) {
        let mut pkgs: Vec<_> = entries
            .flatten()
            .filter(|e| {
                e.file_name()
                    .to_str()
                    .is_some_and(|n| n.to_ascii_lowercase().starts_with("mpv"))
            })
            .map(|e| e.path())
            .collect();
        pkgs.sort();
        for pkg in pkgs {
            for name in names {
                out.push(pkg.join("current").join(name));
            }
        }
    } else {
        for pkg in ["mpv", "mpv-git"] {
            for name in names {
                out.push(apps.join(pkg).join("current").join(name));
            }
        }
    }
    let shims = scoop.join("shims");
    for name in names {
        out.push(shims.join(name));
    }
    out
}

fn split_path(path_var: &str) -> Vec<PathBuf> {
    std::env::split_paths(path_var)
        .filter(|p| !p.as_os_str().is_empty())
        .collect()
}

fn existing_file(path: &Path) -> Option<ResolvedMpv> {
    if path.is_file() {
        let via_cmd = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("cmd"));
        Some(ResolvedMpv {
            path: path.to_path_buf(),
            via_cmd,
        })
    } else {
        None
    }
}

fn where_mpv() -> Option<ResolvedMpv> {
    let output = std::process::Command::new("where.exe")
        .arg("mpv")
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    for line in text.lines() {
        let path = PathBuf::from(line.trim());
        if let Some(found) = existing_file(&path) {
            return Some(found);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn touch(path: &Path) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, b"").unwrap();
    }

    #[test]
    fn config_path_wins_over_path_and_scoop() {
        let root = std::env::temp_dir().join(format!("ymc-mpv-cfg-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let config_bin = root.join("custom").join("mpv.exe");
        let path_bin = root.join("path").join("mpv.exe");
        let scoop_bin = root
            .join("scoop")
            .join("apps")
            .join("mpv")
            .join("current")
            .join("mpv.exe");
        touch(&config_bin);
        touch(&path_bin);
        touch(&scoop_bin);
        let env = MpvSearchEnv {
            config_path: Some(config_bin.clone()),
            path_var: Some(root.join("path").to_string_lossy().into_owned()),
            scoop_root: Some(root.join("scoop")),
            local_app_data: None,
            use_where: false,
        };
        let found = resolve_mpv_with(&env).unwrap();
        assert_eq!(found.path, config_bin);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn path_wins_over_scoop_layout() {
        let root = std::env::temp_dir().join(format!("ymc-mpv-path-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let path_bin = root
            .join("path")
            .join(if cfg!(windows) { "mpv.exe" } else { "mpv" });
        let scoop_bin = root
            .join("scoop")
            .join("apps")
            .join("mpv")
            .join("current")
            .join(if cfg!(windows) { "mpv.exe" } else { "mpv" });
        touch(&path_bin);
        touch(&scoop_bin);
        let env = MpvSearchEnv {
            config_path: None,
            path_var: Some(root.join("path").to_string_lossy().into_owned()),
            scoop_root: Some(root.join("scoop")),
            local_app_data: None,
            use_where: false,
        };
        let found = resolve_mpv_with(&env).unwrap();
        assert_eq!(found.path, path_bin);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn scoop_layout_is_used_when_path_misses() {
        let root = std::env::temp_dir().join(format!("ymc-mpv-scoop-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("empty-path")).unwrap();
        let scoop_bin = root
            .join("scoop")
            .join("apps")
            .join("mpv")
            .join("current")
            .join(if cfg!(windows) { "mpv.exe" } else { "mpv" });
        touch(&scoop_bin);
        let env = MpvSearchEnv {
            config_path: None,
            path_var: Some(root.join("empty-path").to_string_lossy().into_owned()),
            scoop_root: Some(root.join("scoop")),
            local_app_data: None,
            use_where: false,
        };
        let found = resolve_mpv_with(&env).unwrap();
        assert_eq!(found.path, scoop_bin);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn scoop_mpv_git_package_is_found() {
        let root = std::env::temp_dir().join(format!("ymc-mpv-git-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("empty-path")).unwrap();
        let scoop_bin = root
            .join("scoop")
            .join("apps")
            .join("mpv-git")
            .join("current")
            .join(if cfg!(windows) { "mpv.exe" } else { "mpv" });
        touch(&scoop_bin);
        let env = MpvSearchEnv {
            config_path: None,
            path_var: Some(root.join("empty-path").to_string_lossy().into_owned()),
            scoop_root: Some(root.join("scoop")),
            local_app_data: None,
            use_where: false,
        };
        let found = resolve_mpv_with(&env).unwrap();
        assert_eq!(found.path, scoop_bin);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn missing_binary_lists_searched_locations() {
        let env = MpvSearchEnv {
            config_path: Some(PathBuf::from("Z:/definitely-missing/mpv.exe")),
            path_var: Some(String::new()),
            scoop_root: Some(PathBuf::from("Z:/definitely-missing-scoop")),
            local_app_data: Some(PathBuf::from("Z:/definitely-missing-local")),
            use_where: false,
        };
        let err = resolve_mpv_with(&env).unwrap_err();
        assert!(err.searched.iter().any(|s| s.contains("mpvPath")));
        assert!(err.to_string().contains("mpvPath"));
    }
}
