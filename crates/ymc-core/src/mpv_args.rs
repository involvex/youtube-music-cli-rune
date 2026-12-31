#[derive(Debug, Clone, Default)]
pub struct MpvArgsOptions {
    pub volume: f32,
    pub speed: Option<f32>,
    pub gapless_playback: Option<bool>,
    pub crossfade_duration: Option<f32>,
    pub audio_normalization: Option<bool>,
    pub volume_fade_duration: Option<f32>,
    pub equalizer_preset: Option<String>,
    pub stream_quality: Option<String>,
    pub proxy: Option<String>,
    pub cookies_file: Option<String>,
    pub cookies_from_browser: Option<String>,
    pub subtitles_enabled: Option<bool>,
    pub mpv_extra_args: Option<String>,
}

pub fn clamp_playback_speed(value: Option<f32>) -> f32 {
    value.unwrap_or(1.0).clamp(0.25, 4.0)
}

pub fn canonical_equalizer_preset(preset: &str) -> &str {
    match preset {
        "bass" | "bass_boost" => "bass_boost",
        "treble" | "bright" => "bright",
        "vocal" => "vocal",
        "warm" => "warm",
        _ => "flat",
    }
}

fn eq_filters(preset: &str) -> &'static [&'static str] {
    match canonical_equalizer_preset(preset) {
        "bass_boost" => &["equalizer=f=60:width_type=o:width=2:g=5"],
        "vocal" => &["equalizer=f=2500:width_type=o:width=2:g=3"],
        "bright" => &[
            "equalizer=f=4000:width_type=o:width=2:g=3",
            "equalizer=f=8000:width_type=o:width=2:g=2",
        ],
        "warm" => &["equalizer=f=200:width_type=o:width=2:g=3"],
        _ => &[],
    }
}

pub fn ytdl_format_for_quality(quality: Option<&str>) -> &'static str {
    match quality.unwrap_or("high") {
        "low" => "bestaudio[abr<=64]/bestaudio/best",
        "medium" => "bestaudio[abr<=128]/bestaudio/best",
        _ => "bestaudio/best",
    }
}

pub fn parse_mpv_extra_args(input: Option<&str>) -> Vec<String> {
    let Some(raw) = input.map(str::trim).filter(|s| !s.is_empty()) else {
        return Vec::new();
    };
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    for ch in raw.chars() {
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            } else {
                current.push(ch);
            }
            continue;
        }
        if ch == '"' || ch == '\'' {
            quote = Some(ch);
            continue;
        }
        if ch.is_whitespace() {
            if !current.is_empty() {
                tokens.push(std::mem::take(&mut current));
            }
            continue;
        }
        current.push(ch);
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

fn is_denied(arg: &str) -> bool {
    let lower = arg.to_ascii_lowercase();
    lower == "--input-ipc-server"
        || lower.starts_with("--input-ipc-server=")
        || lower == "--idle"
        || lower == "--idle=no"
        || lower == "--no-idle"
        || lower == "--load-scripts"
        || lower == "--load-scripts=yes"
        || lower == "--load-scripts=all"
}

pub fn sanitize_mpv_extra_args(input: Option<&str>) -> (Vec<String>, Vec<String>) {
    let parsed = parse_mpv_extra_args(input);
    let mut args = Vec::new();
    let mut stripped = Vec::new();
    let mut i = 0;
    while i < parsed.len() {
        let arg = &parsed[i];
        let lower = arg.to_ascii_lowercase();
        if is_denied(arg) {
            stripped.push(arg.clone());
            if (lower == "--input-ipc-server" || lower == "--idle")
                && i + 1 < parsed.len()
                && !parsed[i + 1].starts_with('-')
            {
                stripped.push(parsed[i + 1].clone());
                i += 1;
            }
            i += 1;
            continue;
        }
        args.push(arg.clone());
        i += 1;
    }
    (args, stripped)
}

