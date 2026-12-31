//! Discord Rich Presence over the local IPC named pipe. Failures are ignored.

use std::io::{Read, Write};
use std::sync::{Mutex, OnceLock};

const CLIENT_ID: &str = "1473580336964177960";

fn cell() -> &'static Mutex<Option<std::fs::File>> {
    static CELL: OnceLock<Mutex<Option<std::fs::File>>> = OnceLock::new();
    CELL.get_or_init(|| Mutex::new(None))
}

pub fn set_activity(title: &str, artist: &str) {
    let enabled = store::ConfigStore::open()
        .map(|s| s.config.discord_rich_presence.unwrap_or(false))
        .unwrap_or(false);
    if !enabled {
        return;
    }
    if ensure_connected().is_err() {
        return;
    }
    let payload = serde_json::json!({
        "cmd": "SET_ACTIVITY",
        "args": {
            "pid": std::process::id(),
            "activity": {
                "details": title,
                "state": artist,
                "timestamps": { "start": unix_now() }
            }
        },
        "nonce": format!("{}", unix_now())
    });
    let _ = send_frame(1, &payload.to_string());
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn ensure_connected() -> Result<(), ()> {
    let mut slot = cell().lock().map_err(|_| ())?;
    if slot.is_some() {
        return Ok(());
    }
    for i in 0..10 {
        let path = if cfg!(windows) {
            format!(r"\\.\pipe\discord-ipc-{i}")
        } else {
            format!("/tmp/discord-ipc-{i}")
        };
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
        {
            let handshake = serde_json::json!({"v":1,"client_id": CLIENT_ID}).to_string();
            if write_frame(&mut file, 0, &handshake).is_ok() {
                *slot = Some(file);
                return Ok(());
            }
        }
    }
    Err(())
}

fn send_frame(opcode: u32, body: &str) -> Result<(), ()> {
    let mut slot = cell().lock().map_err(|_| ())?;
    let file = slot.as_mut().ok_or(())?;
    write_frame(file, opcode, body)
}

fn write_frame(file: &mut std::fs::File, opcode: u32, body: &str) -> Result<(), ()> {
    let bytes = body.as_bytes();
    let mut header = [0u8; 8];
    header[..4].copy_from_slice(&opcode.to_le_bytes());
    header[4..].copy_from_slice(&(bytes.len() as u32).to_le_bytes());
    file.write_all(&header).map_err(|_| ())?;
    file.write_all(bytes).map_err(|_| ())?;
    file.flush().map_err(|_| ())?;
    let mut ignore = [0u8; 8];
    let _ = file.read(&mut ignore);
    Ok(())
}
