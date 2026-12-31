use crate::MusicError;

pub fn fetch_album_art(video_id: &str, thumbnail: Option<&str>) -> Result<Vec<u8>, MusicError> {
    if let Some(bytes) = store::cached_album_art(video_id) {
        return Ok(bytes);
    }
    let url = thumbnail
        .filter(|u| !u.is_empty())
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("https://i.ytimg.com/vi/{video_id}/hqdefault.jpg"));
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()?;
    let resp = client.get(url).send()?;
    if !resp.status().is_success() {
        return Err(MusicError::Message(format!(
            "album art HTTP {}",
            resp.status()
        )));
    }
    let bytes = resp.bytes()?.to_vec();
    if bytes.is_empty() {
        return Err(MusicError::Message("album art response was empty".into()));
    }
    let _ = store::store_album_art(video_id, &bytes);
    Ok(bytes)
}
