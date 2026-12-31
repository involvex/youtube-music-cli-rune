use crate::{MusicError, default_api};
use serde_json::{Value, json};
use store::{ConfigStore, HistoryStore};
use ymc_core::types::Track;

pub fn tool_definitions() -> Value {
    json!([
        {"name":"search_tracks","description":"Search for tracks on YouTube Music","parameters":{"type":"object","properties":{"query":{"type":"string"},"limit":{"type":"number"}},"required":["query"]}},
        {"name":"get_playlist","description":"Get details of a playlist","parameters":{"type":"object","properties":{"playlistId":{"type":"string"}},"required":["playlistId"]}},
        {"name":"get_suggestions","description":"Get track suggestions based on a track","parameters":{"type":"object","properties":{"videoId":{"type":"string"}},"required":["videoId"]}},
        {"name":"get_user_favorites","description":"Get user favorite tracks","parameters":{"type":"object","properties":{},"required":[]}},
        {"name":"generate_playlist","description":"Generate a playlist from a mood or description","parameters":{"type":"object","properties":{"description":{"type":"string"},"trackCount":{"type":"number"}},"required":["description"]}}
    ])
}

pub fn execute_tool(name: &str, args: &Value) -> Result<Value, MusicError> {
    match name {
        "search_tracks" => {
            let query = args.get("query").and_then(|v| v.as_str()).unwrap_or("");
            let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(10) as usize;
            let songs = default_api().search(query)?.songs();
            Ok(json!(songs.into_iter().take(limit).collect::<Vec<_>>()))
        }
        "get_playlist" => {
            let id = args
                .get("playlistId")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            Ok(json!(default_api().playlist(id)?))
        }
        "get_suggestions" => {
            let id = args.get("videoId").and_then(|v| v.as_str()).unwrap_or("");
            Ok(json!(default_api().suggestions(id)?))
        }
        "get_user_favorites" => Ok(json!(
            store::FavoritesStore::open().load().unwrap_or_default()
        )),
        "generate_playlist" => {
            let description = args
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or("music");
            let count = args
                .get("trackCount")
                .and_then(|v| v.as_u64())
                .unwrap_or(20) as usize;
            let tracks = generate_ai_playlist(description, count)?;
            Ok(json!(tracks))
        }
        other => Err(MusicError::Message(format!("unknown tool {other}"))),
    }
}

pub fn generate_ai_playlist(description: &str, count: usize) -> Result<Vec<Track>, MusicError> {
    let count = count.clamp(1, 50);
    let mut tracks = default_api().search(description)?.songs();
    if tracks.len() < count {
        let history = HistoryStore::open().load().unwrap_or_default();
        if let Some(entry) = history.first() {
            tracks.extend(
                default_api()
                    .suggestions(&entry.track.video_id)
                    .unwrap_or_default(),
            );
        }
    }
    tracks.truncate(count);
    if tracks.is_empty() {
        return Err(MusicError::Message(
            "no tracks found for that description".into(),
        ));
    }
    let mut store = ConfigStore::open().map_err(|e| MusicError::Message(e.to_string()))?;
    store.config.playlists.push(ymc_core::types::Playlist {
        playlist_id: format!("ai-{}", store.config.playlists.len() + 1),
        name: description.to_string(),
        tracks: tracks.clone(),
        ..Default::default()
    });
    let _ = store.save();
    Ok(tracks)
}

pub fn chat(prompt: &str) -> Result<String, MusicError> {
    let config = ConfigStore::open().map(|s| s.config).unwrap_or_default();
    let extra = &config.extra;
    let nested = extra.get("llm");
    let provider = nested
        .and_then(|v| v.get("provider"))
        .and_then(|v| v.as_str())
        .or_else(|| extra.get("llmProvider").and_then(|v| v.as_str()))
        .unwrap_or("openai");
    let api_key = nested
        .and_then(|v| v.get("apiKey"))
        .and_then(|v| v.as_str())
        .or_else(|| extra.get("llmApiKey").and_then(|v| v.as_str()))
        .or_else(|| extra.get("openaiApiKey").and_then(|v| v.as_str()))
        .unwrap_or("");
    if api_key.is_empty() {
        let tracks = generate_ai_playlist(prompt, 10)?;
        let listing = tracks
            .iter()
            .map(|t| format!("{} — {}", t.title, t.artist_names()))
            .collect::<Vec<_>>()
            .join("\n");
        return Ok(format!(
            "LLM API key is not set in config.json (llm.apiKey). Generated a local playlist instead:\n{listing}"
        ));
    }
    if provider == "gemini" {
        return gemini_chat(prompt, api_key);
    }
    let endpoint = nested
        .and_then(|v| v.get("endpoint"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty());
    let base = nested
        .and_then(|v| v.get("baseUrl"))
        .and_then(|v| v.as_str())
        .or_else(|| extra.get("llmBaseUrl").and_then(|v| v.as_str()));
    let model = nested
        .and_then(|v| v.get("model"))
        .and_then(|v| v.as_str())
        .unwrap_or("gpt-4o-mini");
    openai_chat(prompt, api_key, endpoint, base, model)
}

fn openai_chat(
    prompt: &str,
    api_key: &str,
    endpoint: Option<&str>,
    base: Option<&str>,
    model: &str,
) -> Result<String, MusicError> {
    let url = if let Some(endpoint) = endpoint {
        endpoint.to_string()
    } else {
        base.map(|b| format!("{}/chat/completions", b.trim_end_matches('/')))
            .unwrap_or_else(|| "https://api.openai.com/v1/chat/completions".into())
    };
    let body = json!({
        "model": model,
        "messages": [
            {"role":"system","content":"You are a YouTube Music assistant. Use tools when you need catalog data."},
            {"role":"user","content": prompt}
        ],
        "tools": tool_definitions().as_array().unwrap().iter().map(|t| json!({"type":"function","function": t})).collect::<Vec<_>>()
    });
    let client = reqwest::blocking::Client::new();
    let resp: Value = client
        .post(url)
        .bearer_auth(api_key)
        .json(&body)
        .send()?
        .json()?;
    if let Some(calls) = resp
        .pointer("/choices/0/message/tool_calls")
        .and_then(|v| v.as_array())
    {
        let mut notes = Vec::new();
        for call in calls {
            let name = call
                .pointer("/function/name")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let raw_args = call
                .pointer("/function/arguments")
                .and_then(|v| v.as_str())
                .unwrap_or("{}");
            let args: Value = serde_json::from_str(raw_args).unwrap_or(json!({}));
            notes.push(format!("{name}: {}", execute_tool(name, &args)?));
        }
        return Ok(notes.join("\n"));
    }
    Ok(resp
        .pointer("/choices/0/message/content")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string())
}

fn gemini_chat(prompt: &str, api_key: &str) -> Result<String, MusicError> {
    let url =
        "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.0-flash:generateContent";
    let body = json!({
        "contents": [{"parts":[{"text": prompt}]}]
    });
    let client = reqwest::blocking::Client::new();
    let resp: Value = client
        .post(url)
        .header("x-goog-api-key", api_key)
        .json(&body)
        .send()?
        .json()?;
    Ok(resp
        .pointer("/candidates/0/content/parts/0/text")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string())
}