pub fn build_mpv_args(ipc_path: &str, options: &MpvArgsOptions) -> Vec<String> {
    let gapless = options.gapless_playback.unwrap_or(true);
    let crossfade = options.crossfade_duration.unwrap_or(0.0).max(0.0);
    let fade = options.volume_fade_duration.unwrap_or(0.0).max(0.0);
    let eq = options.equalizer_preset.as_deref().unwrap_or("flat");
    let speed = clamp_playback_speed(options.speed);
    let mut filters = Vec::new();
    if options.audio_normalization.unwrap_or(false) {
        filters.push("dynaudnorm".to_string());
    }
    if fade > 0.0 {
        filters.push(format!("afade=t=in:st=0:d={fade}"));
    }
    for filter in eq_filters(eq) {
        filters.push((*filter).to_string());
    }

    let mut args = vec![
        "--no-video".into(),
        "--force-window=no".into(),
        "--no-terminal".into(),
        format!("--volume={}", options.volume),
        format!("--speed={speed}"),
        "--no-audio-display".into(),
        "--really-quiet".into(),
        "--msg-level=all=error".into(),
        format!("--input-ipc-server={ipc_path}"),
        "--cache=yes".into(),
        "--cache-secs=30".into(),
        "--network-timeout=10".into(),
        format!(
            "--gapless-audio={}",
            if crossfade > 0.0 || gapless {
                "yes"
            } else {
                "no"
            }
        ),
        "--load-scripts=no".into(),
        "--idle=yes".into(),
    ];
    if !filters.is_empty() {
        args.push(format!("--af={}", filters.join(",")));
    }
    args.push(format!(
        "--ytdl-format={}",
        ytdl_format_for_quality(options.stream_quality.as_deref())
    ));
    if let Some(proxy) = options.proxy.as_deref().filter(|p| !p.is_empty()) {
        args.push(format!("--http-proxy={proxy}"));
    }
    if let Some(file) = options.cookies_file.as_deref().filter(|p| !p.is_empty()) {
        args.push(format!("--ytdl-raw-options-append=cookies={file}"));
    } else if let Some(browser) = options
        .cookies_from_browser
        .as_deref()
        .filter(|p| !p.is_empty())
    {
        args.push(format!(
            "--ytdl-raw-options-append=cookies-from-browser={browser}"
        ));
    }
    if options.subtitles_enabled.unwrap_or(false) {
        args.push("--slang=en".into());
        args.push("--sub-scale=1.3".into());
    }
    let (extra, _) = sanitize_mpv_extra_args(options.mpv_extra_args.as_deref());
    args.extend(extra);
    args
}

pub fn is_valid_ipc_pipe_path(path: Option<&str>) -> bool {
    path.map(str::trim).is_some_and(|p| !p.is_empty())
}

pub fn normalize_ipc_pipe_path(path: &str) -> Result<String, String> {
    if !is_valid_ipc_pipe_path(Some(path)) {
        return Err("empty ipc path".into());
    }
    if cfg!(windows) {
        let normalized = path.replace('/', "\\");
        if let Some(rest) = normalized.strip_prefix(r"\\.\pipe\") {
            return Ok(format!(r"\\.\pipe\{rest}"));
        }
        if normalized.starts_with(r"\\.\pipe\") {
            return Ok(normalized);
        }
        Err(format!("not a pipe path: {path}"))
    } else {
        Ok(path.to_string())
    }
}

