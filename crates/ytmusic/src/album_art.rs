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
    let bytes = client.get(url).send()?.bytes()?.to_vec();
    let _ = store::store_album_art(video_id, &bytes);
    Ok(bytes)
}
