use axum::Router;
use axum::body::Body;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use futures_util::{SinkExt, StreamExt};
use include_dir::{Dir, include_dir};
use player::PlayerSession;
use serde::Deserialize;
use serde_json::{Value, json};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use store::{ConfigStore, FavoritesStore};
use tower_http::cors::{AllowOrigin, CorsLayer};
use tower_http::services::ServeDir;
use ymc_core::mpv_args::ytdl_format_for_quality;
use ymc_core::parse::watch_url;
use ytmusic::{builtin_live_streams, default_api, search_radio_browser};

static EMBEDDED_WEB: Dir<'_> = include_dir!("$OUT_DIR/embedded-web");

#[derive(Clone)]
struct AppState {
    player: Arc<Mutex<PlayerSession>>,
    allowed_origins: Vec<String>,
    auth_token: Option<String>,
}

pub fn serve_blocking(host: &str, port: u16) -> Result<(), String> {
    serve_blocking_auth(host, port, None)
}

pub fn serve_blocking_auth(
    host: &str,
    port: u16,
    auth_token: Option<String>,
) -> Result<(), String> {
    let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    rt.block_on(serve_auth(host, port, auth_token))
}

pub async fn serve(host: &str, port: u16) -> Result<(), String> {
    serve_auth(host, port, None).await
}

pub async fn serve_auth(host: &str, port: u16, auth_token: Option<String>) -> Result<(), String> {
    player::set_url_transform(plugins::transform_stream_url);
    let config = ConfigStore::open().map(|s| s.config).unwrap_or_default();
    let state = AppState {
        player: Arc::new(Mutex::new(PlayerSession::new(config))),
        allowed_origins: default_origins(port),
        auth_token,
    };
    let app = companion_router(state);
    let addr: SocketAddr = format!("{host}:{port}")
        .parse()
        .map_err(|e| format!("bad bind address: {e}"))?;
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .map_err(|e| e.to_string())?;
    println!("Web companion listening on http://{addr}");
    axum::serve(listener, app).await.map_err(|e| e.to_string())
}

fn companion_router(state: AppState) -> Router {
    let app = Router::new()
        .route("/ws", get(ws_handler))
        .route("/health", get(|| async { "ok" }))
        .route("/audio", get(audio_handler))
        .with_state(state)
        .layer(
            CorsLayer::new()
                .allow_origin(AllowOrigin::predicate(|origin, _| {
                    origin.to_str().ok().is_some_and(|value| {
                        value.starts_with("http://localhost:")
                            || value.starts_with("http://127.0.0.1:")
                            || value.starts_with("http://[::1]:")
                    })
                }))
                .allow_methods(tower_http::cors::Any)
                .allow_headers(tower_http::cors::Any),
        );
    if let Some(web_dir) = disk_web_dir() {
        app.fallback_service(ServeDir::new(web_dir).append_index_html_on_directories(true))
    } else {
        app.fallback(embedded_static)
    }
}

fn disk_web_dir() -> Option<PathBuf> {
    let cwd = std::env::current_dir()
        .unwrap_or_default()
        .join("web")
        .join("dist");
    if cwd.join("index.html").is_file() {
        return Some(cwd);
    }
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(Path::to_path_buf))?;
    let beside_exe = exe_dir.join("web").join("dist");
    if beside_exe.join("index.html").is_file() {
        Some(beside_exe)
    } else {
        None
    }
}

async fn embedded_static(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let candidate = if path.is_empty() { "index.html" } else { path };
    if let Some(file) = EMBEDDED_WEB.get_file(candidate) {
        return embedded_file_response(file.path().to_string_lossy().as_ref(), file.contents());
    }
    if let Some(file) = EMBEDDED_WEB.get_file("index.html") {
        return embedded_file_response("index.html", file.contents());
    }
    (StatusCode::NOT_FOUND, "web ui not bundled").into_response()
}

fn embedded_file_response(path: &str, bytes: &[u8]) -> Response {
    Response::builder()
        .status(StatusCode::OK)
        .header("content-type", mime_for_path(path))
        .body(Body::from(bytes.to_vec()))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

fn mime_for_path(path: &str) -> &'static str {
    match Path::new(path)
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "webmanifest" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "map" => "application/json",
        _ => "application/octet-stream",
    }
}

fn default_origins(port: u16) -> Vec<String> {
    vec![
        format!("http://localhost:{port}"),
        format!("http://127.0.0.1:{port}"),
        format!("http://[::1]:{port}"),
    ]
}

