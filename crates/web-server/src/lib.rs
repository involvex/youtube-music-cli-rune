use axum::Router;
use axum::body::Body;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, Request, State};
use axum::http::{HeaderMap, Method, StatusCode, Uri};
use axum::middleware::{self, Next};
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

/// Shared body/header for rejected requests so clients (and docs) can rely on
/// one stable signal. The token itself is never logged or echoed.
const AUTH_REQUIRED_BODY: &str = "web auth required";
const AUTH_COOKIE_NAME: &str = "ymc_web_token";
const AUTH_COOKIE_MAX_AGE_SECS: u64 = 12 * 60 * 60;
const TOKEN_QUERY_PARAM: &str = "token";
/// WebSocket subprotocol carrying `<prefix><token>` (base64url, no padding).
/// Browsers cannot set `Authorization` on a WebSocket, but they can offer a
/// subprotocol, which also keeps the token out of the request URL.
const TOKEN_SUBPROTOCOL_PREFIX: &str = "ymc-token.";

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
    // An empty `--web-auth=` value disables auth instead of locking every
    // client out with a token nobody can present (HTTP strips empty values).
    let auth_token = auth_token.filter(|token| !token.trim().is_empty());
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
    let auth_state = state.clone();
    let app = Router::new()
        .route("/ws", get(ws_handler))
        .route("/health", get(health_handler))
        .route("/audio", get(audio_handler))
        .with_state(state);
    let app = if let Some(web_dir) = disk_web_dir() {
        app.fallback_service(ServeDir::new(web_dir).append_index_html_on_directories(true))
    } else {
        app.fallback(embedded_static)
    };
    // Auth middleware wraps every route (including the static fallback) and
    // runs before CORS; CORS preflights are exempt inside the middleware.
    app.layer(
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
    )
    .layer(middleware::from_fn_with_state(
        auth_state.clone(),
        require_web_auth,
    ))
    .with_state(auth_state)
}

/// Guard for every companion route when `--web-auth` is configured.
///
/// Authorized requests get a fresh `ymc_web_token` cookie so same-origin
/// browser follow-ups (static assets, `<audio src>`, WebSocket) keep working
/// without repeating the token. The token is never logged: this server emits
/// no access log with request URIs or headers.
async fn require_web_auth(
    State(state): State<AppState>,
    req: Request<Body>,
    next: Next,
) -> Response {
    let Some(expected) = &state.auth_token else {
        return next.run(req).await;
    };
    if req.method() == Method::OPTIONS {
        return next.run(req).await;
    }
    let query_token = query_token_param(req.uri().query());
    if !is_authorized(&state, req.headers(), query_token.as_deref()) {
        return unauthorized_response(req.uri().path(), req.headers());
    }
    let mut response = next.run(req).await;
    if let Ok(value) = auth_cookie_header(expected).parse() {
        response.headers_mut().append("set-cookie", value);
    }
    response
}

fn unauthorized_response(path: &str, headers: &HeaderMap) -> Response {
    let wants_html = headers
        .get("accept")
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.contains("text/html"));
    let is_page_path = !matches!(path, "/health" | "/audio" | "/ws");
    if wants_html && is_page_path {
        return Response::builder()
            .status(StatusCode::UNAUTHORIZED)
            .header("content-type", "text/html; charset=utf-8")
            .header("cache-control", "no-store")
            .body(Body::from(login_page_html(path)))
            .unwrap_or_else(|_| StatusCode::UNAUTHORIZED.into_response());
    }
    Response::builder()
        .status(StatusCode::UNAUTHORIZED)
        .header("www-authenticate", "Bearer realm=\"ymc\"")
        .body(Body::from(AUTH_REQUIRED_BODY))
        .unwrap_or_else(|_| StatusCode::UNAUTHORIZED.into_response())
}

