use clap::{CommandFactory, Parser, Subcommand};
use clap_complete::{Shell, generate};
use player::PlayerSession;
use std::io::{self, Read, Write};
use std::path::Path;
use store::{
    AuthStore, ConfigStore, DownloadsIndex, FavoritesStore, HistoryStore, PlayerStateStore,
    SnapshotStore,
};
use ymc_core::parse::{parse_play_target_line, parse_playlist_id};
use ymc_core::queue::{collect_queue_tracks, parse_queue_file, queue_to_m3u8};
use ymc_core::smart::{SmartRule, apply_smart_rule};
use ymc_core::stats::{compute_stats, recap_html, share_text};
use ymc_core::types::{RepeatMode, Track};
use ytmusic::{
    DownloadOptions, InnertubeApi, default_api, download_track, extract_browser_cookies,
    parse_cookies_file,
};

#[derive(Parser, Debug)]
#[command(name = "ymc", version = ymc_core::APP_VERSION, about = "YouTube Music CLI (Rust + Rune)")]
struct Cli {
    #[arg(short, long)]
    volume: Option<f32>,
    #[arg(short = 's', long)]
    shuffle: bool,
    #[arg(short = 'r', long)]
    repeat: Option<String>,
    #[arg(short = 't', long)]
    theme: Option<String>,
    #[arg(long)]
    web: bool,
    #[arg(long)]
    web_only: bool,
    #[arg(long)]
    web_auth: Option<String>,
    #[arg(long)]
    host: Option<String>,
    #[arg(long)]
    port: Option<u16>,
    #[arg(long)]
    stdin: bool,
    #[arg(short = 'c', long)]
    r#continue: bool,
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand, Debug)]
enum Commands {
    Play {
        target: Option<String>,
    },
    Search {
        query: Vec<String>,
    },
    Playlist {
        id: Option<String>,
        #[arg(long)]
        name: Option<String>,
    },
    Suggestions,
    Radio {
        id: String,
    },
    Discover,
    Stations {
        query: Option<String>,
    },
    Live,
    Trending,
    Library,
    Lyrics,
    Pause,
    Resume,
    Skip,
    Back,
    Sleep {
        minutes: u64,
    },
    Chat {
        prompt: Vec<String>,
    },
    Queue {
        #[command(subcommand)]
        action: QueueCmd,
    },
    Login {
        #[arg(long)]
        cookies_file: Option<String>,
        #[arg(long)]
        cookies_from_browser: Option<String>,
    },
    Logout,
    Whoami,
    Download {
        target: Option<String>,
        #[arg(long)]
        stdin: bool,
    },
    Stats {
        #[arg(long)]
        share: bool,
        #[arg(long)]
        export: Option<String>,
    },
    Recap {
        #[arg(long)]
        year: Option<i32>,
        #[arg(long)]
        all: bool,
        #[arg(long)]
        no_open: bool,
    },
    Sync {
        target: Option<String>,
        query: Option<String>,
        #[arg(long)]
        on_conflict: Option<String>,
        #[arg(long)]
        name: Option<String>,
    },
    Import {
        source: Option<String>,
        url: Option<String>,
        #[arg(long)]
        name: Option<String>,
    },
    SmartPlaylist {
        #[command(subcommand)]
        action: Option<SmartCmd>,
    },
    Config {
        #[command(subcommand)]
        action: ConfigCmd,
    },
    Logs {
        #[arg(long)]
        open: bool,
        #[arg(long)]
        get_path: bool,
        #[arg(long)]
        set_path: Option<String>,
    },
    Completions {
        shell: Shell,
    },
    Update {
        version: Option<String>,
        #[arg(long)]
        check: bool,
        #[arg(long)]
        dry_run: bool,
    },
    Plugins {
        #[command(subcommand)]
        action: Option<PluginCmd>,
    },
    Doctor,
}

#[derive(Subcommand, Debug)]
enum QueueCmd {
    Export {
        format: Option<String>,
        path: Option<String>,
    },
    Import {
        path: String,
    },
    Snapshot {
        #[command(subcommand)]
        action: SnapshotCmd,
    },
}

#[derive(Subcommand, Debug)]
enum SnapshotCmd {
    Save { name: String },
    List,
    Load { name: String },
}

#[derive(Subcommand, Debug)]
enum SmartCmd {
    List,
    Refresh {
        id: Option<String>,
        #[arg(long)]
        all: bool,
    },
}

#[derive(Subcommand, Debug)]
enum ConfigCmd {
    Doctor {
        #[arg(long)]
        fix: bool,
    },
    Backup {
        #[arg(long)]
        backup_list: bool,
        #[arg(long)]
        backup_restore: Option<String>,
        #[arg(long)]
        backup_clean: bool,
        #[arg(long, default_value_t = 5)]
        backup_keep: usize,
    },
}

#[derive(Subcommand, Debug)]
enum PluginCmd {
    List,
    Spike,
    Load { id: String },
    Install { source: String },
    Remove { id: String },
    Update { id: String },
    Enable { id: String },
    Disable { id: String },
}

/// Keep in sync with the [`Commands`] variants.
const HEADLESS_COMMANDS: &[&str] = &[
    "play",
    "search",
    "playlist",
    "suggestions",
    "radio",
    "discover",
    "stations",
    "live",
    "trending",
    "library",
    "lyrics",
    "sleep",
    "chat",
    "pause",
    "resume",
    "skip",
    "back",
    "queue",
    "login",
    "logout",
    "whoami",
    "download",
    "stats",
    "recap",
    "sync",
    "import",
    "smart-playlist",
    "config",
    "logs",
    "completions",
    "update",
    "plugins",
    "doctor",
    "help",
    "--help",
    "-h",
    "--version",
    "-V",
];

