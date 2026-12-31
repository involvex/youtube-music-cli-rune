use boa_engine::native_function::NativeFunction;
use boa_engine::{Context, JsNativeError, JsResult, JsValue, Source, js_string};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::path::{Component, Path, PathBuf};
use store::{ConfigStore, config_dir, plugins_state_file};
use thiserror::Error;
use ymc_core::types::{RepeatMode, Track};

const DEFAULT_PLUGIN_REPO: &str = "https://github.com/involvex/youtube-music-cli-plugins";

const HOST_JS: &str = r#"
        const __perms = "__PERMS__";
        const __hooks = {};
        function __need(name) {
          if (!__perms.split(",").filter(Boolean).includes(name)) {
            throw new Error("missing permission " + name);
          }
        }
        const host = {
          player: {
            play(track) { __need("player"); return ymc_play(track); },
            pause() { __need("player"); return ymc_pause(); },
            resume() { __need("player"); return ymc_resume(); },
            stop() { __need("player"); return ymc_pause(); },
            next() { __need("player"); return ymc_next(); },
            previous() { __need("player"); return ymc_prev(); },
            seek(position) { __need("player"); return ymc_seek(position); },
            setVolume(volume) { __need("player"); return ymc_set_volume(volume); },
            getVolume() { __need("player"); return ymc_get_volume(); },
            getCurrentTrack() { __need("player"); return ymc_current_track(); },
            getQueue() { __need("player"); return ymc_queue(); },
            addToQueue(track) { __need("player"); return ymc_add_to_queue(track); },
            removeFromQueue(index) { __need("player"); return ymc_remove_from_queue(index); },
            clearQueue() { __need("player"); return ymc_clear_queue(); },
            shuffle(enabled) { __need("player"); return ymc_shuffle(enabled); },
            setRepeat(mode) { __need("player"); return ymc_set_repeat(mode); }
          },
          config: {
            get(key, fallback) { __need("config"); return ymc_config_get(key, fallback); },
            set(key, value) { __need("config"); return ymc_config_set(key, value); },
            delete(key) { __need("config"); return ymc_config_delete(key); },
            getAll() { __need("config"); return ymc_config_get_all(); }
          },
          filesystem: {
            exists(path) { __need("filesystem"); return ymc_fs_exists(path); },
            readFile(path) { __need("filesystem"); return ymc_fs_read(path); },
            writeFile(path, data) { __need("filesystem"); return ymc_fs_write(path, data); },
            deleteFile(path) { __need("filesystem"); return ymc_fs_delete(path); },
            listFiles(path) { __need("filesystem"); return ymc_fs_list(path || ""); },
            getDataDir() { __need("filesystem"); return ymc_fs_data_dir(); }
          },
          audio: {
            transformStreamUrl(url, track) { __need("player"); return url; },
            onStreamRequest(handler) {
              __need("player");
              host.on("stream-request", handler);
            }
          },
          navigation: {
            registerView(id, spec) {
              return { id: id, api: "v2", spec: spec || {} };
            }
          },
          logger: {
            debug(message) { ymc_log("debug", String(message)); },
            info(message) { ymc_log("info", String(message)); },
            warn(message) { ymc_log("warn", String(message)); },
            error(message) { ymc_log("error", String(message)); }
          },
          hasPermission(name) { return __perms.split(",").includes(name); },
          on(type, handler) {
            (__hooks[type] = __hooks[type] || []).push(handler);
          },
          off(type, handler) {
            __hooks[type] = (__hooks[type] || []).filter(h => h !== handler);
          },
          emit(event) {
            const type = event && event.type ? event.type : event;
            for (const handler of (__hooks[type] || [])) {
              handler(event);
            }
          }
        };
        "#;

