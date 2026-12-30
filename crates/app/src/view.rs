//! Hot-patchable shell. Prefer editing function bodies under `rune dev`.

use crate::session;
use crate::{
    export_stats, generate_recap, login_from_browser, login_from_file, logout, play_playlist,
    play_station, recompute_stats, run_doctor, save_settings, share_stats, start_chat,
    start_discover, start_download, start_home, start_radio_search, start_search, start_suggestions,
    start_youtube_radio, Nav, SearchFilter, State, StatsRange, LIST_PAGE, THEMES, TITLE,
};
use rune::{Cx, El, ScrollSpec, Spring, TextStyle, col, el, row, spacer, text};
use rune_kit::{Button, Kit, Slider, Switch, TextInput};
use ymc_core::karaoke::{build_word_spans, current_word_index};
use ymc_core::lyrics::current_line_index;
use ymc_core::stats::format_listening_time;
use ymc_core::types::{RadioStation, Track};

const TITLEBAR_H: f32 = 28.0;
const TOOLBAR_H: f32 = 44.0;
const SIDEBAR_W: f32 = 200.0;
const SIDEBAR_COLLAPSED_W: f32 = 52.0;
const TRANSPORT_H: f32 = 92.0;
const RADIUS: f32 = 6.0;
const SPRING: Spring = Spring::new(0.28, 0.0);

const FONT_UI: TextStyle = TextStyle::new(12.0, 440.0).lh(16.0);
const FONT_UI_SEMIBOLD: TextStyle = TextStyle::new(12.0, 600.0).lh(16.0);
const FONT_MD: TextStyle = TextStyle::new(14.0, 600.0).lh(19.0).tracking(-0.05);

fn titlebar_h() -> f32 {
    if cfg!(any(target_os = "macos", target_os = "windows")) {
        TITLEBAR_H
    } else {
        0.0
    }
}

fn nav_item(k: &Kit, label: &str, key: &str, selected: bool, index: usize, collapsed: bool) -> El {
    let bg = if selected {
        k.c.layer_01
    } else {
        k.c.bg_base.alpha(0.0)
    };
    let shown = if collapsed {
        label.chars().next().map(|c| c.to_string()).unwrap_or_default()
    } else {
        label.to_string()
    };
    row()
        .key(key)
        .w_full()
        .h(32.0)
        .px(10.0)
        .gap(8.0)
        .center_y()
        .radius(RADIUS)
        .fill(bg)
        .motion(SPRING)
        .on_press(move |s: &mut State| {
            s.nav = index;
            if index == Nav::Home as usize {
                start_home(s);
            }
        })
        .child(
            el().size(8.0, 8.0).radius(4.0).fill(if selected {
                k.c.bg_accent
            } else {
                k.c.border_base
            }),
        )
        .child(
            text(shown)
                .font(if selected { FONT_UI_SEMIBOLD } else { FONT_UI })
                .color(if selected {
                    k.c.text_base
                } else {
                    k.c.text_muted
                })
                .truncate(),
        )
}

fn tracks_for_prefix(s: &State, prefix: &str) -> Vec<Track> {
    match prefix {
        "fav" => s.favorites.clone(),
        "queue" => s.queue.clone(),
        "recent" => s.recent_tracks.clone(),
        "home" => s.trending_tracks.clone(),
        "dl" => s.download_tracks.clone(),
        "hist" => s.history_rows.iter().map(|(t, _)| t.clone()).collect(),
        "radioq" => s.radio_tracks.clone(),
        "stats" => s.stats.top_tracks.iter().map(|(t, _)| t.clone()).collect(),
        _ => s.results.clone(),
    }
}

fn format_time(seconds: f64) -> String {
    if !seconds.is_finite() || seconds < 0.0 {
        return "0:00".into();
    }
    let total = seconds as i64;
    format!("{}:{:02}", total / 60, total % 60)
}

fn row_thumb(s: &State, k: &Kit, track: &Track, key: String) -> El {
    if let Some(art) = s.row_art.get(&track.video_id) {
        el().key(key).w(36.0).h(36.0).radius(4.0).pixels(art)
    } else if s.art_for.as_deref() == Some(track.video_id.as_str()) {
        album_thumb(s, k, &key)
    } else {
        el()
            .key(key)
            .w(36.0)
            .h(36.0)
            .radius(4.0)
            .fill(k.c.layer_01)
            .center_y()
            .child(
                text(
                    track
                        .title
                        .chars()
                        .next()
                        .map(|c| c.to_string())
                        .unwrap_or_else(|| "♪".into()),
                )
                .font(FONT_UI_SEMIBOLD)
                .color(k.c.text_muted),
            )
    }
}

fn track_row(s: &State, k: &Kit, track: &Track, index: usize, key_prefix: &'static str) -> El {
    let title = track.title.clone();
    let artist = track.artist_names();
    let duration = track
        .duration
        .map(format_time)
        .unwrap_or_else(|| "—".into());
    let play_tracks_index = index;
    let active = s
        .current
        .as_ref()
        .is_some_and(|c| c.video_id == track.video_id);
    let favorited = s.favorite_ids.contains(&track.video_id);
    let fav_track = track.clone();
    let queue_track = track.clone();
    let next_track = track.clone();
    let radio_id = track.video_id.clone();
    let link = track.watch_url();
    let bg = if active {
        k.c.layer_01
    } else {
        k.c.bg_base.alpha(0.0)
    };
    row()
        .key(format!("{key_prefix}-{index}"))
        .w_full()
        .h(48.0)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(RADIUS)
        .fill(bg)
        .child(row_thumb(s, k, track, format!("{key_prefix}-art-{index}")))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .on_press(move |s: &mut State| {
                    let tracks = tracks_for_prefix(s, key_prefix);
                    if !tracks.is_empty() {
                        session::play_tracks(tracks, play_tracks_index);
                    }
                })
                .child(
                    text(if active && s.is_playing {
                        format!("▶ {title}")
                    } else {
                        title
                    })
                    .font(FONT_UI_SEMIBOLD)
                    .color(k.c.text_base)
                    .truncate(),
                )
                .child(text(artist).font(FONT_UI).color(k.c.text_muted).truncate()),
        )
        .child(text(duration).font(FONT_UI).color(k.c.text_muted))
        .child(
            Button::new(if favorited { "♥" } else { "♡" })
                .on_press(move |s: &mut State| {
                    session::toggle_favorite(&fav_track);
                    crate::refresh_library(s);
                })
                .build(k)
                .key(format!("{key_prefix}-{index}-fav")),
        )
        .child(
            Button::new("Queue")
                .on_press(move |_s: &mut State| session::add_to_queue(queue_track.clone()))
                .build(k)
                .key(format!("{key_prefix}-{index}-queue")),
        )
        .child(
            Button::new("Next")
                .on_press(move |_s: &mut State| session::insert_next(next_track.clone()))
                .build(k)
                .key(format!("{key_prefix}-{index}-next")),
        )
        .child(
            Button::new("Radio")
                .on_press(move |s: &mut State| start_youtube_radio(s, radio_id.clone()))
                .build(k)
                .key(format!("{key_prefix}-{index}-radio")),
        )
        .child(
            Button::new("Link")
                .on_press(move |s: &mut State| {
                    if session::copy_text(&link) {
                        s.status = "Copied link".into();
                    }
                })
                .build(k)
                .key(format!("{key_prefix}-{index}-link")),
        )
}