/// Headless when a known subcommand, help, or version appears after leading
/// global flags (and their values). Flags-only invocations (`ymc --volume 50`)
/// still launch the GUI. `--web-only` anywhere stays headless.
pub fn should_run_headless(args: &[String]) -> bool {
    first_dispatch_token(args).is_some_and(|token| HEADLESS_COMMANDS.contains(&token))
        || args.iter().any(|a| a == "--web-only")
}

fn first_dispatch_token(args: &[String]) -> Option<&str> {
    let mut i = 0;
    while i < args.len() {
        let token = args[i].as_str();
        if token == "--" {
            return None;
        }
        if HEADLESS_COMMANDS.contains(&token) {
            return Some(token);
        }
        match skip_global_flag(args, i) {
            Some(consumed) => i += consumed,
            None => return None,
        }
    }
    None
}

fn skip_global_flag(args: &[String], i: usize) -> Option<usize> {
    let token = args[i].as_str();
    if let Some(rest) = token.strip_prefix("--") {
        let (name, has_value) = match rest.split_once('=') {
            Some((name, _)) => (name, true),
            None => (rest, false),
        };
        return match name {
            "volume" | "repeat" | "theme" | "web-auth" | "host" | "port" => {
                Some(consume_flag_value(args, i, has_value))
            }
            "shuffle" | "web" | "web-only" | "stdin" | "continue" => Some(1),
            _ => None,
        };
    }
    let rest = token.strip_prefix('-').filter(|rest| !rest.is_empty())?;
    if rest == "h" || rest == "V" {
        return None;
    }
    if matches!(rest.chars().next(), Some('v' | 'r' | 't')) {
        return Some(consume_flag_value(args, i, rest.len() > 1));
    }
    if rest.chars().all(|c| c == 's' || c == 'c') {
        return Some(1);
    }
    None
}

fn consume_flag_value(args: &[String], i: usize, attached: bool) -> usize {
    if attached || i + 1 >= args.len() {
        1
    } else {
        2
    }
}

fn session() -> PlayerSession {
    let config = ConfigStore::open().map(|s| s.config).unwrap_or_default();
    PlayerSession::new(config)
}

fn print_tracks(tracks: &[Track]) {
    for (i, track) in tracks.iter().enumerate() {
        println!(
            "{:>2}. {} — {} [{}]",
            i + 1,
            track.title,
            track.artist_names(),
            track.video_id
        );
    }
}