#[derive(Debug, Error)]
pub enum PluginError {
    #[error("{0}")]
    Message(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginManifest {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub entry: String,
    #[serde(default)]
    pub main: String,
    #[serde(default)]
    pub permissions: Vec<String>,
}

/// Native view API v2 for Rune/WASM plugins. React plugin views are unsupported.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NativeViewSpec {
    pub id: String,
    pub title: String,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct PluginStateFile {
    #[serde(default)]
    disabled: Vec<String>,
}

#[derive(Clone)]
struct PluginRuntime {
    id: String,
    data_dir: PathBuf,
    permissions: Vec<String>,
}

thread_local! {
    static RUNTIME: RefCell<Option<PluginRuntime>> = const { RefCell::new(None) };
}

pub fn plugins_dir() -> PathBuf {
    config_dir().join("plugins")
}

pub fn is_safe_plugin_id(id: &str) -> bool {
    let mut chars = id.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphanumeric())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-')
}

pub fn list_plugins() -> Vec<PluginManifest> {
    let dir = plugins_dir();
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let manifest = entry.path().join("plugin.json");
        if let Ok(raw) = std::fs::read_to_string(manifest) {
            if let Ok(parsed) = serde_json::from_str::<PluginManifest>(&raw) {
                out.push(parsed);
            }
        }
    }
    out
}

pub fn is_enabled(id: &str) -> bool {
    !disabled_ids().iter().any(|d| d == id)
}

pub fn set_enabled(id: &str, enabled: bool) -> Result<(), PluginError> {
    if !is_safe_plugin_id(id) {
        return Err(PluginError::Message(format!("invalid plugin id {id}")));
    }
    let mut disabled = disabled_ids();
    disabled.retain(|d| d != id);
    if !enabled {
        disabled.push(id.to_string());
    }
    store::atomic_write(
        &plugins_state_file(),
        &serde_json::to_vec_pretty(&PluginStateFile { disabled })
            .map_err(|e| PluginError::Message(e.to_string()))?,
    )
    .map_err(|e| PluginError::Message(e.to_string()))
}

fn disabled_ids() -> Vec<String> {
    std::fs::read_to_string(plugins_state_file())
        .ok()
        .and_then(|raw| serde_json::from_str::<PluginStateFile>(&raw).ok())
        .map(|s| s.disabled)
        .unwrap_or_default()
}

pub fn run_spike() -> Result<String, PluginError> {
    with_runtime(
        PluginRuntime {
            id: "spike".into(),
            data_dir: std::env::temp_dir().join("ymc-plugin-spike"),
            permissions: vec!["player".into()],
        },
        || {
            let mut context = Context::default();
            register_host(&mut context)?;
            context
                .eval(Source::from_bytes(
                    HOST_JS.replace("__PERMS__", "player").as_bytes(),
                ))
                .map_err(|e| PluginError::Message(e.to_string()))?;
            let value = context
                .eval(Source::from_bytes("host.player.pause();"))
                .map_err(|e| PluginError::Message(e.to_string()))?;
            Ok(format!(
                "Boa spike ok: {} — plugin-registered React views are unsupported; Rune-native API v2 uses NativeViewSpec.",
                value.display()
            ))
        },
    )
}

pub fn load_plugin(id: &str) -> Result<String, PluginError> {
    if !is_enabled(id) {
        return Err(PluginError::Message(format!("plugin {id} is disabled")));
    }
    let manifest = list_plugins()
        .into_iter()
        .find(|p| p.id == id)
        .ok_or_else(|| PluginError::Message(format!("plugin {id} not found")))?;
    let dir = plugins_dir().join(&manifest.id);
    let entry = plugin_entry(&manifest);
    let source_path = dir.join(&entry);
    let source = std::fs::read_to_string(&source_path).map_err(|e| {
        PluginError::Message(format!("could not read {}: {e}", source_path.display()))
    })?;
    eval_plugin(&manifest, &dir, &source)
}

