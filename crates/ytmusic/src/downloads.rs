use crate::MusicError;
use crate::album_art::fetch_album_art;
use lofty::config::WriteOptions;
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::picture::{MimeType, Picture, PictureType};
use lofty::probe::Probe;
use lofty::tag::{Accessor, Tag};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use ymc_core::parse::watch_url;
use ymc_core::types::Track;

#[derive(Debug, Clone)]
pub struct DownloadOptions {
    pub directory: PathBuf,
    pub format: String,
    pub stream_quality: Option<String>,
    pub cookies_file: Option<String>,
    pub cookies_from_browser: Option<String>,
}

pub fn download_track(track: &Track, options: &DownloadOptions) -> Result<PathBuf, MusicError> {
    std::fs::create_dir_all(&options.directory)?;
    let ext = match options.format.as_str() {
        "flac" => "flac",
        "ogg" | "m4a" => options.format.as_str(),
        _ => "mp3",
    };
    let filename = format!(
        "{} - {}.{}",
        sanitize(&track.artist_names()),
        sanitize(&track.title),
        ext
    );
    let dest = options.directory.join(filename);
    if dest.exists() {
        let _ = tag_file(&dest, track);
        let _ = store::DownloadsIndex::open().upsert(track.clone(), dest.to_string_lossy().into());
        return Ok(dest);
    }
    let mut args = vec![
        "--continue".to_string(),
        "--newline".to_string(),
        "--progress".to_string(),
        "-f".to_string(),
        ymc_core::ytdl_format_for_quality(options.stream_quality.as_deref()).to_string(),
        "-x".to_string(),
        "--audio-format".to_string(),
        ext.to_string(),
        "-o".to_string(),
        dest.with_extension("%(ext)s").to_string_lossy().into(),
        watch_url(&track.video_id),
    ];
    if let Some(file) = &options.cookies_file {
        args.push("--cookies".into());
        args.push(file.clone());
    } else if let Some(browser) = &options.cookies_from_browser {
        args.push("--cookies-from-browser".into());
        args.push(browser.clone());
    }
    run_ytdlp(&args, |percent| {
        println!("  {percent:.1}% {}", track.title);
    })?;
    let written = if dest.exists() {
        dest.clone()
    } else {
        dest.with_extension(ext)
    };
    let _ = tag_file(&written, track);
    let _ = store::DownloadsIndex::open().upsert(track.clone(), written.to_string_lossy().into());
    Ok(written)
}

fn tag_file(path: &Path, track: &Track) -> Result<(), MusicError> {
    if !path.exists() {
        return Ok(());
    }
    let mut tagged = Probe::open(path)
        .map_err(|e| MusicError::Message(e.to_string()))?
        .read()
        .map_err(|e| MusicError::Message(e.to_string()))?;
    if tagged.primary_tag().is_none() {
        tagged.insert_tag(Tag::new(tagged.primary_tag_type()));
    }
    if let Some(tag) = tagged.primary_tag_mut() {
        tag.set_title(track.title.clone());
        let artist = track.artist_names();
        if !artist.is_empty() {
            tag.set_artist(artist);
        }
        if let Some(album) = &track.album {
            tag.set_album(album.name.clone());
        }
        if let Ok(bytes) = fetch_album_art(&track.video_id, track.thumbnail.as_deref()) {
            let picture = Picture::unchecked(bytes)
                .pic_type(PictureType::CoverFront)
                .mime_type(MimeType::Jpeg)
                .build();
            tag.push_picture(picture);
        }
    }
    tagged
        .save_to_path(path, WriteOptions::default())
        .map_err(|e| MusicError::Message(e.to_string()))?;
    Ok(())
}

pub fn parse_ytdlp_progress(line: &str) -> Option<f32> {
    let trimmed = line.trim();
    let rest = trimmed.strip_prefix("[download]")?.trim();
    let percent = rest.split('%').next()?.trim();
    percent.parse().ok()
}

fn run_ytdlp(args: &[String], mut on_progress: impl FnMut(f32)) -> Result<(), MusicError> {
    let bin = if cfg!(windows) {
        "yt-dlp.exe"
    } else {
        "yt-dlp"
    };
    let mut child = Command::new(bin)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .or_else(|_| {
            Command::new("yt-dlp")
                .args(args)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
        })?;
    if let Some(stderr) = child.stderr.take() {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            if let Some(percent) = parse_ytdlp_progress(&line) {
                on_progress(percent);
            }
        }
    }
    let status = child.wait()?;
    if !status.success() {
        let mut err = String::new();
        if let Some(mut stdout) = child.stdout.take() {
            let _ = std::io::Read::read_to_string(&mut stdout, &mut err);
        }
        return Err(MusicError::Message(if err.is_empty() {
            "yt-dlp download failed".into()
        } else {
            err
        }));
    }
    Ok(())
}

fn sanitize(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            _ => c,
        })
        .collect();
    if cleaned.trim().is_empty() {
        "track".into()
    } else {
        cleaned
    }
}

pub fn local_file_for(track: &Track, directory: &Path) -> Option<PathBuf> {
    for ext in ["mp3", "m4a", "flac", "ogg", "opus"] {
        let path = directory.join(format!(
            "{} - {}.{}",
            sanitize(&track.artist_names()),
            sanitize(&track.title),
            ext
        ));
        if path.exists() {
            return Some(path);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ytdlp_percent_lines() {
        assert_eq!(
            parse_ytdlp_progress("[download]  12.3% of 3.21MiB at 1.00MiB/s ETA 00:02"),
            Some(12.3)
        );
        assert_eq!(
            parse_ytdlp_progress("[download] 100% of 3.21MiB"),
            Some(100.0)
        );
        assert_eq!(
            parse_ytdlp_progress("[ExtractAudio] Destination: a.mp3"),
            None
        );
    }
}

pub fn file_url(path: &Path) -> String {
    let raw = path.to_string_lossy().replace('\\', "/");
    if raw.starts_with('/') {
        format!("file://{raw}")
    } else {
        format!("file:///{raw}")
    }
}