pub fn run(args: &[String]) -> i32 {
    let cli =
        match Cli::try_parse_from(std::iter::once("ymc".to_string()).chain(args.iter().cloned())) {
            Ok(cli) => cli,
            Err(err) => {
                let _ = err.print();
                return if err.use_stderr() { 2 } else { 0 };
            }
        };

    if cli.web_only {
        let host = cli.host.unwrap_or_else(|| "0.0.0.0".into());
        let port = cli.port.unwrap_or(3000);
        return match web_server::serve_blocking_auth(&host, port, cli.web_auth.clone()) {
            Ok(()) => 0,
            Err(err) => {
                eprintln!("{err}");
                1
            }
        };
    }

    match cli.command {
        None => 0,
        Some(Commands::Play { ref target }) => {
            if let Some(theme) = &cli.theme {
                if let Ok(mut store) = ConfigStore::open() {
                    store.config.theme = theme.clone();
                    let _ = store.save();
                }
            }
            if cli.stdin {
                let mut raw = String::new();
                let _ = io::stdin().read_to_string(&mut raw);
                let ids = ymc_core::parse_play_targets_from_text(&raw);
                let tracks = ids.into_iter().map(Track::from_id).collect::<Vec<_>>();
                let player = session();
                apply_play_flags(&player, &cli);
                return match player.play_tracks(tracks, 0) {
                    Ok(()) => {
                        println!("Playing");
                        0
                    }
                    Err(err) => {
                        eprintln!("{err}");
                        1
                    }
                };
            }
            if cli.r#continue || target.is_none() {
                return match session().play_continue() {
                    Ok(()) => {
                        println!("Resumed");
                        0
                    }
                    Err(err) => {
                        eprintln!("{err}");
                        1
                    }
                };
            }
            let target = target.clone().unwrap();
            let api = default_api();
            let tracks = if let Some(id) = parse_play_target_line(&target) {
                vec![Track::from_id(id)]
            } else if let Some(id) = parse_playlist_id(&target) {
                match api.playlist(&id) {
                    Ok(pl) => pl.tracks,
                    Err(err) => {
                        eprintln!("{err}");
                        return 1;
                    }
                }
            } else {
                match api.search(&target) {
                    Ok(resp) => resp.songs().into_iter().take(1).collect(),
                    Err(err) => {
                        eprintln!("{err}");
                        return 1;
                    }
                }
            };
            let player = session();
            apply_play_flags(&player, &cli);
            match player.play_tracks(tracks, 0) {
                Ok(()) => {
                    if let Some(track) = player.snapshot().current {
                        let _ = HistoryStore::open().push(track.clone(), 500);
                        ytmusic::scrobble_track(
                            &track,
                            &ConfigStore::open()
                                .map(|s| s.config.extra)
                                .unwrap_or_default(),
                        );
                    }
                    let _ = store::log_append("play");
                    println!("Playing");
                    0
                }
                Err(err) => {
                    eprintln!("{err}");
                    1
                }
            }
        }
        Some(Commands::Search { query }) => {
            let q = query.join(" ");
            match default_api().search(&q) {
                Ok(resp) => {
                    print_tracks(&resp.songs());
                    0
                }
                Err(err) => {
                    eprintln!("{err}");
                    1
                }
            }
        }
        Some(Commands::Playlist { id, name }) => {
            if id.as_deref() == Some("list") || (id.is_none() && name.is_none()) {
                let config = ConfigStore::open().map(|s| s.config).unwrap_or_default();
                for (i, pl) in config.playlists.iter().enumerate() {
                    println!(
                        "{}. {} [{}] ({} tracks)",
                        i + 1,
                        pl.name,
                        pl.playlist_id,
                        pl.tracks.len()
                    );
                }
                return 0;
            }
            if let Some(name) = name {
                let config = ConfigStore::open().map(|s| s.config).unwrap_or_default();
                if let Some(pl) = config.playlists.iter().find(|p| p.name == name) {
                    let player = session();
                    return match player.play_tracks(pl.tracks.clone(), 0) {
                        Ok(()) => 0,
                        Err(err) => {
                            eprintln!("{err}");
                            1
                        }
                    };
                }
                eprintln!("No local playlist named {name}");
                return 1;
            }
            let id = id.unwrap();
            match default_api().playlist(&id) {
                Ok(pl) => {
                    let player = session();
                    match player.play_tracks(pl.tracks, 0) {
                        Ok(()) => 0,
                        Err(err) => {
                            eprintln!("{err}");
                            1
                        }
                    }
                }
                Err(err) => {
                    eprintln!("{err}");
                    1
                }
            }
        }
        Some(Commands::Suggestions) => {
            let state = PlayerStateStore::open().load().unwrap_or_default();
            let Some(track) = state.current_track else {
                eprintln!("Nothing is playing");
                return 1;
            };
            match default_api().suggestions(&track.video_id) {
                Ok(tracks) => {
                    print_tracks(&tracks);
                    0
                }
                Err(err) => {
                    eprintln!("{err}");
                    1
                }
            }
        }
        Some(Commands::Discover) => {
            let entries = HistoryStore::open().load().unwrap_or_default();
            let Some(seed) = entries.first() else {
                eprintln!("No history yet for discovery");
                return 1;
            };
            match default_api().radio(&seed.track.video_id) {
                Ok(tracks) => match session().play_tracks(tracks, 0) {
                    Ok(()) => 0,
                    Err(err) => {
                        eprintln!("{err}");
                        1
                    }
                },
                Err(err) => {
                    eprintln!("{err}");
                    1
                }
            }
        }
        Some(Commands::Stations { query }) => {
            let stations = if let Some(query) = query {
                ytmusic::search_radio_browser(&query).unwrap_or_default()
            } else {
                ytmusic::builtin_radio_stations()
            };
            for station in stations {
                println!("{} — {}", station.name, station.stream_url);
            }
            0
        }
        Some(Commands::Live) => {
            for station in ytmusic::builtin_live_streams() {
                println!("{} — {}", station.name, station.stream_url);
            }
            0
        }
        Some(Commands::Trending) => {
            match InnertubeApi::new(AuthStore::open().cookie()).and_then(|api| api.get_trending()) {
                Ok(tracks) => {
                    print_tracks(&tracks);
                    0
                }
                Err(err) => {
                    eprintln!("{err}");
                    1
                }
            }
        }
        Some(Commands::Library) => {
            let Some(cookie) = AuthStore::open().cookie() else {
                eprintln!("Sign in first: ymc login --cookies-file cookies.txt");
                return 1;
            };
            match InnertubeApi::new(Some(cookie))
                .and_then(|api| Ok((api.liked_songs()?, api.library_playlists()?)))
            {
                Ok((liked, playlists)) => {
                    println!("Liked songs: {}", liked.len());
                    print_tracks(&liked.into_iter().take(20).collect::<Vec<_>>());
                    for pl in playlists {
                        println!("playlist {} [{}]", pl.name, pl.playlist_id);
                    }
                    0
                }
                Err(err) => {
                    eprintln!("{err}");
                    1
                }
            }
        }
        Some(Commands::Lyrics) => {
            let state = PlayerStateStore::open().load().unwrap_or_default();
            let Some(track) = state.current_track else {
                eprintln!("Nothing is playing");
                return 1;
            };
            match ytmusic::fetch_lyrics(&track.title, &track.artist_names(), track.duration) {
                Ok(lyrics) => {
                    if let Some(lines) = lyrics.synced {
                        for line in lines {
                            println!("{}", ymc_core::lyrics::format_lyric_line(&line, true));
                        }
                    } else if let Some(plain) = lyrics.plain {
                        println!("{plain}");
                    } else {
                        println!("No lyrics found");
                    }
                    0
                }
                Err(err) => {
                    eprintln!("{err}");
                    1
                }
            }
        }
        Some(Commands::Sleep { minutes }) => {
            let _ = store::sleep_arm_minutes(minutes);
            println!("Sleep timer armed for {minutes} minute(s)");
            0
        }
        Some(Commands::Chat { prompt }) => match ytmusic::llm_chat(&prompt.join(" ")) {
            Ok(reply) => {
                println!("{reply}");
                0
            }
            Err(err) => {
                eprintln!("{err}");
                1
            }
        },
        Some(Commands::Radio { id }) => {
            let video = parse_play_target_line(&id).unwrap_or(id);
            match default_api().radio(&video) {
                Ok(tracks) => match session().play_tracks(tracks, 0) {
                    Ok(()) => 0,
                    Err(err) => {
                        eprintln!("{err}");
                        1
                    }
                },
                Err(err) => {
                    eprintln!("{err}");
                    1
                }
            }
        }
        Some(Commands::Pause) => {
            plugins::emit_hook("pause");
            cmd_player(|p| p.pause())
        }
        Some(Commands::Resume) => {
            plugins::emit_hook("resume");
            cmd_player(|p| p.resume())
        }
        Some(Commands::Skip) => {
            plugins::emit_hook("next");
            cmd_player(|p| p.skip())
        }
        Some(Commands::Back) => {
            plugins::emit_hook("previous");
            cmd_player(|p| p.back())
        }
        Some(Commands::Queue { action }) => queue_cmd(action),
        Some(Commands::Login {
            cookies_file,
            cookies_from_browser,
        }) => login(cookies_file, cookies_from_browser),
        Some(Commands::Logout) => match AuthStore::open().logout() {
            Ok(()) => {
                println!("Signed out");
                0
            }
            Err(err) => {
                eprintln!("{err}");
                1
            }
        },
        Some(Commands::Whoami) => {
            let store = AuthStore::open();
            let Some(creds) = store.load().ok().flatten() else {
                println!("Not signed in. Run `ymc login --cookies-file cookies.txt`.");
                return 0;
            };
            if creds.cookie.is_none() {
                println!("Not signed in. Run `ymc login --cookies-file cookies.txt`.");
                return 0;
            }
            let name = creds.display_name.clone().or_else(|| {
                InnertubeApi::new(creds.cookie.clone())
                    .ok()
                    .and_then(|api| api.display_name().ok().flatten())
            });
            println!(
                "Account: {}",
                name.unwrap_or_else(|| "YouTube account".into())
            );
            println!("Signed in: {}", creds.signed_in_at);
            0
        }
        Some(Commands::Download { target, stdin }) => {
            download_cmd(target, download_wants_stdin(cli.stdin, stdin))
        }
        Some(Commands::Stats { share, export }) => {
            let entries = HistoryStore::open().load().unwrap_or_default();
            let text = share_text(&compute_stats(&entries));
            print!("{text}");
            if let Some(path) = export {
                if let Err(err) = std::fs::write(&path, &text) {
                    eprintln!("{err}");
                    return 1;
                }
            }
            if share {
                if copy_to_clipboard(&text) {
                    println!("Copied share card to clipboard");
                } else {
                    println!("Clipboard unavailable — use --export to write a file");
                }
            }
            0
        }
        Some(Commands::Recap { year, all, no_open }) => {
            let entries = HistoryStore::open().load().unwrap_or_default();
            let year = if all {
                0
            } else {
                year.unwrap_or_else(ymc_core::timestamps::current_utc_year)
            };
            let html = recap_html(&compute_stats(&entries), year);
            let path = store::config_dir().join(if all {
                "recap-all.html".into()
            } else {
                format!("recap-{year}.html")
            });
            let _ = std::fs::create_dir_all(store::config_dir());
            if let Err(err) = std::fs::write(&path, html) {
                eprintln!("{err}");
                return 1;
            }
            println!("{}", path.display());
            if !no_open {
                let _ = open_path(&path);
            }
            0
        }
        Some(Commands::Sync {
            target,
            query,
            on_conflict,
            name,
        }) => sync_cmd(target, query, on_conflict, name),
        Some(Commands::Import { source, url, name }) => {
            let (source, url) = match (source, url) {
                (Some(source), Some(url)) if source == "youtube" || source == "spotify" => {
                    (source, url)
                }
                (Some(url), None) => ("youtube".into(), url),
                _ => {
                    eprintln!("Usage: ymc import <youtube|spotify> <url-or-id>");
                    return 1;
                }
            };
            match ytmusic::import_playlist(&source, &url, name.as_deref()) {
                Ok(pl) => {
                    let mut store = ConfigStore::open().unwrap();
                    store.config.playlists.push(pl);
                    let _ = store.save();
                    println!("Imported playlist");
                    0
                }
                Err(err) => {
                    eprintln!("{err}");
                    1
                }
            }
        }
        Some(Commands::SmartPlaylist { action }) => smart_cmd(action),
        Some(Commands::Config { action }) => config_cmd(action),
        Some(Commands::Logs {
            open,
            get_path,
            set_path,
        }) => logs_cmd(open, get_path, set_path),
        Some(Commands::Completions { shell }) => {
            generate(shell, &mut Cli::command(), "ymc", &mut io::stdout());
            0
        }
        Some(Commands::Update {
            version,
            check,
            dry_run,
        }) => update_cmd(version, check, dry_run),
        Some(Commands::Plugins { action }) => plugins_cmd(action),
        Some(Commands::Doctor) => doctor(),
    }
}