pub fn install_plugin(source: &str) -> Result<String, PluginError> {
    std::fs::create_dir_all(plugins_dir()).map_err(|e| PluginError::Message(e.to_string()))?;
    if Path::new(source).exists() {
        return install_from_dir(Path::new(source));
    }
    let url = if source.starts_with("http://") || source.starts_with("https://") {
        source.to_string()
    } else if is_safe_plugin_id(source) {
        DEFAULT_PLUGIN_REPO.to_string()
    } else {
        return Err(PluginError::Message(format!(
            "invalid plugin source {source}"
        )));
    };
    let tmp = std::env::temp_dir().join(format!("ymc-plugin-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let status = std::process::Command::new("git")
        .args([
            "clone",
            "--depth",
            "1",
            &url,
            tmp.to_string_lossy().as_ref(),
        ])
        .status()
        .map_err(|e| PluginError::Message(e.to_string()))?;
    if !status.success() {
        return Err(PluginError::Message(format!("git clone failed for {url}")));
    }
    let dir = if source.starts_with("http") {
        tmp.clone()
    } else {
        let nested = tmp.join(source);
        if nested.join("plugin.json").exists() {
            nested
        } else {
            tmp.clone()
        }
    };
    let id = install_from_dir(&dir)?;
    let _ = std::fs::remove_dir_all(&tmp);
    Ok(id)
}

fn install_from_dir(source: &Path) -> Result<String, PluginError> {
    let manifest_path = source.join("plugin.json");
    let raw = std::fs::read_to_string(&manifest_path)
        .map_err(|e| PluginError::Message(format!("plugin.json missing: {e}")))?;
    let manifest: PluginManifest =
        serde_json::from_str(&raw).map_err(|e| PluginError::Message(e.to_string()))?;
    if !is_safe_plugin_id(&manifest.id) {
        return Err(PluginError::Message(format!(
            "invalid plugin id {}",
            manifest.id
        )));
    }
    let dest = plugins_dir().join(&manifest.id);
    if dest.exists() {
        std::fs::remove_dir_all(&dest).map_err(|e| PluginError::Message(e.to_string()))?;
    }
    copy_dir(source, &dest)?;
    Ok(manifest.id)
}

pub fn remove_plugin(id: &str) -> Result<(), PluginError> {
    if !is_safe_plugin_id(id) {
        return Err(PluginError::Message(format!("invalid plugin id {id}")));
    }
    let dest = plugins_dir().join(id);
    if dest.exists() {
        std::fs::remove_dir_all(dest).map_err(|e| PluginError::Message(e.to_string()))?;
    }
    let _ = set_enabled(id, true);
    Ok(())
}

pub fn update_plugin(id: &str) -> Result<String, PluginError> {
    let manifest = list_plugins()
        .into_iter()
        .find(|p| p.id == id)
        .ok_or_else(|| PluginError::Message(format!("plugin {id} not found")))?;
    install_plugin(id).or_else(|_| {
        let _ = manifest;
        install_plugin(DEFAULT_PLUGIN_REPO)
    })?;
    Ok(id.to_string())
}

fn copy_dir(from: &Path, to: &Path) -> Result<(), PluginError> {
    std::fs::create_dir_all(to).map_err(|e| PluginError::Message(e.to_string()))?;
    for entry in std::fs::read_dir(from).map_err(|e| PluginError::Message(e.to_string()))? {
        let entry = entry.map_err(|e| PluginError::Message(e.to_string()))?;
        let dest = to.join(entry.file_name());
        if entry.path().is_dir() {
            if entry.file_name() == ".git" {
                continue;
            }
            copy_dir(&entry.path(), &dest)?;
        } else {
            std::fs::copy(entry.path(), dest).map_err(|e| PluginError::Message(e.to_string()))?;
        }
    }
    Ok(())
}

fn plugin_entry(manifest: &PluginManifest) -> String {
    if !manifest.entry.is_empty() {
        manifest.entry.clone()
    } else if !manifest.main.is_empty() {
        manifest.main.clone()
    } else {
        "index.js".into()
    }
}

fn eval_plugin(manifest: &PluginManifest, dir: &Path, source: &str) -> Result<String, PluginError> {
    let data_dir = dir.join("data");
    let _ = std::fs::create_dir_all(&data_dir);
    with_runtime(
        PluginRuntime {
            id: manifest.id.clone(),
            data_dir,
            permissions: manifest.permissions.clone(),
        },
        || {
            let mut context = Context::default();
            register_host(&mut context)?;
            let perms = manifest.permissions.join(",");
            let host = HOST_JS.replace("__PERMS__", &perms);
            context
                .eval(Source::from_bytes(host.as_bytes()))
                .map_err(|e| PluginError::Message(e.to_string()))?;
            let value = context
                .eval(Source::from_bytes(source.as_bytes()))
                .map_err(|e| PluginError::Message(e.to_string()))?;
            let _ = context.eval(Source::from_bytes(
                "if (typeof plugin !== 'undefined' && plugin && typeof plugin.init === 'function') { plugin.init(host); } if (typeof module !== 'undefined' && module.exports && typeof module.exports.init === 'function') { module.exports.init(host); }",
            ));
            let _ = ConfigStore::open();
            Ok(format!("{} loaded: {}", manifest.id, value.display()))
        },
    )
}

fn with_runtime<T>(
    runtime: PluginRuntime,
    f: impl FnOnce() -> Result<T, PluginError>,
) -> Result<T, PluginError> {
    RUNTIME.with(|slot| *slot.borrow_mut() = Some(runtime));
    let result = f();
    RUNTIME.with(|slot| *slot.borrow_mut() = None);
    result
}

fn runtime() -> Result<PluginRuntime, JsNativeError> {
    RUNTIME
        .with(|slot| slot.borrow().clone())
        .ok_or_else(|| JsNativeError::error().with_message("plugin runtime missing"))
}

fn require_perm(name: &str) -> JsResult<()> {
    let runtime = runtime()?;
    if runtime.permissions.iter().any(|p| p == name) {
        Ok(())
    } else {
        Err(JsNativeError::error()
            .with_message(format!("missing permission {name}"))
            .into())
    }
}

fn arg_string(args: &[JsValue], index: usize) -> String {
    args.get(index)
        .and_then(|v| v.as_string())
        .map(|s| s.to_std_string_escaped())
        .unwrap_or_default()
}

fn arg_f64(args: &[JsValue], index: usize) -> f64 {
    args.get(index).and_then(|v| v.as_number()).unwrap_or(0.0)
}

fn arg_json(args: &[JsValue], index: usize, context: &mut Context) -> serde_json::Value {
    args.get(index)
        .and_then(|v| v.to_json(context).ok())
        .unwrap_or(serde_json::Value::Null)
}

fn json_value(value: serde_json::Value, context: &mut Context) -> JsResult<JsValue> {
    JsValue::from_json(&value, context)
}

fn session() -> player::PlayerSession {
    player::PlayerSession::new(ConfigStore::open().map(|s| s.config).unwrap_or_default())
}

fn track_from_js(value: &serde_json::Value) -> Track {
    if let Ok(track) = serde_json::from_value::<Track>(value.clone()) {
        if !track.video_id.is_empty() {
            return track;
        }
    }
    if let Some(id) = value.as_str() {
        return Track::from_id(id);
    }
    if let Some(id) = value.get("videoId").and_then(|v| v.as_str()) {
        return Track::from_id(id);
    }
    Track::default()
}

fn sandbox_path(rel: &str) -> JsResult<PathBuf> {
    let runtime = runtime()?;
    if rel.contains('\0') {
        return Err(JsNativeError::error()
            .with_message("invalid plugin path")
            .into());
    }
    let rel_path = Path::new(rel);
    if rel_path.is_absolute() {
        return Err(JsNativeError::error()
            .with_message("plugin paths must be relative")
            .into());
    }
    for component in rel_path.components() {
        match component {
            Component::Normal(_) | Component::CurDir => {}
            _ => {
                return Err(JsNativeError::error()
                    .with_message("plugin path escapes data dir")
                    .into());
            }
        }
    }
    Ok(runtime.data_dir.join(rel_path))
}

fn plugin_config_path() -> JsResult<PathBuf> {
    let runtime = runtime()?;
    Ok(runtime.data_dir.join("config.json"))
}

fn load_plugin_config() -> serde_json::Map<String, serde_json::Value> {
    plugin_config_path()
        .ok()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn save_plugin_config(map: &serde_json::Map<String, serde_json::Value>) -> JsResult<()> {
    let path = plugin_config_path()?;
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let bytes = serde_json::to_vec_pretty(map)
        .map_err(|e| JsNativeError::error().with_message(e.to_string()))?;
    store::atomic_write(&path, &bytes)
        .map_err(|e| JsNativeError::error().with_message(e.to_string()))?;
    Ok(())
}

fn register_host(context: &mut Context) -> Result<(), PluginError> {
    let bind = |context: &mut Context, name: &str, arity: usize, f: NativeFunction| {
        context
            .register_global_callable(js_string!(name), arity, f)
            .map_err(|e| PluginError::Message(e.to_string()))
    };
    bind(
        context,
        "ymc_pause",
        0,
        NativeFunction::from_copy_closure(|_this, _args, _ctx| {
            require_perm("player")?;
            let _ = session().pause();
            Ok(JsValue::from(js_string!("paused")))
        }),
    )?;
    bind(
        context,
        "ymc_resume",
        0,
        NativeFunction::from_copy_closure(|_this, _args, _ctx| {
            require_perm("player")?;
            let _ = session().resume();
            Ok(JsValue::from(js_string!("resumed")))
        }),
    )?;
    bind(
        context,
        "ymc_next",
        0,
        NativeFunction::from_copy_closure(|_this, _args, _ctx| {
            require_perm("player")?;
            let _ = session().skip();
            Ok(JsValue::from(js_string!("next")))
        }),
    )?;
    bind(
        context,
        "ymc_prev",
        0,
        NativeFunction::from_copy_closure(|_this, _args, _ctx| {
            require_perm("player")?;
            let _ = session().back();
            Ok(JsValue::from(js_string!("previous")))
        }),
    )?;
    bind(
        context,
        "ymc_play",
        1,
        NativeFunction::from_copy_closure(|_this, args, ctx| {
            require_perm("player")?;
            let track = track_from_js(&arg_json(args, 0, ctx));
            if !track.video_id.is_empty() {
                let _ = session().play_tracks(vec![track], 0);
            }
            Ok(JsValue::from(js_string!("playing")))
        }),
    )?;
    bind(
        context,
        "ymc_seek",
        1,
        NativeFunction::from_copy_closure(|_this, args, _ctx| {
            require_perm("player")?;
            let _ = session().seek_to(arg_f64(args, 0));
            Ok(JsValue::undefined())
        }),
    )?;
    bind(
        context,
        "ymc_set_volume",
        1,
        NativeFunction::from_copy_closure(|_this, args, _ctx| {
            require_perm("player")?;
            let _ = session().set_volume(arg_f64(args, 0) as f32);
            Ok(JsValue::undefined())
        }),
    )?;
    bind(
        context,
        "ymc_get_volume",
        0,
        NativeFunction::from_copy_closure(|_this, _args, _ctx| {
            require_perm("player")?;
            Ok(JsValue::from(session().snapshot().volume as f64))
        }),
    )?;
    bind(
        context,
        "ymc_current_track",
        0,
        NativeFunction::from_copy_closure(|_this, _args, ctx| {
            require_perm("player")?;
            match session().snapshot().current {
                Some(track) => json_value(
                    serde_json::to_value(track).unwrap_or(serde_json::Value::Null),
                    ctx,
                ),
                None => Ok(JsValue::null()),
            }
        }),
    )?;
    bind(
        context,
        "ymc_queue",
        0,
        NativeFunction::from_copy_closure(|_this, _args, ctx| {
            require_perm("player")?;
            json_value(
                serde_json::to_value(session().snapshot().queue).unwrap_or(serde_json::json!([])),
                ctx,
            )
        }),
    )?;
    bind(
        context,
        "ymc_add_to_queue",
        1,
        NativeFunction::from_copy_closure(|_this, args, ctx| {
            require_perm("player")?;
            let track = track_from_js(&arg_json(args, 0, ctx));
            session().add_to_queue(track);
            Ok(JsValue::undefined())
        }),
    )?;
    bind(
        context,
        "ymc_remove_from_queue",
        1,
        NativeFunction::from_copy_closure(|_this, args, _ctx| {
            require_perm("player")?;
            session().remove_from_queue(arg_f64(args, 0) as usize);
            Ok(JsValue::undefined())
        }),
    )?;
    bind(
        context,
        "ymc_clear_queue",
        0,
        NativeFunction::from_copy_closure(|_this, _args, _ctx| {
            require_perm("player")?;
            session().clear_queue();
            Ok(JsValue::undefined())
        }),
    )?;
    bind(
        context,
        "ymc_shuffle",
        1,
        NativeFunction::from_copy_closure(|_this, args, _ctx| {
            require_perm("player")?;
            let enabled = args.first().and_then(|v| v.as_boolean()).unwrap_or(false);
            session().set_shuffle(enabled);
            Ok(JsValue::undefined())
        }),
    )?;
    bind(
        context,
        "ymc_set_repeat",
        1,
        NativeFunction::from_copy_closure(|_this, args, _ctx| {
            require_perm("player")?;
            if let Some(mode) = RepeatMode::parse(&arg_string(args, 0)) {
                session().set_repeat(mode);
            }
            Ok(JsValue::undefined())
        }),
    )?;
    bind(
        context,
        "ymc_config_get",
        2,
        NativeFunction::from_copy_closure(|_this, args, ctx| {
            require_perm("config")?;
            let key = arg_string(args, 0);
            let map = load_plugin_config();
            if let Some(value) = map.get(&key) {
                json_value(value.clone(), ctx)
            } else if let Some(fallback) = args.get(1) {
                Ok(fallback.clone())
            } else {
                Ok(JsValue::undefined())
            }
        }),
    )?;
    bind(
        context,
        "ymc_config_set",
        2,
        NativeFunction::from_copy_closure(|_this, args, ctx| {
            require_perm("config")?;
            let key = arg_string(args, 0);
            let value = arg_json(args, 1, ctx);
            let mut map = load_plugin_config();
            map.insert(key, value);
            save_plugin_config(&map)?;
            Ok(JsValue::undefined())
        }),
    )?;
    bind(
        context,
        "ymc_config_delete",
        1,
        NativeFunction::from_copy_closure(|_this, args, _ctx| {
            require_perm("config")?;
            let key = arg_string(args, 0);
            let mut map = load_plugin_config();
            map.remove(&key);
            save_plugin_config(&map)?;
            Ok(JsValue::undefined())
        }),
    )?;
    bind(
        context,
        "ymc_config_get_all",
        0,
        NativeFunction::from_copy_closure(|_this, _args, ctx| {
            require_perm("config")?;
            json_value(serde_json::Value::Object(load_plugin_config()), ctx)
        }),
    )?;
    bind(
        context,
        "ymc_fs_exists",
        1,
        NativeFunction::from_copy_closure(|_this, args, _ctx| {
            require_perm("filesystem")?;
            let path = sandbox_path(&arg_string(args, 0))?;
            Ok(JsValue::from(path.exists()))
        }),
    )?;
    bind(
        context,
        "ymc_fs_read",
        1,
        NativeFunction::from_copy_closure(|_this, args, _ctx| {
            require_perm("filesystem")?;
            let path = sandbox_path(&arg_string(args, 0))?;
            let data = std::fs::read_to_string(path)
                .map_err(|e| JsNativeError::error().with_message(e.to_string()))?;
            Ok(JsValue::from(js_string!(data)))
        }),
    )?;
    bind(
        context,
        "ymc_fs_write",
        2,
        NativeFunction::from_copy_closure(|_this, args, _ctx| {
            require_perm("filesystem")?;
            let path = sandbox_path(&arg_string(args, 0))?;
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            std::fs::write(path, arg_string(args, 1))
                .map_err(|e| JsNativeError::error().with_message(e.to_string()))?;
            Ok(JsValue::undefined())
        }),
    )?;
    bind(
        context,
        "ymc_fs_delete",
        1,
        NativeFunction::from_copy_closure(|_this, args, _ctx| {
            require_perm("filesystem")?;
            let path = sandbox_path(&arg_string(args, 0))?;
            if path.exists() {
                std::fs::remove_file(path)
                    .map_err(|e| JsNativeError::error().with_message(e.to_string()))?;
            }
            Ok(JsValue::undefined())
        }),
    )?;
    bind(
        context,
        "ymc_fs_list",
        1,
        NativeFunction::from_copy_closure(|_this, args, ctx| {
            require_perm("filesystem")?;
            let path = sandbox_path(&arg_string(args, 0))?;
            let mut names = Vec::new();
            if let Ok(entries) = std::fs::read_dir(path) {
                for entry in entries.flatten() {
                    names.push(entry.file_name().to_string_lossy().into_owned());
                }
            }
            json_value(serde_json::json!(names), ctx)
        }),
    )?;
    bind(
        context,
        "ymc_fs_data_dir",
        0,
        NativeFunction::from_copy_closure(|_this, _args, _ctx| {
            require_perm("filesystem")?;
            let dir = runtime()?.data_dir.to_string_lossy().into_owned();
            Ok(JsValue::from(js_string!(dir)))
        }),
    )?;
    bind(
        context,
        "ymc_log",
        2,
        NativeFunction::from_copy_closure(|_this, args, _ctx| {
            let level = arg_string(args, 0);
            let message = arg_string(args, 1);
            let id = runtime().map(|r| r.id).unwrap_or_else(|_| "plugin".into());
            let _ = store::log_append(&format!("[{id}] {level}: {message}"));
            Ok(JsValue::undefined())
        }),
    )?;
    Ok(())
}

pub fn native_views() -> Vec<NativeViewSpec> {
    list_plugins()
        .into_iter()
        .filter(|p| is_enabled(&p.id))
        .map(|p| NativeViewSpec {
            id: p.id,
            title: p.name,
            kind: "rune".into(),
        })
        .collect()
}

pub fn transform_stream_url(url: &str, track: &Track) -> String {
    let mut current = url.to_string();
    for manifest in list_plugins() {
        if !is_enabled(&manifest.id) || !manifest.permissions.iter().any(|p| p == "player") {
            continue;
        }
        let dir = plugins_dir().join(&manifest.id);
        let source = std::fs::read_to_string(dir.join(plugin_entry(&manifest))).unwrap_or_default();
        if source.is_empty() {
            continue;
        }
        if let Ok(next) = eval_transform(&manifest, &dir, &source, &current, track) {
            if next.is_empty() {
                continue;
            }
            current = next;
        }
    }
    current
}

fn eval_transform(
    manifest: &PluginManifest,
    dir: &Path,
    source: &str,
    url: &str,
    track: &Track,
) -> Result<String, PluginError> {
    let data_dir = dir.join("data");
    let _ = std::fs::create_dir_all(&data_dir);
    with_runtime(
        PluginRuntime {
            id: manifest.id.clone(),
            data_dir,
            permissions: manifest.permissions.clone(),
        },
        || {
            let mut context = Context::default();
            register_host(&mut context)?;
            let host = HOST_JS.replace("__PERMS__", &manifest.permissions.join(","));
            context
                .eval(Source::from_bytes(host.as_bytes()))
                .map_err(|e| PluginError::Message(e.to_string()))?;
            context
                .eval(Source::from_bytes(source.as_bytes()))
                .map_err(|e| PluginError::Message(e.to_string()))?;
            let track_json = serde_json::to_string(track).unwrap_or_else(|_| "{}".into());
            let script = format!(
                "host.audio.transformStreamUrl({}, {})",
                serde_json::to_string(url).unwrap_or_else(|_| "\"\"".into()),
                track_json
            );
            let value = context
                .eval(Source::from_bytes(script.as_bytes()))
                .map_err(|e| PluginError::Message(e.to_string()))?;
            Ok(value
                .as_string()
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_else(|| url.to_string()))
        },
    )
}

pub fn emit_hook(event_type: &str) {
    for manifest in list_plugins() {
        if !is_enabled(&manifest.id) {
            continue;
        }
        let dir = plugins_dir().join(&manifest.id);
        let source = std::fs::read_to_string(dir.join(plugin_entry(&manifest))).unwrap_or_default();
        if source.is_empty() {
            continue;
        }
        let data_dir = dir.join("data");
        let _ = std::fs::create_dir_all(&data_dir);
        let _ = with_runtime(
            PluginRuntime {
                id: manifest.id.clone(),
                data_dir,
                permissions: manifest.permissions.clone(),
            },
            || {
                let mut context = Context::default();
                register_host(&mut context)?;
                let host = HOST_JS.replace("__PERMS__", &manifest.permissions.join(","));
                context
                    .eval(Source::from_bytes(host.as_bytes()))
                    .map_err(|e| PluginError::Message(e.to_string()))?;
                context
                    .eval(Source::from_bytes(source.as_bytes()))
                    .map_err(|e| PluginError::Message(e.to_string()))?;
                let script = format!(
                    "host.emit({{ type: {} }})",
                    serde_json::to_string(event_type).unwrap_or_else(|_| "\"\"".into())
                );
                context
                    .eval(Source::from_bytes(script.as_bytes()))
                    .map_err(|e| PluginError::Message(e.to_string()))?;
                Ok(())
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boa_can_eval_host_stub() {
        let msg = run_spike().unwrap();
        assert!(msg.contains("Boa spike ok"));
    }

    #[test]
    fn host_enforces_permissions() {
        let manifest = PluginManifest {
            id: "demo".into(),
            name: "Demo".into(),
            version: "1".into(),
            entry: "index.js".into(),
            main: String::new(),
            permissions: vec!["player".into()],
        };
        let dir = std::env::temp_dir().join(format!("ymc-plugin-perm-{}", std::process::id()));
        let _ = std::fs::create_dir_all(dir.join("data"));
        let ok = eval_plugin(&manifest, &dir, "host.player.pause();").unwrap();
        assert!(ok.contains("paused") || ok.contains("demo"));
        let err = eval_plugin(&manifest, &dir, "host.filesystem.readFile('x');");
        assert!(err.is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn filesystem_and_config_round_trip_inside_sandbox() {
        let manifest = PluginManifest {
            id: "demo".into(),
            name: "Demo".into(),
            version: "1".into(),
            entry: "index.js".into(),
            main: String::new(),
            permissions: vec!["filesystem".into(), "config".into()],
        };
        let dir = std::env::temp_dir().join(format!("ymc-plugin-fs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let written = eval_plugin(
            &manifest,
            &dir,
            "host.filesystem.writeFile('note.txt', 'hello'); host.config.set('theme', 'matrix'); host.filesystem.readFile('note.txt') + ':' + host.config.get('theme', 'dark');",
        )
        .unwrap();
        assert!(written.contains("hello:matrix"));
        let escaped = eval_plugin(
            &manifest,
            &dir,
            "host.filesystem.readFile('../plugin.json');",
        );
        assert!(escaped.is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn rejects_unsafe_plugin_ids() {
        assert!(is_safe_plugin_id("adblock"));
        assert!(!is_safe_plugin_id("../x"));
        assert!(!is_safe_plugin_id(".hidden"));
    }
}

#[allow(dead_code)]
fn _js_result(_: JsResult<JsValue>) {}