fn origin_allowed(headers: &HeaderMap, allowed: &[String]) -> bool {
    let origin = headers
        .get("origin")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if origin.is_empty() {
        let host = headers
            .get("host")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_ascii_lowercase();
        return host.starts_with("localhost:")
            || host.starts_with("127.0.0.1:")
            || host.starts_with("[::1]:");
    }
    if allowed.iter().any(|o| o == origin) {
        return true;
    }
    if let (Ok(origin_url), Some(host)) = (
        url::Url::parse(origin),
        headers.get("host").and_then(|v| v.to_str().ok()),
    ) {
        return origin_url.host_str().is_some()
            && origin_url
                .host_str()
                .zip(host.split(':').next())
                .is_some_and(|(a, b)| a.eq_ignore_ascii_case(b));
    }
    false
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<AppState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if !origin_allowed(&headers, &state.allowed_origins) {
        return (StatusCode::FORBIDDEN, "origin not allowed").into_response();
    }
    if let Some(expected) = &state.auth_token {
        let provided = headers
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .trim_start_matches("Bearer ")
            .to_string();
        if provided != *expected {
            return (StatusCode::UNAUTHORIZED, "web auth required").into_response();
        }
    }
    ws.on_upgrade(move |socket| handle_socket(socket, state))
}

async fn handle_socket(socket: WebSocket, state: AppState) {
    let (mut sender, mut receiver) = socket.split();
    let _ = sender
        .send(Message::Text(
            json!({"type":"event","event":"connected"})
                .to_string()
                .into(),
        ))
        .await;
    send_state(&mut sender, &state).await;
    let mut ticker = tokio::time::interval(std::time::Duration::from_secs(1));
    loop {
        let msg = tokio::select! {
            _ = ticker.tick() => {
                send_state(&mut sender, &state).await;
                continue;
            }
            incoming = receiver.next() => incoming,
        };
        let Some(Ok(msg)) = msg else { break };
        let Message::Text(text) = msg else { continue };
        let Ok(value) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        match value.get("type").and_then(|v| v.as_str()) {
            Some("command") => {
                handle_command(&state, value.get("action"));
                send_state(&mut sender, &state).await;
            }
            Some("search-request") => {
                let query = value.get("query").and_then(|v| v.as_str()).unwrap_or("");
                let results = default_api()
                    .search(query)
                    .map(|r| {
                        r.songs()
                            .into_iter()
                            .map(|t| json!({"type":"song","data": t}))
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                let _ = sender
                    .send(Message::Text(
                        json!({"type":"search-results","results": results})
                            .to_string()
                            .into(),
                    ))
                    .await;
            }
            Some("favorites-request") => {
                let tracks = FavoritesStore::open().load().unwrap_or_default();
                let _ = sender
                    .send(Message::Text(
                        json!({"type":"favorites-list","tracks": tracks})
                            .to_string()
                            .into(),
                    ))
                    .await;
            }
            Some("favorites-toggle") => {
                if let Some(track) = value.get("track") {
                    if let Ok(track) = serde_json::from_value(track.clone()) {
                        let _ = FavoritesStore::open().toggle(&track);
                    }
                }
                let tracks = FavoritesStore::open().load().unwrap_or_default();
                let _ = sender
                    .send(Message::Text(
                        json!({"type":"favorites-list","tracks": tracks})
                            .to_string()
                            .into(),
                    ))
                    .await;
            }
            Some("live-streams-request") => {
                let stations = builtin_live_streams();
                let _ = sender
                    .send(Message::Text(
                        json!({"type":"live-streams-list","stations": stations})
                            .to_string()
                            .into(),
                    ))
                    .await;
            }
            Some("radio-search-request") => {
                let query = value.get("query").and_then(|v| v.as_str()).unwrap_or("");
                let stations = search_radio_browser(query).unwrap_or_default();
                let _ = sender
                    .send(Message::Text(
                        json!({"type":"radio-search-results","stations": stations})
                            .to_string()
                            .into(),
                    ))
                    .await;
            }
            Some("radio-history-request") => {
                let stations = store::RadioHistoryStore::open().load().unwrap_or_default();
                let _ = sender
                    .send(Message::Text(
                        json!({"type":"radio-history-list","stations": stations})
                            .to_string()
                            .into(),
                    ))
                    .await;
            }
            Some("radio-play") => {
                if let Some(station) = value.get("station") {
                    if let (Some(url), Some(name), Some(id)) = (
                        station.get("streamUrl").and_then(|v| v.as_str()),
                        station.get("name").and_then(|v| v.as_str()),
                        station.get("id").and_then(|v| v.as_str()),
                    ) {
                        let _ = state.player.lock().expect("player").play_url(url, name);
                        let _ =
                            store::RadioHistoryStore::open().push(ymc_core::types::RadioStation {
                                id: id.to_string(),
                                name: name.to_string(),
                                stream_url: url.to_string(),
                                region: None,
                                genre: None,
                                source: Some("web".into()),
                                stationuuid: None,
                            });
                    }
                }
                send_state(&mut sender, &state).await;
            }
            Some("config-update") => {
                if let Ok(mut store) = ConfigStore::open() {
                    if let Some(cfg) = value.get("config") {
                        if let Some(volume) = cfg.get("volume").and_then(|v| v.as_f64()) {
                            store.config.volume = volume as f32;
                        }
                        if let Some(theme) = cfg.get("theme").and_then(|v| v.as_str()) {
                            store.config.theme = theme.to_string();
                        }
                    }
                    let _ = store.save();
                    let _ = sender
                        .send(Message::Text(
                            json!({"type":"config-update","config": store.config})
                                .to_string()
                                .into(),
                        ))
                        .await;
                }
            }
            Some("import-request") => {
                let source = value
                    .get("source")
                    .and_then(|v| v.as_str())
                    .unwrap_or("youtube");
                let url = value.get("url").and_then(|v| v.as_str()).unwrap_or("");
                let name = value.get("name").and_then(|v| v.as_str());
                match ytmusic::import_playlist(source, url, name) {
                    Ok(playlist) => {
                        if let Ok(mut store) = ConfigStore::open() {
                            store.config.playlists.push(playlist.clone());
                            let _ = store.save();
                        }
                        let _ = sender
                            .send(Message::Text(
                                json!({"type":"import-result","data": playlist})
                                    .to_string()
                                    .into(),
                            ))
                            .await;
                    }
                    Err(err) => {
                        let _ = sender
                            .send(Message::Text(
                                json!({"type":"error","error": err.to_string()})
                                    .to_string()
                                    .into(),
                            ))
                            .await;
                    }
                }
            }
            Some("auth-request") => {
                let _ = sender
                    .send(Message::Text(
                        json!({"type":"auth","success": true}).to_string().into(),
                    ))
                    .await;
            }
            _ => {}
        }
    }
}

fn handle_command(state: &AppState, action: Option<&Value>) {
    let Some(action) = action else { return };
    let kind = action.get("type").and_then(|v| v.as_str()).unwrap_or("");
    let player = state.player.lock().expect("player");
    match kind {
        "PAUSE" | "pause" => {
            let _ = player.pause();
        }
        "RESUME" | "resume" => {
            let _ = player.resume();
        }
        "NEXT" | "next" => {
            let _ = player.skip();
        }
        "PREVIOUS" | "previous" => {
            let _ = player.back();
        }
        "PLAY" | "play" => {
            if let Some(id) = action.get("videoId").and_then(|v| v.as_str()) {
                let _ = player.play_video_id(id);
            }
        }
        "SET_VOLUME" | "setVolume" => {
            if let Some(v) = action.get("volume").and_then(|v| v.as_f64()) {
                let _ = player.set_volume(v as f32);
            }
        }
        "SEEK" | "seek" => {
            if let Some(v) = action.get("progress").and_then(|v| v.as_f64()) {
                let _ = player.seek_to(v);
            }
        }
        "TOGGLE_SHUFFLE" | "toggleShuffle" => player.toggle_shuffle(),
        "CYCLE_REPEAT" | "cycleRepeat" => player.cycle_repeat(),
        "TOGGLE_PLAY_PAUSE" | "togglePlayPause" => {
            let _ = player.toggle_pause();
        }
        _ => {}
    }
}

async fn send_state(
    sender: &mut futures_util::stream::SplitSink<WebSocket, Message>,
    state: &AppState,
) {
    let snap = {
        let player = state.player.lock().expect("player");
        let _ = player.poll_progress();
        player.snapshot()
    };
    let payload = json!({
        "type": "state-update",
        "state": {
            "currentTrack": snap.current,
            "isPlaying": snap.is_playing,
            "volume": snap.volume,
            "progress": snap.progress,
            "duration": snap.duration,
            "queue": snap.queue,
            "queuePosition": snap.queue_position,
            "shuffle": snap.shuffle,
            "repeat": snap.repeat.as_str(),
        }
    });
    let _ = sender.send(Message::Text(payload.to_string().into())).await;
}

#[derive(Deserialize)]
struct AudioQuery {
    id: Option<String>,
    v: Option<String>,
}

async fn audio_handler(Query(query): Query<AudioQuery>) -> Response {
    let id = query.id.or(query.v).unwrap_or_default();
    if id.len() != 11
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return (StatusCode::BAD_REQUEST, "invalid video id").into_response();
    }
    match resolve_stream_url(&id) {
        Ok(url) if is_safe_stream_url(&url) => {
            match reqwest::Client::new().get(&url).send().await {
                Ok(resp) => {
                    let status =
                        StatusCode::from_u16(resp.status().as_u16()).unwrap_or(StatusCode::OK);
                    let content_type = resp
                        .headers()
                        .get(reqwest::header::CONTENT_TYPE)
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("audio/mpeg")
                        .to_string();
                    Response::builder()
                        .status(status)
                        .header("content-type", content_type)
                        .body(Body::from_stream(resp.bytes_stream()))
                        .unwrap_or_else(|_| StatusCode::BAD_GATEWAY.into_response())
                }
                Err(_) => (StatusCode::BAD_GATEWAY, "stream fetch failed").into_response(),
            }
        }
        Ok(_) => (StatusCode::BAD_GATEWAY, "unsafe stream url").into_response(),
        Err(err) => (StatusCode::BAD_GATEWAY, err).into_response(),
    }
}

fn resolve_stream_url(video_id: &str) -> Result<String, String> {
    let format = ytdl_format_for_quality(
        ConfigStore::open()
            .ok()
            .and_then(|store| store.config.stream_quality)
            .as_deref(),
    );
    let output = std::process::Command::new(if cfg!(windows) {
        "yt-dlp.exe"
    } else {
        "yt-dlp"
    })
    .args(["-g", "-f", format, &watch_url(video_id)])
    .output()
    .or_else(|_| {
        std::process::Command::new("yt-dlp")
            .args(["-g", "-f", format, &watch_url(video_id)])
            .output()
    })
    .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into());
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .next()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "yt-dlp returned no url".into())
}