fn cmd_player(f: impl FnOnce(&PlayerSession) -> Result<(), player::PlayerError>) -> i32 {
    match f(&session()) {
        Ok(()) => 0,
        Err(err) => {
            eprintln!("{err}");
            1
        }
    }
}

fn queue_cmd(action: QueueCmd) -> i32 {
    let store = PlayerStateStore::open();
    let state = store.load().unwrap_or_default();
    match action {
        QueueCmd::Export { format, path } => {
            let tracks = collect_queue_tracks(
                &state.queue,
                state.queue_position,
                state.current_track.as_ref(),
            );
            let format = format.unwrap_or_else(|| "json".into());
            let body = if format == "m3u8" {
                queue_to_m3u8(&tracks)
            } else {
                serde_json::to_string_pretty(&serde_json::json!({ "tracks": tracks })).unwrap()
            };
            if let Some(path) = path {
                if let Err(err) = std::fs::write(path, body) {
                    eprintln!("{err}");
                    return 1;
                }
            } else {
                print!("{body}");
            }
            0
        }
        QueueCmd::Import { path } => {
            let raw = match std::fs::read_to_string(&path) {
                Ok(raw) => raw,
                Err(err) => {
                    eprintln!("{err}");
                    return 1;
                }
            };
            let tracks = parse_queue_file(&path, &raw);
            let mut state = state;
            state.queue = tracks;
            state.queue_position = 0;
            state.current_track = state.queue.first().cloned();
            if let Err(err) = store.save(&state) {
                eprintln!("{err}");
                return 1;
            }
            println!("Imported {} tracks", state.queue.len());
            0
        }
        QueueCmd::Snapshot { action } => {
            let snaps = SnapshotStore::open();
            match action {
                SnapshotCmd::Save { name } => {
                    let tracks = collect_queue_tracks(
                        &state.queue,
                        state.queue_position,
                        state.current_track.as_ref(),
                    );
                    match snaps.save(&name, tracks) {
                        Ok(_) => {
                            println!("Saved snapshot {name}");
                            0
                        }
                        Err(err) => {
                            eprintln!("{err}");
                            1
                        }
                    }
                }
                SnapshotCmd::List => {
                    for snap in snaps.list().unwrap_or_default() {
                        println!("{} ({} tracks)", snap.name, snap.tracks.len());
                    }
                    0
                }
                SnapshotCmd::Load { name } => match snaps.load_named(&name) {
                    Ok(Some(snap)) => {
                        let mut state = state;
                        state.queue = snap.tracks;
                        state.queue_position = 0;
                        let _ = store.save(&state);
                        println!("Loaded snapshot {name}");
                        0
                    }
                    Ok(None) => {
                        eprintln!("No snapshot named {name}");
                        1
                    }
                    Err(err) => {
                        eprintln!("{err}");
                        1
                    }
                },
            }
        }
    }
}