pub fn is_youtube_bot_check(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    lower.contains("sign in to confirm")
        || lower.contains("you're not a bot")
        || lower.contains("not a bot")
        || (lower.contains("confirm you") && lower.contains("bot"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const IPC: &str = "/tmp/mpv-test";

    #[test]
    fn gapless_off() {
        let args = build_mpv_args(
            IPC,
            &MpvArgsOptions {
                volume: 55.0,
                gapless_playback: Some(false),
                ..MpvArgsOptions::default()
            },
        );
        assert!(args.iter().any(|a| a == "--gapless-audio=no"));
        assert!(!args.iter().any(|a| a == "--gapless-audio=yes"));
    }

    #[test]
    fn normalization_and_fade_enable_gapless_for_crossfade() {
        let args = build_mpv_args(
            IPC,
            &MpvArgsOptions {
                volume: 55.0,
                crossfade_duration: Some(4.0),
                audio_normalization: Some(true),
                volume_fade_duration: Some(2.0),
                ..MpvArgsOptions::default()
            },
        );
        let filter = args.iter().find(|a| a.starts_with("--af=")).unwrap();
        assert!(!filter.contains("acrossfade"));
        assert!(filter.contains("dynaudnorm"));
        assert!(filter.contains("afade=t=in"));
        assert!(!filter.contains("afade=t=out"));
        assert!(args.iter().any(|a| a == "--gapless-audio=yes"));
    }

    #[test]
    fn idle_yes_and_ipc() {
        let args = build_mpv_args(
            IPC,
            &MpvArgsOptions {
                volume: 55.0,
                ..MpvArgsOptions::default()
            },
        );
        assert!(args.iter().any(|a| a == "--idle=yes"));
        assert!(args.iter().any(|a| a == "--input-ipc-server=/tmp/mpv-test"));
    }

    #[test]
    fn cookies_file_beats_browser() {
        let args = build_mpv_args(
            IPC,
            &MpvArgsOptions {
                volume: 55.0,
                cookies_file: Some("C:/cookies.txt".into()),
                cookies_from_browser: Some("chrome".into()),
                ..MpvArgsOptions::default()
            },
        );
        assert!(
            args.iter()
                .any(|a| a == "--ytdl-raw-options-append=cookies=C:/cookies.txt")
        );
        assert!(!args.iter().any(|a| a.contains("cookies-from-browser")));
    }

    #[test]
    fn cookies_from_browser() {
        let args = build_mpv_args(
            IPC,
            &MpvArgsOptions {
                volume: 55.0,
                cookies_from_browser: Some("edge".into()),
                ..MpvArgsOptions::default()
            },
        );
        assert!(
            args.iter()
                .any(|a| a == "--ytdl-raw-options-append=cookies-from-browser=edge")
        );
    }

    #[test]
    fn subtitles_use_slang() {
        let args = build_mpv_args(
            IPC,
            &MpvArgsOptions {
                volume: 55.0,
                subtitles_enabled: Some(true),
                ..MpvArgsOptions::default()
            },
        );
        assert!(args.iter().any(|a| a == "--slang=en"));
        assert!(args.iter().any(|a| a == "--sub-scale=1.3"));
    }

    #[test]
    fn invalid_ipc_paths() {
        assert!(!is_valid_ipc_pipe_path(None));
        assert!(!is_valid_ipc_pipe_path(Some("")));
        assert!(!is_valid_ipc_pipe_path(Some("   ")));
    }

    #[test]
    fn sanitizes_denied_extra_args() {
        let (args, stripped) = sanitize_mpv_extra_args(Some(
            "--idle=no --volume=10 --input-ipc-server \\\\.\\pipe\\x",
        ));
        assert!(args.iter().any(|a| a == "--volume=10"));
        assert!(stripped.iter().any(|a| a.contains("idle")));
    }

    #[test]
    fn bot_check_detection() {
        assert!(is_youtube_bot_check(
            "ERROR: Sign in to confirm you're not a bot"
        ));
    }

    #[test]
    fn equalizer_aliases_and_canonical_presets() {
        assert_eq!(canonical_equalizer_preset("bass"), "bass_boost");
        assert_eq!(canonical_equalizer_preset("treble"), "bright");
        assert_eq!(canonical_equalizer_preset("custom"), "flat");
        assert_eq!(canonical_equalizer_preset("vocal"), "vocal");
        let bass = build_mpv_args(
            IPC,
            &MpvArgsOptions {
                volume: 55.0,
                equalizer_preset: Some("bass".into()),
                ..MpvArgsOptions::default()
            },
        );
        let filter = bass.iter().find(|a| a.starts_with("--af=")).unwrap();
        assert!(filter.contains("equalizer=f=60"));
        let treble = build_mpv_args(
            IPC,
            &MpvArgsOptions {
                volume: 55.0,
                equalizer_preset: Some("treble".into()),
                ..MpvArgsOptions::default()
            },
        );
        let filter = treble.iter().find(|a| a.starts_with("--af=")).unwrap();
        assert!(filter.contains("equalizer=f=4000"));
    }

    #[test]
    fn stream_quality_maps_to_ytdl_format() {
        assert_eq!(
            ytdl_format_for_quality(Some("low")),
            "bestaudio[abr<=64]/bestaudio/best"
        );
        assert_eq!(
            ytdl_format_for_quality(Some("medium")),
            "bestaudio[abr<=128]/bestaudio/best"
        );
        assert_eq!(ytdl_format_for_quality(Some("high")), "bestaudio/best");
        assert_eq!(ytdl_format_for_quality(None), "bestaudio/best");
        let args = build_mpv_args(
            IPC,
            &MpvArgsOptions {
                volume: 55.0,
                stream_quality: Some("low".into()),
                ..MpvArgsOptions::default()
            },
        );
        assert!(
            args.iter()
                .any(|a| a == "--ytdl-format=bestaudio[abr<=64]/bestaudio/best")
        );
    }
}
