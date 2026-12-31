use crate::MusicError;
use ymc_core::types::RadioStation;

pub fn builtin_radio_stations() -> Vec<RadioStation> {
    vec![
        RadioStation {
            id: "rockland-kl".into(),
            name: "Rockland Radio — Kaiserslautern".into(),
            stream_url: "https://streams.rockland.de/kl/mp3-192/".into(),
            region: Some("Kaiserslautern".into()),
            genre: Some("Rock 'n' Pop".into()),
            source: Some("builtin".into()),
            stationuuid: None,
        },
        RadioStation {
            id: "fcc-coderadio".into(),
            name: "freeCodeCamp Code Radio".into(),
            stream_url: "https://coderadio-relay-ffm.freecodecamp.org/radio/8010/radio.mp3".into(),
            region: None,
            genre: Some("coding".into()),
            source: Some("builtin".into()),
            stationuuid: None,
        },
        RadioStation {
            id: "anomaly-fm".into(),
            name: "Anomaly FM".into(),
            stream_url: "https://anomaly.fm/radio".into(),
            region: None,
            genre: Some("electronic".into()),
            source: Some("builtin".into()),
            stationuuid: None,
        },
    ]
}

pub fn builtin_live_streams() -> Vec<RadioStation> {
    vec![
        RadioStation {
            id: "lofi-girl".into(),
            name: "Lofi Girl — beats to relax/study to".into(),
            stream_url: "https://www.youtube.com/@LofiGirl/live".into(),
            region: None,
            genre: Some("lofi".into()),
            source: Some("live-catalog".into()),
            stationuuid: None,
        },
        RadioStation {
            id: "claude-live".into(),
            name: "Claude — Live".into(),
            stream_url: "https://www.youtube.com/@claude/live".into(),
            region: None,
            genre: Some("coding".into()),
            source: Some("live-catalog".into()),
            stationuuid: None,
        },
    ]
}

pub fn search_radio_browser(query: &str) -> Result<Vec<RadioStation>, MusicError> {
    let client = reqwest::blocking::Client::builder()
        .user_agent("youtube-music-cli/radio-browser")
        .timeout(std::time::Duration::from_secs(12))
        .build()?;
    let url = format!(
        "https://de1.api.radio-browser.info/json/stations/search?name={}&limit=40&hidebroken=true",
        urlencoding_lite(query)
    );
    let json: serde_json::Value = client.get(url).send()?.json()?;
    let mut stations = Vec::new();
    if let Some(arr) = json.as_array() {
        for item in arr {
            let uuid = item
                .get("stationuuid")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let name = item
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            let stream = item
                .get("url_resolved")
                .or_else(|| item.get("url"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            if uuid.is_empty() || name.is_empty() || stream.is_empty() {
                continue;
            }
            stations.push(RadioStation {
                id: uuid.to_string(),
                name: name.to_string(),
                stream_url: stream.to_string(),
                region: item
                    .get("country")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string()),
                genre: item
                    .get("tags")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string()),
                source: Some("radio-browser".into()),
                stationuuid: Some(uuid.to_string()),
            });
        }
    }
    Ok(stations)
}

fn urlencoding_lite(s: &str) -> String {
    s.replace(' ', "%20")
}