fn track_list(s: &State, k: &Kit, tracks: &[Track], prefix: &'static str, empty: &str) -> El {
    let mut list = col().gap(4.0);
    if tracks.is_empty() {
        let loading = match prefix {
            "hit" => s.search_job.is_pending(),
            "home" => s.home_job.is_pending(),
            "radioq" => s.radio_tracks_job.is_pending(),
            _ => false,
        };
        return list.child(
            text(if loading { "Loading…" } else { empty })
                .font(FONT_UI)
                .color(k.c.text_muted),
        );
    }
    let shown = tracks.len().min(s.list_limit);
    for (i, track) in tracks.iter().take(shown).enumerate() {
        list = list.child(track_row(s, k, track, i, prefix));
    }
    if tracks.len() > shown {
        list = list.child(
            Button::new(format!("Show more ({})", tracks.len() - shown))
                .on_press(|s: &mut State| s.list_limit += LIST_PAGE)
                .build(k)
                .key("list-more"),
        );
    }
    list
}

fn album_thumb(s: &State, k: &Kit, key: &str) -> El {
    if let Some(art) = &s.art {
        el().key(key).w(36.0).h(36.0).radius(4.0).pixels(art)
    } else if s.current.is_none() {
        if let Some(icon) = &s.app_icon {
            el().key(key).w(36.0).h(36.0).radius(4.0).pixels(icon)
        } else {
            el()
                .key(key)
                .w(36.0)
                .h(36.0)
                .radius(4.0)
                .pixels_placeholder(k)
        }
    } else {
        el()
            .key(key)
            .w(36.0)
            .h(36.0)
            .radius(4.0)
            .fill(k.c.layer_01)
            .center_y()
            .child(
                text(
                    s.current
                        .as_ref()
                        .and_then(|t| t.title.chars().next())
                        .map(|c| c.to_string())
                        .unwrap_or_else(|| "♪".into()),
                )
                .font(FONT_UI_SEMIBOLD)
                .color(k.c.text_muted),
            )
    }
}

trait ThumbExt {
    fn pixels_placeholder(self, k: &Kit) -> El;
}

impl ThumbExt for El {
    fn pixels_placeholder(self, k: &Kit) -> El {
        self.fill(k.c.layer_01).center_y().child(
            text("♪")
                .font(FONT_UI_SEMIBOLD)
                .color(k.c.text_muted),
        )
    }
}

fn chip(k: &Kit, label: &str, key: &str, selected: bool, on_press: impl Fn(&mut State) + 'static) -> El {
    Button::new(if selected {
        format!("[{label}]")
    } else {
        label.to_string()
    })
    .on_press(on_press)
    .build(k)
    .key(key)
}

