#![forbid(unsafe_code)]

mod cli;

fn main() {
    player::set_url_transform(plugins::transform_stream_url);
    let args: Vec<String> = std::env::args().skip(1).collect();
    if cli::should_run_headless(&args) {
        std::process::exit(cli::run(&args));
    }
    if args.iter().any(|a| a == "--web") {
        let host = flag_value(&args, "--host").unwrap_or_else(|| "0.0.0.0".into());
        let port = flag_value(&args, "--port")
            .and_then(|v| v.parse().ok())
            .unwrap_or(3000);
        let token = flag_value(&args, "--web-auth");
        std::thread::spawn(move || {
            let _ = web_server::serve_blocking_auth(&host, port, token);
        });
    }
    rune::App::new(youtube_music_cli_rune::desktop_spec())
        .media_keys()
        .run();
}

fn flag_value(args: &[String], name: &str) -> Option<String> {
    let prefix = format!("{name}=");
    for (index, arg) in args.iter().enumerate() {
        if arg == name {
            return args.get(index + 1).cloned();
        }
        if let Some(value) = arg.strip_prefix(&prefix) {
            return Some(value.to_string());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::flag_value;

    #[test]
    fn flag_value_accepts_space_and_equals_forms() {
        let spaced = vec!["--web".into(), "--web-auth".into(), "secret".into()];
        assert_eq!(flag_value(&spaced, "--web-auth").as_deref(), Some("secret"));
        let equals = vec!["--web".into(), "--web-auth=secret".into()];
        assert_eq!(flag_value(&equals, "--web-auth").as_deref(), Some("secret"));
    }
}