fn login_page_html(next_path: &str) -> String {
    let action = escape_html_attr(&safe_next_path(next_path));
    format!(
        r#"<!doctype html>
<html lang="en">
  <head>
    <meta charset="UTF-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1.0" />
    <title>ymc — sign in</title>
    <style>
      body {{ font-family: system-ui, sans-serif; background: #07090c; color: #e6e9ee; display: grid; place-items: center; min-height: 100vh; margin: 0; }}
      main {{ width: min(22rem, calc(100vw - 2rem)); }}
      form {{ display: grid; gap: 0.75rem; }}
      input, button {{ font: inherit; padding: 0.6rem 0.75rem; border-radius: 0.5rem; }}
      input {{ background: #11151b; border: 1px solid #2a323d; color: inherit; }}
      button {{ background: #e6e9ee; border: 0; cursor: pointer; }}
    </style>
  </head>
  <body>
    <main>
      <h1>ymc web companion</h1>
      <p>Enter the access token configured with <code>--web-auth</code> to continue.</p>
      <form method="get" action="{action}">
        <label>
          Access token
          <input type="password" name="token" required autocomplete="current-password" autofocus />
        </label>
        <button type="submit">Continue</button>
      </form>
    </main>
  </body>
</html>
"#
    )
}

/// Only same-site absolute paths may be login return targets; anything else
/// (protocol-relative, backslash tricks, absolute URLs) falls back to `/`.
fn safe_next_path(path: &str) -> String {
    if path.starts_with('/')
        && !path.starts_with("//")
        && !path.contains('\\')
        && !path.chars().any(|c| c.is_control())
    {
        path.to_string()
    } else {
        "/".to_string()
    }
}

fn escape_html_attr(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn auth_cookie_header(token: &str) -> String {
    format!(
        "{AUTH_COOKIE_NAME}={}; Path=/; HttpOnly; SameSite=Strict; Max-Age={AUTH_COOKIE_MAX_AGE_SECS}",
        percent_encode_token(token)
    )
}

/// True when no token is configured, or any presented credential matches:
/// `Authorization: Bearer`, the `ymc_web_token` cookie, the WebSocket
/// subprotocol, or the `token` query parameter.
fn is_authorized(state: &AppState, headers: &HeaderMap, query_token: Option<&str>) -> bool {
    let Some(expected) = &state.auth_token else {
        return true;
    };
    [
        bearer_token(headers),
        cookie_token(headers),
        subprotocol_token(headers),
    ]
    .into_iter()
    .flatten()
    .chain(query_token.map(str::to_string))
    .any(|provided| tokens_match(&provided, expected))
}

fn bearer_token(headers: &HeaderMap) -> Option<String> {
    let value = headers.get("authorization")?.to_str().ok()?.trim();
    let token = value
        .strip_prefix("Bearer ")
        .or_else(|| value.strip_prefix("bearer "))
        .unwrap_or(value)
        .trim();
    if token.is_empty() {
        None
    } else {
        Some(token.to_string())
    }
}

fn cookie_token(headers: &HeaderMap) -> Option<String> {
    let value = headers.get("cookie")?.to_str().ok()?;
    for part in value.split(';') {
        let part = part.trim();
        if let Some((name, cookie_value)) = part.split_once('=') {
            if name.trim() == AUTH_COOKIE_NAME {
                let decoded = percent_decode(cookie_value.trim());
                if !decoded.is_empty() {
                    return Some(decoded);
                }
            }
        }
    }
    None
}

fn subprotocol_token(headers: &HeaderMap) -> Option<String> {
    for value in headers.get_all("sec-websocket-protocol") {
        let Ok(value) = value.to_str() else { continue };
        for protocol in value.split(',') {
            let protocol = protocol.trim();
            if let Some(encoded) = protocol.strip_prefix(TOKEN_SUBPROTOCOL_PREFIX) {
                if let Some(bytes) = base64url_decode(encoded) {
                    if let Ok(token) = String::from_utf8(bytes) {
                        if !token.is_empty() {
                            return Some(token);
                        }
                    }
                }
            }
        }
    }
    None
}

fn query_token_param(query: Option<&str>) -> Option<String> {
    let query = query?;
    for (key, value) in url::form_urlencoded::parse(query.as_bytes()) {
        if key == TOKEN_QUERY_PARAM && !value.is_empty() {
            return Some(value.into_owned());
        }
    }
    None
}

/// Constant-time equality over bytes so wrong-token timing does not reveal
/// how many leading characters matched.
fn tokens_match(provided: &str, expected: &str) -> bool {
    let provided = provided.as_bytes();
    let expected = expected.as_bytes();
    let mut diff = (provided.len() ^ expected.len()) as u8;
    for i in 0..provided.len().max(expected.len()) {
        let a = provided.get(i).copied().unwrap_or(0);
        let b = expected.get(i).copied().unwrap_or(0);
        diff |= a ^ b;
    }
    diff == 0
}

fn percent_encode_token(token: &str) -> String {
    let mut out = String::with_capacity(token.len());
    for byte in token.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(high), Some(low)) = (hex_value(bytes[i + 1]), hex_value(bytes[i + 2]))
        {
            out.push(high * 16 + low);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn base64url_decode(input: &str) -> Option<Vec<u8>> {
    let input = input.trim().trim_end_matches('=');
    if input.is_empty() || input.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut accumulator: u32 = 0;
    let mut bits = 0u32;
    for byte in input.bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'-' => 62,
            b'_' => 63,
            _ => return None,
        };
        accumulator = (accumulator << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((accumulator >> bits) as u8);
        }
    }
    Some(out)
}

async fn health_handler(State(state): State<AppState>, headers: HeaderMap, uri: Uri) -> Response {
    let query_token = query_token_param(uri.query());
    if !is_authorized(&state, &headers, query_token.as_deref()) {
        return unauthorized_response("/health", &headers);
    }
    "ok".into_response()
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

async fn embedded_static(State(state): State<AppState>, headers: HeaderMap, uri: Uri) -> Response {
    let query_token = query_token_param(uri.query());
    if !is_authorized(&state, &headers, query_token.as_deref()) {
        return unauthorized_response(uri.path(), &headers);
    }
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

#[derive(Deserialize)]
struct WsQuery {
    token: Option<String>,
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<WsQuery>,
) -> Response {
    if !origin_allowed(&headers, &state.allowed_origins) {
        return (StatusCode::FORBIDDEN, "origin not allowed").into_response();
    }
    if !is_authorized(&state, &headers, query.token.as_deref()) {
        return unauthorized_response("/ws", &headers);
    }
    // Offer only the version subprotocol: the token subprotocol the client
    // sent is consumed for auth above and never echoed back.
    ws.protocols(["ymc-v1"])
        .on_upgrade(move |socket| handle_socket(socket, state))
        .into_response()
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
    /// Alias used by older web bundles (`/audio?videoId=...`).
    #[serde(alias = "videoId")]
    video_id: Option<String>,
    token: Option<String>,
}

async fn audio_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<AudioQuery>,
) -> Response {
    if !is_authorized(&state, &headers, query.token.as_deref()) {
        return unauthorized_response("/audio", &headers);
    }
    let id = query.id.or(query.v).or(query.video_id).unwrap_or_default();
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

    const TEST_TOKEN: &str = "test-secret";

    fn authed_router() -> Router {
        companion_router(AppState {
            player: Arc::new(Mutex::new(PlayerSession::new(Default::default()))),
            allowed_origins: default_origins(3000),
            auth_token: Some(TEST_TOKEN.to_string()),
        })
    }

    fn request(uri: &str) -> axum::http::Request<Body> {
        axum::http::Request::builder()
            .uri(uri)
            .body(Body::empty())
            .unwrap()
    }

    fn request_with_headers(uri: &str, headers: &[(&str, &str)]) -> axum::http::Request<Body> {
        let mut builder = axum::http::Request::builder().uri(uri);
        for (name, value) in headers {
            builder = builder.header(*name, *value);
        }
        builder.body(Body::empty()).unwrap()
    }

    async fn body_text(response: axum::http::Response<Body>) -> String {
        use http_body_util::BodyExt;
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        String::from_utf8_lossy(&bytes).into_owned()
    }

    #[test]
    fn bearer_and_cookie_and_query_extraction() {
        let mut headers = HeaderMap::new();
        headers.insert("authorization", HeaderValue::from_static("Bearer abc123"));
        assert_eq!(bearer_token(&headers).as_deref(), Some("abc123"));
        headers.insert("authorization", HeaderValue::from_static("bearer abc123"));
        assert_eq!(bearer_token(&headers).as_deref(), Some("abc123"));

        let mut headers = HeaderMap::new();
        headers.insert(
            "cookie",
            HeaderValue::from_static("other=a; ymc_web_token=a%20b%2Bc; x=y"),
        );
        assert_eq!(cookie_token(&headers).as_deref(), Some("a b+c"));

        assert_eq!(
            query_token_param(Some("id=x&token=a+b%26c")).as_deref(),
            Some("a b&c")
        );
        assert_eq!(query_token_param(Some("id=x")), None);
        assert_eq!(query_token_param(Some("token=")), None);
        assert_eq!(query_token_param(None), None);
    }

    #[test]
    fn subprotocol_token_decoding_and_matching() {
        // `c2VjcmV0` is base64url("secret") without padding.
        let mut headers = HeaderMap::new();
        headers.insert(
            "sec-websocket-protocol",
            HeaderValue::from_static("ymc-v1, ymc-token.c2VjcmV0"),
        );
        assert_eq!(subprotocol_token(&headers).as_deref(), Some("secret"));

        let mut headers = HeaderMap::new();
        headers.insert(
            "sec-websocket-protocol",
            HeaderValue::from_static("ymc-token.!!!"),
        );
        assert_eq!(subprotocol_token(&headers), None);
        assert_eq!(base64url_decode(""), None);
        assert_eq!(base64url_decode("a"), None);

        assert!(tokens_match("secret", "secret"));
        assert!(!tokens_match("secreu", "secret"));
        assert!(!tokens_match("secret-longer", "secret"));
        assert!(!tokens_match("", "secret"));

        assert_eq!(
            percent_decode(&percent_encode_token("a b+c/d=")),
            "a b+c/d="
        );
    }

    #[test]
    fn login_next_path_is_sanitized() {
        assert_eq!(safe_next_path("/mini"), "/mini");
        assert_eq!(safe_next_path("/"), "/");
        assert_eq!(safe_next_path("//evil.example"), "/");
        assert_eq!(safe_next_path("https://evil.example"), "/");
        assert_eq!(safe_next_path("/\\evil"), "/");
        assert_eq!(escape_html_attr("/a\"b&c"), "/a&quot;b&amp;c");
    }

    #[tokio::test]
    async fn health_requires_token_when_auth_enabled() {
        use tower::ServiceExt;

        let response = authed_router().oneshot(request("/health")).await.unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        let authenticate = response
            .headers()
            .get("www-authenticate")
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_string();
        assert!(authenticate.contains("Bearer"), "{authenticate}");
        assert_eq!(body_text(response).await, AUTH_REQUIRED_BODY);

        let response = authed_router()
            .oneshot(request_with_headers(
                "/health",
                &[("authorization", "Bearer wrong")],
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

        for req in [
            request_with_headers(
                "/health",
                &[("authorization", &format!("Bearer {TEST_TOKEN}"))],
            ),
            request("/health?token=test-secret"),
            request_with_headers("/health", &[("cookie", "ymc_web_token=test-secret")]),
        ] {
            let response = authed_router().oneshot(req).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            assert_eq!(body_text(response).await, "ok");
        }
    }

    #[tokio::test]
    async fn audio_requires_token_before_id_validation() {
        use tower::ServiceExt;

        // Unauthenticated requests are rejected before any yt-dlp work,
        // even for malformed ids.
        let response = authed_router()
            .oneshot(request("/audio?id=x"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

        // Authenticated requests reach id validation (400, no yt-dlp call).
        let response = authed_router()
            .oneshot(request_with_headers(
                "/audio?id=x",
                &[("authorization", &format!("Bearer {TEST_TOKEN}"))],
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);

        let response = authed_router()
            .oneshot(request("/audio?id=x&token=test-secret"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);

        // The `videoId` alias used by older bundles resolves the same way.
        let response = authed_router()
            .oneshot(request_with_headers(
                "/audio?videoId=x",
                &[("authorization", &format!("Bearer {TEST_TOKEN}"))],
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn health_and_audio_stay_open_without_auth() {
        use tower::ServiceExt;

        let response = test_router().oneshot(request("/health")).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);

        let response = test_router().oneshot(request("/audio?id=x")).await.unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn static_ui_requires_token_with_login_page_for_browsers() {
        use tower::ServiceExt;

        // Browser navigation gets the sign-in form, not a bare error.
        let response = authed_router()
            .oneshot(request_with_headers(
                "/mini",
                &[("accept", "text/html,application/xhtml+xml")],
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(
            response
                .headers()
                .get("content-type")
                .and_then(|value| value.to_str().ok()),
            Some("text/html; charset=utf-8")
        );
        let html = body_text(response).await;
        assert!(html.contains(r#"name="token""#), "{html}");
        assert!(html.contains(r#"action="/mini""#), "{html}");

        // Non-browser requests keep the stable plain-text 401.
        let response = authed_router()
            .oneshot(request_with_headers("/", &[("accept", "*/*")]))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(body_text(response).await, AUTH_REQUIRED_BODY);

        let response = authed_router()
            .oneshot(request("/assets/index.js"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

        // A token in the page URL authorizes and sets the session cookie so
        // the browser UI works seamlessly from then on.
        let response = authed_router()
            .oneshot(request("/?token=test-secret"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let cookie = response
            .headers()
            .get("set-cookie")
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_string();
        assert!(cookie.contains("ymc_web_token=test-secret"), "{cookie}");
        assert!(cookie.contains("HttpOnly"), "{cookie}");
        assert!(cookie.contains("SameSite=Strict"), "{cookie}");

        // CORS preflights carry no credentials and must not be blocked.
        let response = authed_router()
            .oneshot(
                axum::http::Request::builder()
                    .method(Method::OPTIONS)
                    .uri("/health")
                    .header("origin", "http://127.0.0.1:3000")
                    .header("access-control-request-method", "GET")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_ne!(response.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn ws_handshake_auth_variants() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, authed_router()).await;
        });

        async fn handshake(port: u16, path: &str, extra_headers: &str) -> String {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
                .await
                .unwrap();
            let request = format!(
                "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\
                 Upgrade: websocket\r\nConnection: Upgrade\r\n\
                 Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
                 Sec-WebSocket-Version: 13\r\n\
                 Origin: http://127.0.0.1:{port}\r\n\
                 {extra_headers}\r\n"
            );
            stream.write_all(request.as_bytes()).await.unwrap();
            let mut buffer = Vec::new();
            let mut chunk = [0u8; 1024];
            loop {
                match tokio::time::timeout(
                    std::time::Duration::from_secs(2),
                    stream.read(&mut chunk),
                )
                .await
                {
                    Ok(Ok(0)) | Ok(Err(_)) | Err(_) => break,
                    Ok(Ok(n)) => {
                        buffer.extend_from_slice(&chunk[..n]);
                        if buffer.windows(4).any(|window| window == &b"\r\n\r\n"[..]) {
                            break;
                        }
                    }
                }
            }
            String::from_utf8_lossy(&buffer).into_owned()
        }

        let rejected = handshake(port, "/ws", "").await;
        assert!(rejected.contains("401"), "{rejected}");

        let rejected = handshake(port, "/ws", "Authorization: Bearer wrong\r\n").await;
        assert!(rejected.contains("401"), "{rejected}");

        for (path, headers) in [
            ("/ws", "Authorization: Bearer test-secret\r\n"),
            ("/ws?token=test-secret", ""),
            (
                "x",
                "Sec-WebSocket-Protocol: ymc-v1, ymc-token.dGVzdC1zZWNyZXQ\r\n",
            ),
            ("/ws", "Cookie: ymc_web_token=test-secret\r\n"),
        ] {
            let path = if path == "x" { "/ws" } else { path };
            let accepted = handshake(port, path, headers).await;
            assert!(accepted.contains("101"), "{accepted}");
        }

        server.abort();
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