fn settings_view(s: &State, k: &Kit) -> El {
    let mut themes = row().gap(6.0).flex_wrap();
    for theme in THEMES {
        let name = (*theme).to_string();
        let selected = s.theme == *theme;
        themes = themes.child(chip(
            k,
            theme,
            &format!("theme-{theme}"),
            selected,
            move |st: &mut State| {
                st.theme = name.clone();
                save_settings(st);
            },
        ));
    }
    let mut key_lines = col().gap(2.0).key("settings-keys");
    for (action, keys) in ymc_core::keybindings::default_keybindings() {
        let resolved = ymc_core::keybindings::resolve_keybinding(action, Some(&s.keybindings));
        key_lines = key_lines.child(
            text(format!("{action}: {}", resolved.join(", ")))
                .font(FONT_UI)
                .color(k.c.text_muted),
        );
        let _ = keys;
    }
    let mut backups = col().gap(4.0);
    if s.backups.is_empty() {
        backups = backups.child(text("No backups yet.").font(FONT_UI).color(k.c.text_muted));
    }
    for (i, name) in s.backups.iter().enumerate() {
        let restore = name.clone();
        backups = backups.child(
            row()
                .gap(8.0)
                .center_y()
                .child(text(name).font(FONT_UI).color(k.c.text_base).truncate())
                .child(
                    Button::new("Restore")
                        .on_press(move |st: &mut State| {
                            match store::restore_backup(&restore) {
                                Ok(_) => st.status = format!("Restored {restore}"),
                                Err(err) => st.status = err.to_string(),
                            }
                        })
                        .build(k)
                        .key(format!("backup-restore-{i}")),
                ),
        );
    }
    let mut plugin_list = col().gap(4.0);
    if s.plugins.is_empty() {
        plugin_list = plugin_list.child(text("No plugins installed.").font(FONT_UI).color(k.c.text_muted));
    }
    for (i, plugin) in s.plugins.iter().enumerate() {
        let id = plugin.id.clone();
        let enabled = plugin.enabled;
        plugin_list = plugin_list.child(
            row()
                .gap(8.0)
                .center_y()
                .child(
                    text(format!("{} ({})", plugin.name, plugin.id))
                        .font(FONT_UI)
                        .color(k.c.text_base)
                        .truncate(),
                )
                .child(
                    Button::new(if enabled { "Disable" } else { "Enable" })
                        .on_press(move |st: &mut State| {
                            let _ = plugins::set_enabled(&id, !enabled);
                            st.plugins = plugins::list_plugins()
                                .into_iter()
                                .map(|p| crate::PluginRow {
                                    enabled: plugins::is_enabled(&p.id),
                                    name: if p.name.is_empty() { p.id.clone() } else { p.name },
                                    id: p.id,
                                })
                                .collect();
                        })
                        .build(k)
                        .key(format!("plugin-{i}")),
                ),
        );
    }

    col()
        .gap(16.0)
        .child(text(&s.status).font(FONT_UI).color(k.c.text_muted))
        .child(
            col()
                .key("settings-playback")
                .gap(8.0)
                .child(text("Playback").font(FONT_UI_SEMIBOLD).color(k.c.text_base))
                .child(themes)
                .child(
                    Slider::new("settings-volume", s.volume)
                        .range(0.0..=100.0)
                        .on_change(|st: &mut State, value, done| {
                            st.volume = value.clamp(0.0, 100.0);
                            session::set_volume(st.volume);
                            if done {
                                save_settings(st);
                            }
                        })
                        .build(k)
                        .key("settings-volume")
                        .label("Volume"),
                )
                .child(
                    Switch::new(s.shuffle)
                        .label("Shuffle")
                        .on_toggle(|st: &mut State| {
                            st.shuffle = !st.shuffle;
                            session::toggle_shuffle();
                            save_settings(st);
                        })
                        .build(k)
                        .key("settings-shuffle"),
                )
                .child(
                    Button::new(format!("Repeat {}", s.repeat.as_str()))
                        .on_press(|st: &mut State| {
                            session::cycle_repeat();
                            st.repeat = st.repeat.cycle();
                            save_settings(st);
                        })
                        .build(k)
                        .key("settings-repeat"),
                )
                .child(choice_row(
                    k,
                    "Quality",
                    &["low", "medium", "high"],
                    &s.stream_quality,
                    |st, value| {
                        st.stream_quality = value;
                        save_settings(st);
                    },
                ))
                .child(toggle_row(k, "Audio normalization", s.audio_normalization, "settings-norm", |st| {
                    st.audio_normalization = !st.audio_normalization;
                    save_settings(st);
                }))
                .child(toggle_row(k, "Gapless playback", s.gapless_playback, "settings-gapless", |st| {
                    st.gapless_playback = !st.gapless_playback;
                    save_settings(st);
                }))
                .child(
                    Slider::new("crossfade", s.crossfade_duration)
                        .range(0.0..=12.0)
                        .on_change(|st: &mut State, value, done| {
                            st.crossfade_duration = value;
                            if done {
                                save_settings(st);
                            }
                        })
                        .build(k)
                        .key("settings-crossfade")
                        .label("Crossfade"),
                )
                .child(
                    Slider::new("volume-fade", s.volume_fade_duration)
                        .range(0.0..=5.0)
                        .on_change(|st: &mut State, value, done| {
                            st.volume_fade_duration = value;
                            if done {
                                save_settings(st);
                            }
                        })
                        .build(k)
                        .key("settings-fade")
                        .label("Volume fade"),
                )
                .child(choice_row(
                    k,
                    "Equalizer",
                    &["flat", "bass", "treble", "vocal", "custom"],
                    &s.equalizer_preset,
                    |st, value| {
                        st.equalizer_preset = value;
                        save_settings(st);
                    },
                ))
                .child(toggle_row(k, "Prefer local playback", s.prefer_local_playback, "settings-local", |st| {
                    st.prefer_local_playback = !st.prefer_local_playback;
                    save_settings(st);
                }))
                .child(toggle_row(k, "Subtitles", s.subtitles_enabled, "settings-subs", |st| {
                    st.subtitles_enabled = !st.subtitles_enabled;
                    save_settings(st);
                })),
        )
        .child(
            col()
                .key("settings-downloads")
                .gap(8.0)
                .child(text("Downloads").font(FONT_UI_SEMIBOLD).color(k.c.text_base))
                .child(toggle_row(k, "Downloads enabled", s.downloads_enabled, "settings-dl-on", |st| {
                    st.downloads_enabled = !st.downloads_enabled;
                    save_settings(st);
                }))
                .child(
                    TextInput::new(&s.download_directory)
                        .placeholder("Download directory")
                        .width(None)
                        .on_edit(|st: &mut State| &mut st.download_directory)
                        .build(k)
                        .key("settings-dl-dir"),
                )
                .child(choice_row(
                    k,
                    "Format",
                    &["mp3", "flac", "ogg", "m4a"],
                    &s.download_format,
                    |st, value| {
                        st.download_format = value;
                        save_settings(st);
                    },
                ))
                .child(
                    TextInput::new(&s.download_target)
                        .placeholder("Video id to download")
                        .width(None)
                        .on_edit(|st: &mut State| &mut st.download_target)
                        .build(k)
                        .key("settings-dl-id"),
                )
                .child(
                    Button::new("Download now")
                        .on_press(|st: &mut State| {
                            save_settings(st);
                            let id = st.download_target.text.trim().to_string();
                            let track = if id.is_empty() {
                                st.current.clone()
                            } else {
                                Some(Track::from_id(id))
                            };
                            if let Some(track) = track {
                                start_download(st, track);
                            } else {
                                st.status = "Pick a track or enter a video id".into();
                            }
                        })
                        .build(k)
                        .key("settings-dl-now"),
                ),
        )
        .child(
            col()
                .key("settings-account")
                .gap(8.0)
                .child(text("Account & AI").font(FONT_UI_SEMIBOLD).color(k.c.text_base))
                .child(text(&s.account_label).font(FONT_UI).color(k.c.text_base))
                .child(
                    TextInput::new(&s.cookies_path)
                        .placeholder("cookies.txt path")
                        .width(None)
                        .on_edit(|st: &mut State| &mut st.cookies_path)
                        .build(k)
                        .key("settings-cookies-file"),
                )
                .child(
                    TextInput::new(&s.cookies_browser)
                        .placeholder("Browser name, e.g. chrome")
                        .width(None)
                        .on_edit(|st: &mut State| &mut st.cookies_browser)
                        .build(k)
                        .key("settings-cookies-browser"),
                )
                .child(
                    row()
                        .gap(8.0)
                        .child(
                            Button::new("Login from file")
                                .on_press(|st: &mut State| login_from_file(st))
                                .build(k)
                                .key("settings-login-file"),
                        )
                        .child(
                            Button::new("Login from browser")
                                .on_press(|st: &mut State| login_from_browser(st))
                                .build(k)
                                .key("settings-login-browser"),
                        )
                        .child(
                            Button::new("Logout")
                                .on_press(|st: &mut State| logout(st))
                                .build(k)
                                .key("settings-logout"),
                        ),
                )
                .child(toggle_row(k, "LLM enabled", s.llm_enabled, "settings-llm", |st| {
                    st.llm_enabled = !st.llm_enabled;
                    save_settings(st);
                }))
                .child(
                    TextInput::new(&s.llm_endpoint)
                        .placeholder("LLM endpoint")
                        .width(None)
                        .on_edit(|st: &mut State| &mut st.llm_endpoint)
                        .build(k)
                        .key("settings-llm-endpoint"),
                )
                .child(
                    TextInput::new(&s.llm_key)
                        .placeholder("LLM API key")
                        .width(None)
                        .on_edit(|st: &mut State| &mut st.llm_key)
                        .build(k)
                        .key("settings-llm-key"),
                )
                .child(
                    Button::new("Save account settings")
                        .on_press(|st: &mut State| save_settings(st))
                        .build(k)
                        .key("settings-save-account"),
                ),
        )
        .child(
            col()
                .key("settings-advanced")
                .gap(8.0)
                .child(text("Advanced").font(FONT_UI_SEMIBOLD).color(k.c.text_base))
                .child(
                    text(format!("Resolved mpv: {}", s.mpv_resolved))
                        .font(FONT_UI)
                        .color(k.c.text_muted)
                        .truncate(),
                )
                .child(
                    TextInput::new(&s.mpv_path)
                        .placeholder("mpv path")
                        .width(None)
                        .on_edit(|st: &mut State| &mut st.mpv_path)
                        .build(k)
                        .key("settings-mpv-path"),
                )
                .child(
                    TextInput::new(&s.mpv_extra_args)
                        .placeholder("mpv extra args")
                        .width(None)
                        .on_edit(|st: &mut State| &mut st.mpv_extra_args)
                        .build(k)
                        .key("settings-mpv-args"),
                )
                .child(
                    TextInput::new(&s.proxy)
                        .placeholder("Proxy URL")
                        .width(None)
                        .on_edit(|st: &mut State| &mut st.proxy)
                        .build(k)
                        .key("settings-proxy"),
                )
                .child(
                    Button::new("Save advanced")
                        .on_press(|st: &mut State| save_settings(st))
                        .build(k)
                        .key("settings-save-advanced"),
                )
                .child(text("Keybindings").font(FONT_UI_SEMIBOLD).color(k.c.text_base))
                .child(key_lines)
                .child(
                    text(match s.sleep_left {
                        Some(secs) => format!("Sleep timer: {}m left", secs / 60),
                        None => "Sleep timer: off".into(),
                    })
                    .font(FONT_UI)
                    .color(k.c.text_muted),
                )
                .child(
                    row()
                        .gap(8.0)
                        .child(sleep_btn(k, "Sleep 15m", "btn-sleep", 15))
                        .child(sleep_btn(k, "Sleep 30m", "btn-sleep-30", 30))
                        .child(sleep_btn(k, "Sleep 60m", "btn-sleep-60", 60))
                        .child(
                            Button::new("Sleep off")
                                .on_press(|st: &mut State| {
                                    let _ = store::sleep_clear();
                                    st.sleep_left = None;
                                })
                                .build(k)
                                .key("btn-sleep-off"),
                        ),
                ),
        )
        .child(
            col()
                .key("settings-data")
                .gap(8.0)
                .child(text("Data & health").font(FONT_UI_SEMIBOLD).color(k.c.text_base))
                .child(
                    row()
                        .gap(8.0)
                        .child(
                            Button::new("Doctor")
                                .on_press(|st: &mut State| run_doctor(st, false))
                                .build(k)
                                .key("settings-doctor"),
                        )
                        .child(
                            Button::new("Doctor --fix")
                                .on_press(|st: &mut State| run_doctor(st, true))
                                .build(k)
                                .key("settings-doctor-fix"),
                        )
                        .child(
                            Button::new("Clean backups")
                                .on_press(|st: &mut State| {
                                    let _ = store::clean_backups(5);
                                    st.backups = store::list_backups()
                                        .into_iter()
                                        .filter_map(|p| {
                                            p.file_name().map(|n| n.to_string_lossy().into_owned())
                                        })
                                        .collect();
                                })
                                .build(k)
                                .key("settings-backup-clean"),
                        ),
                )
                .child(text(&s.doctor_text).font(FONT_UI).color(k.c.text_muted))
                .child(backups)
                .child(
                    text(format!("Log: {}", store::log_path().display()))
                        .font(FONT_UI)
                        .color(k.c.text_muted)
                        .truncate(),
                )
                .child(
                    Button::new("Open logs")
                        .on_press(|_st: &mut State| session::open_path(&store::log_path()))
                        .build(k)
                        .key("settings-open-logs"),
                )
                .child(text(&s.log_tail).font(FONT_UI).color(k.c.text_muted))
                .child(plugin_list),
        )
}

