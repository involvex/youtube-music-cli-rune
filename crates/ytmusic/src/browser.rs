use crate::cookies::{parse_cookies_file, parse_netscape_cookies};
use crate::MusicError;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn extract_browser_cookies(browser: &str) -> Result<String, MusicError> {
    let browser = browser.trim().to_ascii_lowercase();
    if !matches!(
        browser.as_str(),
        "chrome" | "firefox" | "edge" | "brave" | "opera" | "vivaldi" | "chromium"
    ) {
        return Err(MusicError::Message(format!(
            "unsupported browser '{browser}'. Use chrome, firefox, edge, brave, opera, vivaldi, or chromium."
        )));
    }
    if let Some(cookie) = extract_via_ytdlp(&browser) {
        return Ok(cookie);
    }
    #[cfg(windows)]
    if let Some(cookie) = extract_via_sqlite(&browser) {
        return Ok(cookie);
    }
    Err(MusicError::Message(format!(
        "Could not read cookies from {browser}. Close the browser, or run: ymc login --cookies-file cookies.txt"
    )))
}

fn extract_via_ytdlp(browser: &str) -> Option<String> {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let tmp = std::env::temp_dir().join(format!("ymc-yt-cookies-{browser}-{stamp}.txt"));
    let args = [
        "--cookies-from-browser",
        browser,
        "--cookies",
        tmp.to_str()?,
        "--skip-download",
        "--no-warnings",
        "https://www.youtube.com",
    ];
    let _ = Command::new(if cfg!(windows) { "yt-dlp.exe" } else { "yt-dlp" })
        .args(args)
        .output()
        .or_else(|_| Command::new("yt-dlp").args(args).output());
    let cookie = parse_cookies_file(tmp.to_str()?).or_else(|| {
        std::fs::read_to_string(&tmp)
            .ok()
            .map(|raw| parse_netscape_cookies(&raw))
            .filter(|s| !s.is_empty())
    });
    let _ = std::fs::remove_file(&tmp);
    cookie.filter(|s| s.contains('='))
}

#[cfg(windows)]
fn browser_db_path(browser: &str) -> Option<PathBuf> {
    let local = std::env::var("LOCALAPPDATA").ok()?;
    let rel = match browser {
        "edge" => r"Microsoft\Edge\User Data\Default\Network\Cookies",
        "chrome" => r"Google\Chrome\User Data\Default\Network\Cookies",
        "brave" => r"BraveSoftware\Brave-Browser\User Data\Default\Network\Cookies",
        _ => return None,
    };
    Some(PathBuf::from(local).join(rel))
}

#[cfg(windows)]
fn extract_via_sqlite(browser: &str) -> Option<String> {
    let db = browser_db_path(browser)?;
    if !db.exists() {
        return None;
    }
    let copy = std::env::temp_dir().join(format!("ymc-cookies-{browser}.db"));
    std::fs::copy(&db, &copy).ok()?;
    let result = read_cookie_db(&copy, &db);
    let _ = std::fs::remove_file(&copy);
    result
}

#[cfg(windows)]
fn read_cookie_db(copy: &Path, original: &Path) -> Option<String> {
    let conn = rusqlite::Connection::open_with_flags(
        copy,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .ok()?;
    let mut stmt = conn
        .prepare(
            "SELECT name, value, encrypted_value, host_key, path, is_secure, expires_utc FROM cookies WHERE host_key LIKE '%youtube%' OR host_key LIKE '%google%'",
        )
        .ok()?;
    let key = chromium_master_key(original);
    let mut rows = stmt.query([]).ok()?;
    let mut lines = Vec::new();
    while let Ok(Some(row)) = rows.next() {
        let name: String = row.get(0).ok()?;
        let mut value: String = row.get::<_, String>(1).unwrap_or_default();
        let encrypted: Vec<u8> = row.get(2).unwrap_or_default();
        if value.is_empty() {
            if let Some(master) = key.as_ref() {
                value = decrypt_chromium_value(&encrypted, master).unwrap_or_default();
            }
        }
        if name.is_empty() || value.is_empty() {
            continue;
        }
        let host: String = row.get(3).unwrap_or_default();
        let path: String = row.get(4).unwrap_or_else(|_| "/".into());
        let secure: i64 = row.get(5).unwrap_or(0);
        let expires: i64 = row.get(6).unwrap_or(0);
        let unix = if expires > 0 {
            (expires - 11_644_473_600_000_000) / 1_000_000
        } else {
            0
        };
        lines.push(format!(
            "{host}\tTRUE\t{path}\t{}\t{unix}\t{name}\t{value}",
            if secure != 0 { "TRUE" } else { "FALSE" }
        ));
    }
    let parsed = parse_netscape_cookies(&lines.join("\n"));
    if parsed.is_empty() {
        None
    } else {
        Some(parsed)
    }
}

#[cfg(windows)]
fn chromium_master_key(cookie_db: &Path) -> Option<Vec<u8>> {
    let local_state = cookie_db
        .parent()?
        .parent()?
        .parent()?
        .join("Local State");
    let raw = std::fs::read_to_string(local_state).ok()?;
    let json: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let b64 = json
        .pointer("/os_crypt/encrypted_key")
        .and_then(|v| v.as_str())?;
    let mut decoded = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, b64).ok()?;
    if decoded.starts_with(b"DPAPI") {
        decoded.drain(..5);
    }
    dpapi_unprotect(&decoded)
}

#[cfg(windows)]
fn decrypt_chromium_value(encrypted: &[u8], master: &[u8]) -> Option<String> {
    if encrypted.starts_with(b"v10") || encrypted.starts_with(b"v11") {
        if encrypted.len() < 3 + 12 + 16 {
            return None;
        }
        use aes_gcm::aead::{Aead, KeyInit};
        let cipher = aes_gcm::Aes256Gcm::new_from_slice(master).ok()?;
        let nonce = aes_gcm::Nonce::try_from(&encrypted[3..15]).ok()?;
        let plain = cipher.decrypt(&nonce, encrypted[15..].as_ref()).ok()?;
        return String::from_utf8(plain).ok();
    }
    dpapi_unprotect(encrypted).and_then(|b| String::from_utf8(b).ok())
}

#[cfg(windows)]
fn dpapi_unprotect(data: &[u8]) -> Option<Vec<u8>> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{CryptUnprotectData, CRYPT_INTEGER_BLOB};
    unsafe {
        let mut input = CRYPT_INTEGER_BLOB {
            cbData: data.len() as u32,
            pbData: data.as_ptr() as *mut u8,
        };
        let mut output = CRYPT_INTEGER_BLOB::default();
        CryptUnprotectData(&mut input, None, None, None, None, 0, &mut output).ok()?;
        if output.pbData.is_null() {
            return None;
        }
        let slice = std::slice::from_raw_parts(output.pbData, output.cbData as usize);
        let out = slice.to_vec();
        let _ = LocalFree(Some(HLOCAL(output.pbData as *mut _)));
        Some(out)
    }
}
