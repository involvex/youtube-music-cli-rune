use url::Url;

fn is_video_id(value: &str) -> bool {
    value.len() == 11
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

pub fn parse_play_target_line(line: &str) -> Option<String> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return None;
    }
    if is_video_id(trimmed) {
        return Some(trimmed.to_string());
    }
    let Ok(url) = Url::parse(trimmed) else {
        return None;
    };
    let host = url.host_str()?.trim_start_matches("www.");
    if host == "youtu.be" {
        let id = url.path().trim_start_matches('/').split('/').next()?;
        return is_video_id(id).then(|| id.to_string());
    }
    if host == "youtube.com" || host == "music.youtube.com" {
        let video_id = url
            .query_pairs()
            .find(|(k, _)| k == "v")
            .map(|(_, v)| v.into_owned())?;
        return is_video_id(&video_id).then_some(video_id);
    }
    None
}

pub fn parse_play_targets_from_text(text: &str) -> Vec<String> {
    let mut ids = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for line in text.lines() {
        if let Some(id) = parse_play_target_line(line) {
            if seen.insert(id.clone()) {
                ids.push(id);
            }
        }
    }
    ids
}

pub fn parse_playlist_id(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with("PL")
        || trimmed.starts_with("VL")
        || trimmed.starts_with("RD")
        || trimmed.starts_with("OL")
        || trimmed == "LM"
    {
        return Some(trimmed.trim_start_matches("VL").to_string());
    }
    let Ok(url) = Url::parse(trimmed) else {
        return None;
    };
    url.query_pairs()
        .find(|(k, _)| k == "list")
        .map(|(_, v)| v.into_owned())
        .filter(|id| !id.is_empty())
}

pub fn watch_url(video_id: &str) -> String {
    format!("https://www.youtube.com/watch?v={video_id}")
}

pub fn parse_download_target_line(line: &str) -> Option<String> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return None;
    }
    Some(trimmed.to_string())
}

pub fn parse_download_targets_from_text(text: &str) -> Vec<String> {
    let mut targets = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for line in text.lines() {
        if let Some(target) = parse_download_target_line(line) {
            if seen.insert(target.clone()) {
                targets.push(target);
            }
        }
    }
    targets
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ids_and_youtube_urls() {
        let text = "
# comment
dQw4w9WgXcQ
https://www.youtube.com/watch?v=9bZkp7q19f0
https://music.youtube.com/watch?v=J---aiyznGQ
invalid line
";
        assert_eq!(
            parse_play_targets_from_text(text),
            vec!["dQw4w9WgXcQ", "9bZkp7q19f0", "J---aiyznGQ"]
        );
    }

    #[test]
    fn playlist_id_from_url_and_raw() {
        assert_eq!(
            parse_playlist_id("PLabc123"),
            Some("PLabc123".into())
        );
        assert_eq!(
            parse_playlist_id("https://music.youtube.com/playlist?list=PLxyz"),
            Some("PLxyz".into())
        );
    }

    #[test]
    fn download_targets_keep_playlist_ids_and_urls() {
        let text = "
# comment
dQw4w9WgXcQ
https://music.youtube.com/watch?v=J---aiyznGQ
VLPLm90DCMQmtlk26B3JPo9E1cJULsgeUNrP

dQw4w9WgXcQ
";
        assert_eq!(
            parse_download_targets_from_text(text),
            vec![
                "dQw4w9WgXcQ",
                "https://music.youtube.com/watch?v=J---aiyznGQ",
                "VLPLm90DCMQmtlk26B3JPo9E1cJULsgeUNrP",
            ]
        );
        assert!(parse_download_targets_from_text("\n# only comments\n").is_empty());
    }
}