fn sleep_btn(k: &Kit, label: &str, key: &str, minutes: u64) -> El {
    Button::new(label)
        .on_press(move |s: &mut State| {
            let _ = store::sleep_arm_minutes(minutes);
            s.sleep_left = Some(minutes * 60);
        })
        .build(k)
        .key(key)
}

fn toggle_row(
    k: &Kit,
    label: &str,
    checked: bool,
    key: &str,
    on_toggle: impl Fn(&mut State) + 'static,
) -> El {
    Switch::new(checked)
        .label(label)
        .on_toggle(on_toggle)
        .build(k)
        .key(key)
}

fn choice_row(
    k: &Kit,
    label: &str,
    options: &[&str],
    current: &str,
    on_pick: impl Fn(&mut State, String) + Clone + 'static,
) -> El {
    let mut row_el = row().gap(6.0).center_y().flex_wrap();
    row_el = row_el.child(text(label).font(FONT_UI).color(k.c.text_muted));
    for option in options {
        let value = (*option).to_string();
        let selected = current == *option;
        let pick = on_pick.clone();
        row_el = row_el.child(chip(
            k,
            option,
            &format!("{label}-{option}"),
            selected,
            move |st: &mut State| pick(st, value.clone()),
        ));
    }
    row_el
}

fn stats_view(s: &State, k: &Kit) -> El {
    let mut top_tracks = col().gap(4.0).key("stats-tracks");
    if s.stats.top_tracks.is_empty() {
        top_tracks = top_tracks.child(text("No plays in this range.").font(FONT_UI).color(k.c.text_muted));
    } else {
        let tracks: Vec<Track> = s.stats.top_tracks.iter().map(|(t, _)| t.clone()).collect();
        top_tracks = top_tracks.child(track_list(s, k, &tracks, "stats", "No plays in this range."));
    }
    let mut top_artists = col().gap(4.0).key("stats-artists");
    for (i, (name, count)) in s.stats.top_artists.iter().enumerate() {
        let width = ((*count as f32) / (s.stats.top_artists.first().map(|a| a.1).unwrap_or(1) as f32))
            .clamp(0.08, 1.0);
        top_artists = top_artists.child(
            col()
                .gap(2.0)
                .child(
                    text(format!("{name} · {count}"))
                        .font(FONT_UI)
                        .color(k.c.text_base)
                        .truncate(),
                )
                .child(el().h(6.0).w(220.0 * width).radius(3.0).fill(k.c.bg_accent).key(format!("artist-bar-{i}"))),
        );
    }
    col()
        .gap(12.0)
        .child(
            row()
                .gap(8.0)
                .child(range_btn(k, "7d", "stats-range-7d", StatsRange::Week, s.stats_range))
                .child(range_btn(k, "30d", "stats-range-30d", StatsRange::Month, s.stats_range))
                .child(range_btn(k, "Year", "stats-range-year", StatsRange::Year, s.stats_range))
                .child(range_btn(k, "All", "stats-range-all", StatsRange::All, s.stats_range)),
        )
        .child(
            row()
                .key("stats-cards")
                .gap(8.0)
                .child(stat_card(k, "Plays", &s.stats.total_plays.to_string(), "stats-plays"))
                .child(stat_card(k, "Unique", &s.stats.unique_tracks.to_string(), "stats-unique"))
                .child(stat_card(
                    k,
                    "Listening",
                    &format_listening_time(s.stats.listening_seconds),
                    "stats-time",
                ))
                .child(stat_card(k, "Favorites", &s.favorites_count.to_string(), "stats-favs"))
                .child(stat_card(k, "Downloads", &s.downloads_count.to_string(), "stats-dls")),
        )
        .child(text("Top tracks").font(FONT_UI_SEMIBOLD).color(k.c.text_base))
        .child(top_tracks)
        .child(text("Top artists").font(FONT_UI_SEMIBOLD).color(k.c.text_base))
        .child(top_artists)
        .child(
            row()
                .gap(8.0)
                .child(
                    Button::new("Share")
                        .on_press(|st: &mut State| share_stats(st))
                        .build(k)
                        .key("stats-share"),
                )
                .child(
                    Button::new("Export")
                        .on_press(|st: &mut State| export_stats(st))
                        .build(k)
                        .key("stats-export"),
                )
                .child(
                    Button::new("Recap year")
                        .on_press(|st: &mut State| generate_recap(st, false))
                        .build(k)
                        .key("stats-recap"),
                )
                .child(
                    Button::new("Recap all")
                        .on_press(|st: &mut State| generate_recap(st, true))
                        .build(k)
                        .key("stats-recap-all"),
                ),
        )
}