fn login(cookies_file: Option<String>, cookies_from_browser: Option<String>) -> i32 {
    if let Some(path) = cookies_file {
        match parse_cookies_file(&path) {
            Some(cookie) => match AuthStore::open().save_cookie(&cookie) {
                Ok(()) => {
                    println!("Signed in with cookies from file");
                    0
                }
                Err(err) => {
                    eprintln!("{err}");
                    1
                }
            },
            None => {
                eprintln!("Could not parse cookies from {path}");
                1
            }
        }
    } else if let Some(browser) = cookies_from_browser {
        match extract_browser_cookies(&browser) {
            Ok(cookie) => match AuthStore::open().save_cookie(&cookie) {
                Ok(()) => {
                    println!("Signed in with cookies from {browser}");
                    0
                }
                Err(err) => {
                    eprintln!("{err}");
                    1
                }
            },
            Err(err) => {
                eprintln!("{err}");
                1
            }
        }
    } else {
        eprintln!("Use: ymc login --cookies-file <path>");
        1
    }
}

fn apply_play_flags(player: &PlayerSession, cli: &Cli) {
    if let Some(volume) = cli.volume {
        let _ = player.set_volume(volume);
    }
    if cli.shuffle {
        player.set_shuffle(true);
    }
    if let Some(repeat) = cli.repeat.as_deref().and_then(RepeatMode::parse) {
        player.set_repeat(repeat);
    }
}

fn resolve_download_tracks(target: &str) -> Vec<Track> {
    if let Some(id) = parse_play_target_line(target) {
        return vec![Track::from_id(id)];
    }
    let config = ConfigStore::open().map(|s| s.config).unwrap_or_default();
    if let Some(pl) = config
        .playlists
        .iter()
        .find(|p| p.playlist_id == target || p.name == target)
    {
        return pl.tracks.clone();
    }
    if let Some(id) = parse_playlist_id(target) {
        if let Some(pl) = config.playlists.iter().find(|p| p.playlist_id == id) {
            return pl.tracks.clone();
        }
        if let Ok(pl) = default_api().playlist(&id) {
            return pl.tracks;
        }
    }
    vec![Track::from_id(target)]
}

fn download_wants_stdin(global: bool, local: bool) -> bool {
    global || local
}

fn download_cmd(target: Option<String>, stdin: bool) -> i32 {
    let config = ConfigStore::open().map(|s| s.config).unwrap_or_default();
    if !config.downloads_enabled.unwrap_or(false) {
        eprintln!("Downloads are disabled. Set downloadsEnabled in config.json, then retry.");
        return 1;
    }
    let dir = config.download_directory.clone().unwrap_or_else(|| {
        store::config_dir()
            .join("downloads")
            .to_string_lossy()
            .into()
    });
    let options = DownloadOptions {
        directory: dir.into(),
        format: config
            .download_format
            .clone()
            .unwrap_or_else(|| "mp3".into()),
        stream_quality: config.stream_quality.clone(),
        cookies_file: config.cookies_file.clone(),
        cookies_from_browser: config.cookies_from_browser.clone(),
    };
    let mut targets = Vec::new();
    if stdin {
        let mut raw = String::new();
        let _ = io::stdin().read_to_string(&mut raw);
        targets = ymc_core::parse_download_targets_from_text(&raw);
    } else if let Some(target) = target {
        targets.push(target);
    } else {
        eprintln!("Usage: ymc download <track-id|youtube-url|playlist-id> | ymc download --stdin");
        return 1;
    }
    let mut failed = 0;
    for target in targets {
        for track in resolve_download_tracks(&target) {
            match download_track(&track, &options) {
                Ok(path) => println!("Downloaded {}", path.display()),
                Err(err) => {
                    eprintln!("{err}");
                    failed += 1;
                }
            }
        }
    }
    if failed == 0 { 0 } else { 1 }
}