fn is_safe_stream_url(url: &str) -> bool {
    let Ok(parsed) = url::Url::parse(url) else {
        return false;
    };
    if parsed.scheme() != "https" && parsed.scheme() != "http" {
        return false;
    }
    let host = parsed.host_str().unwrap_or("").to_ascii_lowercase();
    if host == "localhost" || host.ends_with(".localhost") || host == "127.0.0.1" {
        return false;
    }
    host.ends_with("googlevideo.com")
        || host.ends_with("youtube.com")
        || host.ends_with("ytimg.com")
        || host.ends_with("google.com")
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    #[test]
    fn origin_allowlist_accepts_loopback() {
        let mut headers = HeaderMap::new();
        headers.insert("origin", HeaderValue::from_static("http://127.0.0.1:3000"));
        assert!(origin_allowed(&headers, &default_origins(3000)));
        headers.insert("origin", HeaderValue::from_static("https://evil.example"));
        assert!(!origin_allowed(&headers, &default_origins(3000)));
    }

    #[test]
    fn stream_proxy_blocks_loopback_and_allows_googlevideo() {
        assert!(!is_safe_stream_url("http://127.0.0.1/secret"));
        assert!(is_safe_stream_url(
            "https://rr1---sn-abc.googlevideo.com/videoplayback"
        ));
    }

    fn test_router() -> Router {
        companion_router(AppState {
            player: Arc::new(Mutex::new(PlayerSession::new(Default::default()))),
            allowed_origins: default_origins(3000),
            auth_token: None,
        })
    }

    #[tokio::test]
    async fn get_root_returns_index_html_without_repo_cwd() {
        use http_body_util::BodyExt;
        use tower::ServiceExt;

        let original = std::env::current_dir().unwrap();
        let tmp = std::env::temp_dir().join(format!("ymc-web-cwd-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp);
        std::env::set_current_dir(&tmp).unwrap();
        let response = test_router()
            .oneshot(
                axum::http::Request::builder()
                    .uri("/")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let _ = std::env::set_current_dir(original);
        let _ = std::fs::remove_dir_all(&tmp);
        assert_eq!(status, StatusCode::OK);
        let html = String::from_utf8_lossy(&bytes);
        assert!(
            html.contains("<html") || html.contains("<!doctype") || html.contains("<!DOCTYPE"),
            "expected index HTML, got: {html}"
        );
    }
}
