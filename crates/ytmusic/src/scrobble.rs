use crate::MusicError;
use serde_json::Value;
use sha2::{Digest, Sha256};
use ymc_core::types::Track;

pub fn scrobble_track(track: &Track, config_extra: &serde_json::Map<String, Value>) {
    let title = track.title.clone();
    let artist = track.artist_names();
    if title.is_empty() || artist.is_empty() {
        return;
    }
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Some(lastfm) = config_extra.get("lastfm") {
        let api_key = lastfm.get("apiKey").and_then(|v| v.as_str()).unwrap_or("");
        let session = lastfm
            .get("sessionKey")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let secret = lastfm.get("secret").and_then(|v| v.as_str()).unwrap_or("");
        if !api_key.is_empty() && !session.is_empty() {
            let _ = lastfm_scrobble(&title, &artist, ts, api_key, session, secret);
        }
    }
    if let Some(lb) = config_extra.get("listenbrainz") {
        if let Some(token) = lb.get("token").and_then(|v| v.as_str()) {
            if !token.is_empty() {
                let _ = listenbrainz_scrobble(&title, &artist, ts, token);
            }
        }
    }
}

fn lastfm_scrobble(
    title: &str,
    artist: &str,
    timestamp: u64,
    api_key: &str,
    session_key: &str,
    secret: &str,
) -> Result<(), MusicError> {
    let mut params = vec![
        ("method", "track.scrobble".to_string()),
        ("artist", artist.to_string()),
        ("track", title.to_string()),
        ("timestamp", timestamp.to_string()),
        ("api_key", api_key.to_string()),
        ("sk", session_key.to_string()),
    ];
    params.sort_by(|a, b| a.0.cmp(b.0));
    let joined: String = params.iter().map(|(k, v)| format!("{k}{v}")).collect();
    let sig = hex_sha256(&format!("{joined}{secret}"));
    let client = reqwest::blocking::Client::new();
    let mut form = params
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect::<Vec<_>>();
    form.push(("api_sig".into(), sig));
    form.push(("format".into(), "json".into()));
    let resp = client
        .post("https://ws.audioscrobbler.com/2.0/")
        .form(&form)
        .send()?;
    if !resp.status().is_success() {
        return Err(MusicError::Message(format!(
            "Last.fm scrobble HTTP {}",
            resp.status()
        )));
    }
    Ok(())
}

fn listenbrainz_scrobble(
    title: &str,
    artist: &str,
    listened_at: u64,
    token: &str,
) -> Result<(), MusicError> {
    let payload = serde_json::json!({
        "listen_type": "single",
        "payload": [{
            "listened_at": listened_at,
            "track_metadata": {
                "artist_name": artist,
                "track_name": title
            }
        }]
    });
    let client = reqwest::blocking::Client::new();
    let resp = client
        .post("https://api.listenbrainz.org/1/submit-listens")
        .header("Authorization", format!("Token {token}"))
        .json(&payload)
        .send()?;
    if !resp.status().is_success() {
        return Err(MusicError::Message(format!(
            "ListenBrainz HTTP {}",
            resp.status()
        )));
    }
    Ok(())
}

fn hex_sha256(input: &str) -> String {
    let digest = Sha256::digest(input.as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}