fn range_btn(k: &Kit, label: &str, key: &str, range: StatsRange, current: StatsRange) -> El {
    chip(k, label, key, current == range, move |st: &mut State| {
        st.stats_range = range;
        recompute_stats(st);
    })
}

fn stat_card(k: &Kit, label: &str, value: &str, key: &str) -> El {
    col()
        .key(key)
        .padding(10.0)
        .gap(4.0)
        .radius(RADIUS)
        .fill(k.c.bg_base)
        .child(text(label).font(FONT_UI).color(k.c.text_muted))
        .child(text(value).font(FONT_MD).color(k.c.text_base))
}

fn station_list(k: &Kit, stations: &[RadioStation], prefix: &str, empty: &str) -> El {
    let mut list = col().gap(4.0);
    if stations.is_empty() {
        return list.child(text(empty).font(FONT_UI).color(k.c.text_muted));
    }
    for (i, station) in stations.iter().enumerate() {
        let play = station.clone();
        let meta = [
            station.genre.clone().unwrap_or_default(),
            station.region.clone().unwrap_or_default(),
        ]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
        list = list.child(
            row()
                .key(format!("{prefix}-{i}"))
                .w_full()
                .h(40.0)
                .px(8.0)
                .gap(8.0)
                .center_y()
                .radius(RADIUS)
                .on_press(move |s: &mut State| play_station(s, play.clone()))
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .child(text(&station.name).font(FONT_UI_SEMIBOLD).color(k.c.text_base).truncate())
                        .child(text(meta).font(FONT_UI).color(k.c.text_muted).truncate()),
                ),
        );
    }
    list
}

fn radio_view(s: &State, k: &Kit) -> El {
    col()
        .gap(12.0)
        .child(text(&s.status).font(FONT_UI).color(k.c.text_muted))
        .child(
            col()
                .key("radio-builtin")
                .gap(4.0)
                .child(text("Built-in stations").font(FONT_UI_SEMIBOLD).color(k.c.text_base))
                .child(station_list(k, &s.stations, "station", "No built-in stations.")),
        )
        .child(
            col()
                .key("radio-live")
                .gap(4.0)
                .child(text("Live streams").font(FONT_UI_SEMIBOLD).color(k.c.text_base))
                .child(station_list(k, &s.live_stations, "live", "No live streams.")),
        )
        .child(
            col()
                .key("radio-recent")
                .gap(4.0)
                .child(text("Recently played stations").font(FONT_UI_SEMIBOLD).color(k.c.text_base))
                .child(station_list(
                    k,
                    &s.recent_stations,
                    "recent-station",
                    "Stations you play show up here.",
                )),
        )
        .child(
            col()
                .key("radio-search")
                .gap(8.0)
                .child(text("Radio Browser").font(FONT_UI_SEMIBOLD).color(k.c.text_base))
                .child(
                    row()
                        .gap(8.0)
                        .center_y()
                        .child(
                            TextInput::new(&s.radio_query)
                                .placeholder("Search stations")
                                .width(None)
                                .on_edit(|st: &mut State| &mut st.radio_query)
                                .on_submit(|st: &mut State, _| start_radio_search(st))
                                .build(k)
                                .key("radio-query"),
                        )
                        .child(
                            Button::new("Search")
                                .on_press(|st: &mut State| start_radio_search(st))
                                .build(k)
                                .key("radio-go"),
                        ),
                )
                .child(if s.radio_job.is_pending() {
                    text("Loading stations…").font(FONT_UI).color(k.c.text_muted)
                } else {
                    station_list(k, &s.radio_results, "rb", "Search Radio Browser for stations.")
                }),
        )
        .child(
            col()
                .key("radio-yt")
                .gap(8.0)
                .child(text("YouTube radio").font(FONT_UI_SEMIBOLD).color(k.c.text_base))
                .child(
                    row()
                        .gap(8.0)
                        .child(
                            Button::new("Start radio")
                                .on_press(|st: &mut State| {
                                    if let Some(id) = st.current.as_ref().map(|t| t.video_id.clone()) {
                                        start_youtube_radio(st, id);
                                    } else {
                                        st.status = "Play a track first".into();
                                    }
                                })
                                .build(k)
                                .key("radio-start"),
                        )
                        .child(
                            Button::new("Suggestions")
                                .on_press(|st: &mut State| start_suggestions(st))
                                .build(k)
                                .key("radio-suggestions"),
                        )
                        .child(
                            Button::new("Discover")
                                .on_press(|st: &mut State| start_discover(st))
                                .build(k)
                                .key("radio-discover"),
                        ),
                )
                .child(track_list(
                    s,
                    k,
                    &s.radio_tracks,
                    "radioq",
                    "YouTube radio results play as a queue.",
                )),
        )
}