fn sync_cmd(
    target: Option<String>,
    query: Option<String>,
    on_conflict: Option<String>,
    name: Option<String>,
) -> i32 {
    if AuthStore::open().cookie().is_none() {
        eprintln!("You must be signed in to sync playlists.\nRun: ymc login --cookies-file <path>");
        return 1;
    }
    let store = match ConfigStore::open() {
        Ok(s) => s,
        Err(err) => {
            eprintln!("{err}");
            return 1;
        }
    };
    match target.as_deref() {
        None | Some("help") => {
            println!(
                "ymc sync list | ymc sync search <query> | ymc sync <playlist-id> | ymc sync push <id>"
            );
            0
        }
        Some("list") => {
            for (i, pl) in store.config.playlists.iter().enumerate() {
                println!(
                    "{}. {} [{}] syncedAt={}",
                    i + 1,
                    pl.name,
                    pl.playlist_id,
                    pl.synced_at.clone().unwrap_or_default()
                );
            }
            0
        }
        Some("search") => {
            let q = query.unwrap_or_default();
            if q.trim().is_empty() {
                eprintln!("Usage: ymc sync search <query>");
                return 1;
            }
            match ytmusic::search_playlists(&q) {
                Ok(playlists) => {
                    for pl in playlists {
                        println!(
                            "{} [{}] ({} tracks)",
                            pl.name,
                            pl.playlist_id,
                            pl.tracks.len()
                        );
                    }
                    0
                }
                Err(err) => {
                    eprintln!("{err}");
                    1
                }
            }
        }
        Some("push") => {
            let Some(id) = sync_push_target(query.clone(), name.clone()) else {
                eprintln!("Usage: ymc sync push <id> --on-conflict abort|remote|local");
                return 1;
            };
            let id = resolve_sync_id(&id, &store.config.playlists);
            match ytmusic::push_playlist(&id, on_conflict.as_deref().unwrap_or("abort")) {
                Ok(status) => {
                    println!("Push status: {status}");
                    0
                }
                Err(err) => {
                    eprintln!("{err}");
                    1
                }
            }
        }
        Some(id) => {
            let id = resolve_sync_id(id, &store.config.playlists);
            match ytmusic::pull_playlist(&id, name.as_deref()) {
                Ok(pl) => {
                    println!("Synced playlist {} ({} tracks)", pl.name, pl.tracks.len());
                    0
                }
                Err(err) => {
                    eprintln!("{err}");
                    1
                }
            }
        }
    }
}

fn sync_push_target(query: Option<String>, name: Option<String>) -> Option<String> {
    query
        .or(name)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn resolve_sync_id(arg: &str, playlists: &[ymc_core::types::Playlist]) -> String {
    if arg.chars().all(|c| c.is_ascii_digit()) {
        if let Ok(index) = arg.parse::<usize>() {
            if index >= 1 && index <= playlists.len() {
                return playlists[index - 1].playlist_id.clone();
            }
        }
    }
    parse_playlist_id(arg).unwrap_or_else(|| arg.to_string())
}

fn smart_cmd(action: Option<SmartCmd>) -> i32 {
    let entries = HistoryStore::open().load().unwrap_or_default();
    match action {
        None => {
            println!("ymc smart-playlist list | refresh [id] | refresh --all");
            0
        }
        Some(SmartCmd::List) => {
            for rule in smart_rules() {
                let tracks = apply_smart_rule(&entries, rule, None, 0);
                println!("{} ({} tracks)", rule.id(), tracks.len());
            }
            0
        }
        Some(SmartCmd::Refresh { id, all }) => {
            let rules: Vec<SmartRule> = if all || id.is_none() {
                smart_rules().to_vec()
            } else if let Some(raw) = id.as_deref().and_then(SmartRule::parse) {
                vec![raw]
            } else {
                eprintln!("Unknown smart playlist id");
                return 1;
            };
            let mut store = match ConfigStore::open() {
                Ok(s) => s,
                Err(err) => {
                    eprintln!("{err}");
                    return 1;
                }
            };
            for rule in rules {
                let tracks = apply_smart_rule(&entries, rule, None, 0);
                store
                    .config
                    .playlists
                    .retain(|p| p.playlist_id != rule.id());
                store.config.playlists.push(ymc_core::types::Playlist {
                    playlist_id: rule.id().into(),
                    name: rule.id().replace('_', " "),
                    tracks,
                    ..Default::default()
                });
            }
            let _ = store.save();
            println!("Refreshed smart playlists");
            0
        }
    }
}

fn smart_rules() -> [SmartRule; 4] {
    [
        SmartRule::TopTracks7d,
        SmartRule::TopTracksAll,
        SmartRule::Rediscover,
        SmartRule::TopArtistDeepDive,
    ]
}

fn config_cmd(action: ConfigCmd) -> i32 {
    match action {
        ConfigCmd::Doctor { fix } => doctor_config(fix),
        ConfigCmd::Backup {
            backup_list,
            backup_restore,
            backup_clean,
            backup_keep,
        } => {
            if backup_list {
                for path in store::list_backups() {
                    println!("{}", path.display());
                }
                return 0;
            }
            if let Some(name) = backup_restore {
                return match store::restore_backup(&name) {
                    Ok(path) => {
                        println!("Restored {}", path.display());
                        0
                    }
                    Err(err) => {
                        eprintln!("{err}");
                        1
                    }
                };
            }
            if backup_clean {
                return match store::clean_backups(backup_keep) {
                    Ok(removed) => {
                        println!("Removed {removed} backup(s)");
                        0
                    }
                    Err(err) => {
                        eprintln!("{err}");
                        1
                    }
                };
            }
            let path = store::config_file();
            match store::backup_rotate(&path, backup_keep.max(1)) {
                Ok(Some(bak)) => {
                    println!("Backup: {}", bak.display());
                    0
                }
                Ok(None) => {
                    println!("No config.json yet");
                    0
                }
                Err(err) => {
                    eprintln!("{err}");
                    1
                }
            }
        }
    }
}

fn plugins_cmd(action: Option<PluginCmd>) -> i32 {
    match action.unwrap_or(PluginCmd::List) {
        PluginCmd::List => {
            for plugin in plugins::list_plugins() {
                let enabled = if plugins::is_enabled(&plugin.id) {
                    "enabled"
                } else {
                    "disabled"
                };
                println!("{} {} [{}]", plugin.id, plugin.name, enabled);
            }
            0
        }
        PluginCmd::Spike => match plugins::run_spike() {
            Ok(msg) => {
                println!("{msg}");
                0
            }
            Err(err) => {
                eprintln!("{err}");
                1
            }
        },
        PluginCmd::Load { id } => match plugins::load_plugin(&id) {
            Ok(msg) => {
                println!("{msg}");
                0
            }
            Err(err) => {
                eprintln!("{err}");
                1
            }
        },
        PluginCmd::Install { source } => match plugins::install_plugin(&source) {
            Ok(id) => {
                println!("Installed {id}");
                0
            }
            Err(err) => {
                eprintln!("{err}");
                1
            }
        },
        PluginCmd::Remove { id } => match plugins::remove_plugin(&id) {
            Ok(()) => {
                println!("Removed {id}");
                0
            }
            Err(err) => {
                eprintln!("{err}");
                1
            }
        },
        PluginCmd::Update { id } => match plugins::update_plugin(&id) {
            Ok(id) => {
                println!("Updated {id}");
                0
            }
            Err(err) => {
                eprintln!("{err}");
                1
            }
        },
        PluginCmd::Enable { id } => match plugins::set_enabled(&id, true) {
            Ok(()) => {
                println!("Enabled {id}");
                0
            }
            Err(err) => {
                eprintln!("{err}");
                1
            }
        },
        PluginCmd::Disable { id } => match plugins::set_enabled(&id, false) {
            Ok(()) => {
                println!("Disabled {id}");
                0
            }
            Err(err) => {
                eprintln!("{err}");
                1
            }
        },
    }
}

fn logs_cmd(open: bool, get_path: bool, set_path: Option<String>) -> i32 {
    if let Some(path) = set_path {
        return match store::set_log_path(&path) {
            Ok(()) => {
                println!("Log path set to {path}");
                0
            }
            Err(err) => {
                eprintln!("{err}");
                1
            }
        };
    }
    let path = store::log_path();
    if get_path {
        println!("{}", path.display());
        return 0;
    }
    if open {
        return match open_path(&path) {
            Ok(()) => 0,
            Err(err) => {
                eprintln!("{err}");
                1
            }
        };
    }
    println!("{}", path.display());
    match store::log_tail(50) {
        Ok(text) if !text.is_empty() => println!("{text}"),
        _ => println!("No log lines yet"),
    }
    0
}

fn update_cmd(version: Option<String>, check: bool, dry_run: bool) -> i32 {
    println!("youtube-music-cli-rune {}", ymc_core::APP_VERSION);
    if let Some(version) = version {
        println!("Requested version: {version}");
    }
    let client = match reqwest_lite() {
        Some(client) => client,
        None => {
            println!("Update by rebuilding this checkout or installing a newer release.");
            return 0;
        }
    };
    match client
        .get("https://api.github.com/repos/involvex/youtube-music-cli/releases/latest")
        .header("User-Agent", "youtube-music-cli-rune")
        .send()
        .and_then(|r| r.json::<serde_json::Value>())
    {
        Ok(json) => {
            let latest = json
                .get("tag_name")
                .and_then(|v| v.as_str())
                .unwrap_or("unknown");
            println!("Latest upstream release: {latest}");
            if check || dry_run {
                println!("No files were changed.");
            } else {
                println!(
                    "Install the matching ymc binary from that release, or rebuild this checkout."
                );
            }
            0
        }
        Err(_) => {
            println!("Could not check GitHub releases. Rebuild this checkout to update.");
            0
        }
    }
}

fn reqwest_lite() -> Option<reqwest::blocking::Client> {
    reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(8))
        .build()
        .ok()
}

