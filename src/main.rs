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
    rune::run(youtube_music_cli_rune::desktop_spec());
}

fn flag_value(args: &[String], name: &str) -> Option<String> {
    args.windows(2)
        .find(|pair| pair[0] == name)
        .map(|pair| pair[1].clone())
}