fn content_for(s: &State, k: &Kit) -> El {
    match Nav::from_index(s.nav) {
        Nav::Home => {
            let recent = s.recent_tracks.iter().take(15).cloned().collect::<Vec<_>>();
            let favorites = s.favorites.iter().take(10).cloned().collect::<Vec<_>>();
            col()
                .key("home-root")
                .gap(12.0)
                .child(text(&s.status).font(FONT_UI).color(k.c.text_muted))
                .child(
                    col()
                        .key("home-trending")
                        .gap(4.0)
                        .child(text("Trending").font(FONT_UI_SEMIBOLD).color(k.c.text_base))
                        .child(track_list(
                            s,
                            k,
                            &s.trending_tracks,
                            "home",
                            "Trending tracks appear after YouTube Music responds.",
                        )),
                )
                .child(
                    col()
                        .key("home-recent")
                        .gap(4.0)
                        .child(
                            text("Recently Played")
                                .font(FONT_UI_SEMIBOLD)
                                .color(k.c.text_base),
                        )
                        .child(track_list(
                            s,
                            k,
                            &recent,
                            "recent",
                            "Recently played tracks show up here.",
                        )),
                )
                .child(
                    col()
                        .key("home-favorites")
                        .gap(4.0)
                        .child(
                            text("Recent Favorites")
                                .font(FONT_UI_SEMIBOLD)
                                .color(k.c.text_base),
                        )
                        .child(track_list(s, k, &favorites, "fav", "No favorites yet.")),
                )
        }
        Nav::Search => {
            let mut history = row().gap(6.0).flex_wrap().key("search-history");
            for (i, item) in s.search_history.iter().take(8).enumerate() {
                let query = item.clone();
                history = history.child(
                    Button::new(item)
                        .on_press(move |st: &mut State| {
                            st.query = rune::TextEdit::new(&query);
                            start_search(st);
                        })
                        .build(k)
                        .key(format!("search-hist-{i}")),
                );
            }
            col()
                .key("search-root")
                .gap(12.0)
                .child(
                    row()
                        .gap(8.0)
                        .center_y()
                        .child(
                            TextInput::new(&s.query)
                                .placeholder("Search songs, artists, albums")
                                .width(None)
                                .on_edit(|st: &mut State| &mut st.query)
                                .on_submit(|st: &mut State, _| start_search(st))
                                .build(k)
                                .key("search-input"),
                        )
                        .child(
                            Button::new("Search")
                                .on_press(|st: &mut State| start_search(st))
                                .build(k)
                                .key("search-go"),
                        ),
                )
                .child(history)
                .child(
                    row()
                        .gap(6.0)
                        .child(chip(k, "Songs", "search-filter-songs", s.search_filter == SearchFilter::Songs, |st| {
                            st.search_filter = SearchFilter::Songs;
                        }))
                        .child(chip(k, "Albums", "search-filter-albums", s.search_filter == SearchFilter::Albums, |st| {
                            st.search_filter = SearchFilter::Albums;
                        }))
                        .child(chip(k, "Artists", "search-filter-artists", s.search_filter == SearchFilter::Artists, |st| {
                            st.search_filter = SearchFilter::Artists;
                        }))
                        .child(chip(
                            k,
                            "Playlists",
                            "search-filter-playlists",
                            s.search_filter == SearchFilter::Playlists,
                            |st| {
                                st.search_filter = SearchFilter::Playlists;
                            },
                        )),
                )
                .child(text(&s.status).font(FONT_UI).color(k.c.text_muted))
                .child(search_results(s, k))
        }
        Nav::Queue => col()
            .gap(8.0)
            .child(
                Button::new("Clear queue")
                    .on_press(|_s: &mut State| session::clear_queue())
                    .build(k)
                    .key("queue-clear"),
            )
            .child(track_list(s, k, &s.queue, "queue", "Queue is empty.")),
        Nav::Favorites => track_list(s, k, &s.favorites, "fav", "No favorites yet."),
        Nav::History => {
            let tracks: Vec<Track> = s.history_rows.iter().map(|(t, _)| t.clone()).collect();
            track_list(
                s,
                k,
                &tracks,
                "hist",
                "History fills as tracks play.",
            )
        }
        Nav::Lyrics => lyrics_view(s, k),
        Nav::Radio => radio_view(s, k),
        Nav::Downloads => downloads_view(s, k),
        Nav::Stats => stats_view(s, k),
        Nav::Settings => settings_view(s, k),
        Nav::Chat => col()
            .gap(8.0)
            .child(
                row()
                    .gap(8.0)
                    .center_y()
                    .child(
                        TextInput::new(&s.chat_prompt)
                            .placeholder("Ask for a playlist")
                            .width(None)
                            .on_edit(|st: &mut State| &mut st.chat_prompt)
                            .on_submit(|st: &mut State, _| start_chat(st))
                            .build(k)
                            .key("chat-input"),
                    )
                    .child(
                        Button::new("Send")
                            .on_press(|st: &mut State| start_chat(st))
                            .build(k)
                            .key("chat-send"),
                    ),
            )
            .child(text(&s.chat_reply).font(FONT_UI).color(k.c.text_base)),
    }
}