fn copy_to_clipboard(text: &str) -> bool {
    let mut child = if cfg!(windows) {
        std::process::Command::new("clip")
    } else if cfg!(target_os = "macos") {
        std::process::Command::new("pbcopy")
    } else {
        std::process::Command::new("xclip")
    };
    let Ok(mut spawned) = child.stdin(std::process::Stdio::piped()).spawn() else {
        return false;
    };
    if let Some(mut stdin) = spawned.stdin.take() {
        if stdin.write_all(text.as_bytes()).is_err() {
            return false;
        }
    }
    spawned.wait().map(|s| s.success()).unwrap_or(false)
}

fn open_path(path: &Path) -> std::io::Result<()> {
    if cfg!(windows) {
        std::process::Command::new("cmd")
            .args(["/C", "start", "", &path.to_string_lossy()])
            .spawn()?;
    } else if cfg!(target_os = "macos") {
        std::process::Command::new("open").arg(path).spawn()?;
    } else {
        std::process::Command::new("xdg-open").arg(path).spawn()?;
    }
    Ok(())
}

fn doctor() -> i32 {
    doctor_config(false)
}

fn doctor_config(fix: bool) -> i32 {
    let mut ok = true;
    let config = ConfigStore::open().map(|s| s.config).unwrap_or_default();
    match player::resolve_mpv(&config) {
        Ok(resolved) => {
            let version_ok = std::process::Command::new(if resolved.via_cmd {
                "cmd"
            } else {
                resolved.path.as_os_str().to_str().unwrap_or("mpv")
            })
            .args(if resolved.via_cmd {
                vec![
                    "/C".to_string(),
                    resolved.path.to_string_lossy().into_owned(),
                    "--version".to_string(),
                ]
            } else {
                vec!["--version".to_string()]
            })
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
            if version_ok {
                println!("[ok] mpv -> {}", resolved.path.display());
            } else {
                println!(
                    "[warn] mpv -> {} ( --version failed)",
                    resolved.path.display()
                );
                ok = false;
            }
        }
        Err(err) => {
            println!("[missing] mpv ({err})");
            ok = false;
        }
    }
    let ytdlp_found = std::process::Command::new("yt-dlp")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
        || std::process::Command::new("yt-dlp.exe")
            .arg("--version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
    if ytdlp_found {
        println!("[ok] yt-dlp");
    } else {
        println!("[missing] yt-dlp");
        ok = false;
    }
    if fix {
        match store::repair_shared_timestamps() {
            Ok(paths) if paths.is_empty() => println!("[ok] timestamps already ISO-8601"),
            Ok(paths) => {
                for path in paths {
                    println!("[fixed] timestamps in {}", path.display());
                }
            }
            Err(err) => {
                println!("[error] timestamp repair: {err}");
                ok = false;
            }
        }
    } else if timestamps_need_repair() {
        println!("[warn] timestamps are not ISO-8601; run `ymc config doctor --fix`");
        ok = false;
    }
    if let Err(err) = std::fs::create_dir_all(store::config_dir()) {
        println!("[error] config dir: {err}");
        ok = false;
    } else {
        println!("config dir: {}", store::config_dir().display());
    }
    match ConfigStore::open() {
        Ok(mut store) => {
            let mut dirty = false;
            if store.config.volume < 0.0 || store.config.volume > 100.0 {
                println!("[error] volume {}", store.config.volume);
                if fix {
                    store.config.volume = 70.0;
                    dirty = true;
                } else {
                    ok = false;
                }
            }
            let valid_themes = [
                "dark",
                "light",
                "midnight",
                "matrix",
                "dracula",
                "nord",
                "solarized",
                "catppuccin",
                "custom",
            ];
            if !valid_themes.contains(&store.config.theme.as_str()) {
                println!("[error] theme {}", store.config.theme);
                if fix {
                    store.config.theme = "dark".into();
                    dirty = true;
                } else {
                    ok = false;
                }
            }
            if dirty {
                let _ = store.save();
                println!("[fixed] wrote config.json");
            } else {
                println!("[ok] config.json");
            }
        }
        Err(err) => {
            println!("[error] config.json: {err}");
            if fix {
                if let Ok(store) = ConfigStore::open_at(store::config_file()) {
                    let _ = store.save();
                    println!("[fixed] wrote default config.json");
                }
            } else {
                ok = false;
            }
        }
    }
    if AuthStore::open().cookie().is_some() {
        println!("[ok] cookie auth");
    } else {
        println!("[info] not signed in");
    }
    let _ = FavoritesStore::open();
    let downloads = DownloadsIndex::open().load().unwrap_or_default();
    println!("downloads indexed: {}", downloads.len());
    if ok { 0 } else { 1 }
}

fn timestamps_need_repair() -> bool {
    let path = store::history_file();
    let Ok(raw) = std::fs::read_to_string(path) else {
        return false;
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return false;
    };
    value
        .get("entries")
        .and_then(|e| e.as_array())
        .into_iter()
        .flatten()
        .any(|entry| match entry.get("playedAt") {
            Some(serde_json::Value::String(s)) => !(s.contains('T') && s.contains('-')),
            Some(serde_json::Value::Number(_)) => true,
            _ => false,
        })
}

#[cfg(test)]
mod tests {
    use super::should_run_headless;

    fn args(tokens: &[&str]) -> Vec<String> {
        tokens.iter().map(|token| (*token).to_string()).collect()
    }

    fn assert_headless(tokens: &[&str]) {
        assert!(
            should_run_headless(&args(tokens)),
            "expected headless: {tokens:?}"
        );
    }

    fn assert_gui(tokens: &[&str]) {
        assert!(
            !should_run_headless(&args(tokens)),
            "expected GUI: {tokens:?}"
        );
    }

    #[test]
    fn global_flags_before_subcommand_are_headless() {
        assert_headless(&["--volume", "50", "play", "x"]);
        assert_headless(&["--volume=50", "play", "x"]);
        assert_headless(&["-v", "50", "play", "x"]);
        assert_headless(&["-v50", "play", "x"]);
        assert_headless(&["-s", "play", "x"]);
        assert_headless(&["--shuffle", "--repeat", "all", "play", "x"]);
        assert_headless(&["-r", "all", "-t", "dark", "search", "q"]);
        assert_headless(&["--theme=dark", "doctor"]);
        assert_headless(&["-c", "play"]);
        assert_headless(&["--stdin", "play"]);
        assert_headless(&["--volume", "50", "--help"]);
        assert_headless(&["--web", "play", "x"]);
        assert_headless(&["-sc", "play"]);
    }

    #[test]
    fn flags_only_and_value_traps_open_gui() {
        assert_gui(&[]);
        assert_gui(&["--volume", "50"]);
        assert_gui(&["--theme", "dark"]);
        assert_gui(&["--theme", "play"]);
        assert_gui(&["--web"]);
        assert_gui(&["--web", "--host", "0.0.0.0", "--port", "3000"]);
        assert_gui(&["--bogus", "play", "x"]);
        assert_gui(&["--", "play"]);
    }

    #[test]
    fn existing_headless_tokens_stay_headless() {
        assert_headless(&["play", "x"]);
        assert_headless(&["search", "q"]);
        assert_headless(&["--help"]);
        assert_headless(&["-h"]);
        assert_headless(&["--version"]);
        assert_headless(&["-V"]);
        assert_headless(&["--web-only"]);
        assert_headless(&["play", "--help"]);
    }

    #[test]
    fn download_honors_global_or_local_stdin() {
        assert!(super::download_wants_stdin(true, false));
        assert!(super::download_wants_stdin(false, true));
        assert!(!super::download_wants_stdin(false, false));
    }

    #[test]
    fn bare_sync_push_requires_an_id() {
        assert_eq!(super::sync_push_target(None, None), None);
        assert_eq!(
            super::sync_push_target(Some("1".into()), None).as_deref(),
            Some("1")
        );
        assert_eq!(
            super::sync_push_target(None, Some("Road trip".into())).as_deref(),
            Some("Road trip")
        );
    }

    #[test]
    fn recap_default_year_tracks_the_clock() {
        assert_eq!(ymc_core::timestamps::utc_year_from_millis(0), 1970);
        let ms = ymc_core::parse_timestamp_ms("2026-07-26T03:52:45.931Z").unwrap();
        assert_eq!(ymc_core::timestamps::utc_year_from_millis(ms), 2026);
        assert!(ymc_core::timestamps::current_utc_year() >= 2026);
    }
}