fn search_results(s: &State, k: &Kit) -> El {
    match s.search_filter {
        SearchFilter::Songs => track_list(
            s,
            k,
            &s.results,
            "hit",
            "Search YouTube Music, then click a result to play.",
        ),
        SearchFilter::Albums => {
            let mut list = col().key("results").gap(4.0);
            if s.search.albums.is_empty() {
                return list.child(
                    text(if s.search_job.is_pending() {
                        "Loading…"
                    } else {
                        "No albums in these results."
                    })
                    .font(FONT_UI)
                    .color(k.c.text_muted),
                );
            }
            for (i, album) in s.search.albums.iter().enumerate() {
                let name = album.name.clone();
                list = list.child(
                    row()
                        .key(format!("album-{i}"))
                        .h(36.0)
                        .px(8.0)
                        .center_y()
                        .on_press(move |st: &mut State| {
                            st.query = rune::TextEdit::new(&name);
                            st.search_filter = SearchFilter::Songs;
                            start_search(st);
                        })
                        .child(text(&album.name).font(FONT_UI).color(k.c.text_base).truncate()),
                );
            }
            list
        }
        SearchFilter::Artists => {
            let mut list = col().key("results").gap(4.0);
            if s.search.artists.is_empty() {
                return list.child(
                    text(if s.search_job.is_pending() {
                        "Loading…"
                    } else {
                        "No artists in these results."
                    })
                    .font(FONT_UI)
                    .color(k.c.text_muted),
                );
            }
            for (i, artist) in s.search.artists.iter().enumerate() {
                let name = artist.name.clone();
                list = list.child(
                    row()
                        .key(format!("artist-{i}"))
                        .h(36.0)
                        .px(8.0)
                        .center_y()
                        .on_press(move |st: &mut State| {
                            st.query = rune::TextEdit::new(&name);
                            st.search_filter = SearchFilter::Songs;
                            start_search(st);
                        })
                        .child(text(&artist.name).font(FONT_UI).color(k.c.text_base).truncate()),
                );
            }
            list
        }
        SearchFilter::Playlists => {
            let mut list = col().key("results").gap(4.0);
            if s.search.playlists.is_empty() {
                return list.child(
                    text(if s.search_job.is_pending() {
                        "Loading…"
                    } else {
                        "No playlists in these results."
                    })
                    .font(FONT_UI)
                    .color(k.c.text_muted),
                );
            }
            for (i, playlist) in s.search.playlists.iter().enumerate() {
                let id = playlist.playlist_id.clone();
                list = list.child(
                    row()
                        .key(format!("playlist-{i}"))
                        .h(36.0)
                        .px(8.0)
                        .center_y()
                        .on_press(move |st: &mut State| play_playlist(st, id.clone()))
                        .child(text(&playlist.name).font(FONT_UI).color(k.c.text_base).truncate()),
                );
            }
            list
        }
    }
}

fn lyrics_view(s: &State, k: &Kit) -> El {
    let mut col_el = col().gap(6.0).key("lyrics");
    if let Some(lines) = &s.lyrics.synced {
        let current = current_line_index(lines, s.progress);
        let shown = lines.iter().take(s.list_limit.max(LIST_PAGE));
        for (i, line) in shown.enumerate() {
            if current == Some(i) {
                let next = lines.get(i + 1).map(|n| n.time);
                let spans = build_word_spans(line, next);
                let word = current_word_index(&spans, s.progress);
                let mut row_el = row().gap(4.0).key(format!("lyric-{i}"));
                for (wi, span) in spans.iter().enumerate() {
                    row_el = row_el.child(
                        text(&span.text)
                            .font(if word == Some(wi) {
                                FONT_UI_SEMIBOLD
                            } else {
                                FONT_UI
                            })
                            .color(if word == Some(wi) {
                                k.c.text_base
                            } else {
                                k.c.text_muted
                            }),
                    );
                }
                col_el = col_el.child(row_el);
            } else {
                col_el = col_el.child(text(&line.text).font(FONT_UI).color(k.c.text_muted));
            }
        }
    } else if let Some(plain) = &s.lyrics.plain {
        col_el = col_el.child(text(plain).font(FONT_UI).color(k.c.text_muted));
    } else {
        col_el = col_el.child(
            text("Lyrics appear after a track starts.")
                .font(FONT_UI)
                .color(k.c.text_muted),
        );
    }
    col_el
}

fn downloads_view(s: &State, k: &Kit) -> El {
    let mut list = col().gap(8.0);
    if s.download_entries.is_empty() {
        return list.child(
            text("No downloads yet. Enable downloads in Settings, then use Download now.")
                .font(FONT_UI)
                .color(k.c.text_muted),
        );
    }
    let shown = s.download_entries.len().min(s.list_limit);
    for (i, entry) in s.download_entries.iter().take(shown).enumerate() {
        let path = entry.path.clone();
        list = list.child(
            col()
                .gap(4.0)
                .child(track_row(s, k, &entry.track, i, "dl"))
                .child(
                    row()
                        .gap(8.0)
                        .center_y()
                        .child(
                            text(&entry.path)
                                .font(FONT_UI)
                                .color(k.c.text_muted)
                                .truncate()
                                .grow(1.0)
                                .min_w(0.0),
                        )
                        .child(
                            Button::new("Open folder")
                                .on_press(move |_s: &mut State| session::open_folder_for(&path))
                                .build(k)
                                .key(format!("dl-{i}-folder")),
                        ),
                ),
        );
    }
    if s.download_entries.len() > shown {
        list = list.child(
            Button::new("Show more")
                .on_press(|s: &mut State| s.list_limit += LIST_PAGE)
                .build(k)
                .key("list-more"),
        );
    }
    list
}

fn player_bar(s: &State, k: &Kit, narrow: bool) -> El {
    let now = s
        .current
        .as_ref()
        .map(|t| format!("{} — {}", t.title, t.artist_names()))
        .unwrap_or_else(|| "Nothing playing".into());
    let favorited = s
        .current
        .as_ref()
        .is_some_and(|t| s.favorite_ids.contains(&t.video_id));

    col()
        .key("transport")
        .w_full()
        .h(TRANSPORT_H)
        .px(12.0)
        .py(8.0)
        .gap(6.0)
        .fill(k.c.bg_deep)
        .child(
            row()
                .gap(8.0)
                .center_y()
                .child(album_thumb(s, k, "player-art"))
                .child(
                    text(now)
                        .font(FONT_UI)
                        .color(k.c.text_muted)
                        .truncate()
                        .grow(1.0)
                        .min_w(0.0),
                )
                .child(
                    text(format!(
                        "{} / {}",
                        format_time(s.progress),
                        format_time(s.duration)
                    ))
                    .font(FONT_UI)
                    .color(k.c.text_muted),
                ),
        )
        .child(
            row()
                .gap(8.0)
                .center_y()
                .child(spacer())
                .child(
                    Button::new("Prev")
                        .on_press(|_s: &mut State| session::back())
                        .build(k)
                        .key("btn-prev"),
                )
                .child(
                    Button::new(if s.is_playing { "Pause" } else { "Play" })
                        .on_press(|_s: &mut State| session::toggle_pause())
                        .build(k)
                        .key("btn-play"),
                )
                .child(
                    Button::new("Next")
                        .on_press(|_s: &mut State| session::skip())
                        .build(k)
                        .key("btn-next"),
                )
                .child(
                    Button::new(if s.shuffle { "Shuffle on" } else { "Shuffle" })
                        .on_press(|_s: &mut State| session::toggle_shuffle())
                        .build(k)
                        .key("btn-shuffle"),
                )
                .child(
                    Button::new(format!("Repeat {}", s.repeat.as_str()))
                        .on_press(|_s: &mut State| session::cycle_repeat())
                        .build(k)
                        .key("btn-repeat"),
                )
                .child(
                    Button::new(if favorited { "♥ Saved" } else { "Favorite" })
                        .on_press(|s: &mut State| {
                            if let Some(track) = s.current.clone() {
                                session::toggle_favorite(&track);
                                crate::refresh_library(s);
                            }
                        })
                        .build(k)
                        .key("btn-fav"),
                )
                .child(spacer())
                .child(if narrow {
                    el()
                } else {
                    Slider::new("volume", s.volume)
                        .range(0.0..=100.0)
                        .on_change(|_s: &mut State, value, _done| session::set_volume(value))
                        .build(k)
                        .key("volume")
                        .label("Volume")
                }),
        )
        .child(
            Slider::new("seek", s.progress as f32)
                .range(0.0..=s.duration.max(1.0) as f32)
                .knobless()
                .fill()
                .on_change(|_s: &mut State, value, done| {
                    if done {
                        session::seek_to(value as f64);
                    }
                })
                .build(k)
                .key("seek")
                .label("Seek"),
        )
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let dark = ymc_core::keybindings::theme_is_dark(&s.theme, cx.system_dark());
    let k = rune_theme_opencode::kit(dark);
    let [top, right, bottom, left] = cx.safe_area();
    let bottom_pad = bottom.max(cx.keyboard_inset());
    let width = cx.window_width();
    let collapsed = !s.sidebar_open;
    let show_queue = if width < 900.0 && !s.queue_user_set {
        false
    } else {
        s.queue_open
    };
    let narrow = width < 980.0;

    let title_strip = el()
        .key("titlebar")
        .w_full()
        .h(titlebar_h())
        .fill(k.c.bg_deep);

    let toolbar = row()
        .key("toolbar")
        .w_full()
        .h(TOOLBAR_H)
        .px(12.0)
        .gap(8.0)
        .center_y()
        .fill(k.c.bg_deep)
        .child(
            Button::new(if collapsed { "☰" } else { "⟨" })
                .on_press(|st: &mut State| st.sidebar_open = !st.sidebar_open)
                .build(k)
                .key("btn-sidebar"),
        )
        .child(text(TITLE).font(FONT_MD).color(k.c.text_base))
        .child(
            Button::new(if show_queue { "Hide queue" } else { "Queue" })
                .on_press(move |st: &mut State| {
                    st.queue_user_set = true;
                    st.queue_open = !show_queue;
                })
                .build(k)
                .key("btn-queue"),
        )
        .child(spacer())
        .child(album_thumb(s, k, "album-art"));

    let hairline = el().w_full().h(1.0).fill(k.c.border_muted);

    let mut sidebar = col()
        .key("sidebar")
        .w(if collapsed {
            SIDEBAR_COLLAPSED_W
        } else {
            SIDEBAR_W
        })
        .h_full()
        .padding(8.0)
        .gap(4.0)
        .fill(k.c.bg_base)
        .child(nav_item(k, "Home", "nav-home", s.nav == 0, 0, collapsed))
        .child(nav_item(k, "Search", "nav-search", s.nav == 1, 1, collapsed))
        .child(nav_item(k, "Queue", "nav-queue", s.nav == 2, 2, collapsed))
        .child(nav_item(k, "Favorites", "nav-favorites", s.nav == 3, 3, collapsed))
        .child(nav_item(k, "History", "nav-history", s.nav == 4, 4, collapsed))
        .child(nav_item(k, "Lyrics", "nav-lyrics", s.nav == 5, 5, collapsed))
        .child(nav_item(k, "Radio", "nav-radio", s.nav == 6, 6, collapsed))
        .child(nav_item(k, "Downloads", "nav-downloads", s.nav == 7, 7, collapsed))
        .child(nav_item(k, "Stats", "nav-stats", s.nav == 8, 8, collapsed))
        .child(nav_item(k, "Settings", "nav-settings", s.nav == 9, 9, collapsed))
        .child(nav_item(k, "Chat", "nav-chat", s.nav == 10, 10, collapsed));
    let _ = &mut sidebar;

    let mut queue_list = col().gap(4.0);
    for (i, track) in s.queue.iter().enumerate() {
        let jump = i;
        let title = track.title.clone();
        queue_list = queue_list.child(
            row()
                .key(format!("qp-{i}"))
                .w_full()
                .gap(6.0)
                .center_y()
                .child(
                    text(format!("{}. {title}", i + 1))
                        .font(FONT_UI)
                        .color(if i == s.queue_position {
                            k.c.text_base
                        } else {
                            k.c.text_muted
                        })
                        .truncate()
                        .grow(1.0)
                        .min_w(0.0)
                        .on_press(move |_s: &mut State| session::play_at(jump)),
                )
                .child(
                    Button::new("×")
                        .on_press(move |_s: &mut State| session::remove_from_queue(jump))
                        .build(k)
                        .key(format!("qp-{i}-rm")),
                ),
        );
    }

    let queue_pane = col()
        .key("queue-pane")
        .w(240.0)
        .h_full()
        .min_h(0.0)
        .padding(10.0)
        .gap(6.0)
        .fill(k.c.bg_base)
        .child(
            row()
                .center_y()
                .child(text("Queue").font(FONT_UI_SEMIBOLD).color(k.c.text_base))
                .child(spacer())
                .child(
                    Button::new("Clear")
                        .on_press(|_s: &mut State| session::clear_queue())
                        .build(k)
                        .key("queue-pane-clear"),
                ),
        )
        .child(
            col()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec { stick_bottom: false })
                .child(queue_list),
        );

    let content = col()
        .key("content")
        .grow(1.0)
        .min_h(0.0)
        .min_w(0.0)
        .h_full()
        .clip_soft(0.0)
        .child(
            col()
                .key("content-scroll")
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec { stick_bottom: false })
                .padding(16.0)
                .gap(12.0)
                .fill(k.c.layer_01)
                .child(content_for(s, k)),
        );

    let mut body = row()
        .key("body")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .clip_soft(0.0)
        .child(sidebar)
        .child(el().w(1.0).h_full().fill(k.c.border_muted))
        .child(content);
    if show_queue {
        body = body
            .child(el().w(1.0).h_full().fill(k.c.border_muted))
            .child(queue_pane);
    } else {
        body = body.child(el().key("queue-pane").w(0.0).h_full());
    }

    col()
        .w_full()
        .h_full()
        .pt(top)
        .pr(right)
        .pb(bottom_pad)
        .pl(left)
        .fill(k.c.bg_base)
        .child(title_strip)
        .child(toolbar)
        .child(hairline)
        .child(body)
        .child(el().w_full().h(1.0).fill(k.c.border_muted))
        .child(player_bar(s, k, narrow))
}
