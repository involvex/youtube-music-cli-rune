//! Hot-patchable shell. Prefer editing function bodies under `rune dev`.

use crate::session;
use crate::{start_chat, start_home, start_search, Nav, State};
use rune::{Cx, El, ScrollSpec, Spring, TextStyle, col, el, row, spacer, text};
use rune_kit::{Button, Kit, Progress, Slider, TextInput};
use ymc_core::karaoke::{build_word_spans, current_word_index};
use ymc_core::lyrics::current_line_index;
use ymc_core::types::Track;

const TITLEBAR_H: f32 = 28.0;
const TOOLBAR_H: f32 = 50.0;
const SIDEBAR_W: f32 = 200.0;
const TRANSPORT_H: f32 = 112.0;
const RADIUS: f32 = 6.0;
const LIST_CAP: usize = 60;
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

fn nav_item(k: &Kit, label: &str, key: &str, selected: bool, index: usize) -> El {
    let bg = if selected {
        k.c.layer_01
    } else {
        k.c.bg_base.alpha(0.0)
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
            text(label)
                .font(if selected { FONT_UI_SEMIBOLD } else { FONT_UI })
                .color(if selected {
                    k.c.text_base
                } else {
                    k.c.text_muted
                }),
        )
}

fn tracks_for_prefix(s: &State, prefix: &str) -> Vec<Track> {
    match prefix {
        "fav" => s.favorites.clone(),
        "queue" => s.queue.clone(),
        "recent" => s.recent_tracks.clone(),
        "home" => s.trending_tracks.clone(),
        "dl" => s.download_tracks.clone(),
        _ => s.results.clone(),
    }
}

fn track_row(k: &Kit, track: &Track, index: usize, key_prefix: &'static str) -> El {
    let title = track.title.clone();
    let artist = track.artist_names();
    let play_tracks_index = index;
    row()
        .key(format!("{key_prefix}-{index}"))
        .w_full()
        .h(36.0)
        .px(10.0)
        .gap(8.0)
        .center_y()
        .radius(RADIUS)
        .on_press(move |s: &mut State| {
            let tracks = tracks_for_prefix(s, key_prefix);
            if !tracks.is_empty() {
                session::play_tracks(tracks, play_tracks_index);
            }
        })
        .child(
            col()
                .grow(1.0)
                .child(text(title).font(FONT_UI_SEMIBOLD).color(k.c.text_base))
                .child(text(artist).font(FONT_UI).color(k.c.text_muted)),
        )
}

fn capped_tracks<'a>(tracks: &'a [Track]) -> (&'a [Track], usize) {
    if tracks.len() > LIST_CAP {
        (&tracks[..LIST_CAP], tracks.len() - LIST_CAP)
    } else {
        (tracks, 0)
    }
}

fn more_footer(k: &Kit, remaining: usize) -> Option<El> {
    if remaining == 0 {
        None
    } else {
        Some(
            text(format!("…and {remaining} more"))
                .font(FONT_UI)
                .color(k.c.text_muted),
        )
    }
}

fn track_list(k: &Kit, tracks: &[Track], prefix: &'static str, empty: &str) -> El {
    let mut list = col().gap(4.0);
    if tracks.is_empty() {
        return list.child(text(empty).font(FONT_UI).color(k.c.text_muted));
    }
    let (shown, remaining) = capped_tracks(tracks);
    for (i, track) in shown.iter().enumerate() {
        list = list.child(track_row(k, track, i, prefix));
    }
    if let Some(footer) = more_footer(k, remaining) {
        list = list.child(footer);
    }
    list
}

fn format_time(seconds: f64) -> String {
    if !seconds.is_finite() || seconds < 0.0 {
        return "0:00".into();
    }
    let total = seconds as i64;
    format!("{}:{:02}", total / 60, total % 60)
}

fn album_thumb(s: &State, k: &Kit, key: &str) -> El {
    if let Some(art) = &s.art {
        el().key(key).w(36.0).h(36.0).radius(4.0).pixels(art)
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
                        .child(track_list(
                            k,
                            &favorites,
                            "fav",
                            "No favorites yet.",
                        )),
                )
        }
        Nav::Search => {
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
                .child(text(&s.status).font(FONT_UI).color(k.c.text_muted))
                .child({
                    let mut list = col().key("results").w_full().gap(4.0);
                    if s.results.is_empty() {
                        list = list.child(
                            text("Search YouTube Music, then click a result to play.")
                                .font(FONT_UI)
                                .color(k.c.text_muted),
                        );
                    } else {
                        let (shown, remaining) = capped_tracks(&s.results);
                        for (i, track) in shown.iter().enumerate() {
                            list = list.child(track_row(k, track, i, "hit"));
                        }
                        if let Some(footer) = more_footer(k, remaining) {
                            list = list.child(footer);
                        }
                    }
                    list
                })
        }
        Nav::Queue => track_list(k, &s.queue, "queue", "Queue is empty."),
        Nav::Favorites => track_list(k, &s.favorites, "fav", "No favorites yet."),
        Nav::History => {
            let titles = if s.history_titles.len() > LIST_CAP {
                &s.history_titles[..LIST_CAP]
            } else {
                &s.history_titles[..]
            };
            let remaining = s.history_titles.len().saturating_sub(titles.len());
            let mut col_el = col().gap(4.0).child(
                text(if s.history_titles.is_empty() {
                    "History fills as tracks play. Use `ymc stats` for totals.".to_string()
                } else {
                    titles.join("\n")
                })
                .font(FONT_UI)
                .color(k.c.text_muted),
            );
            if let Some(footer) = more_footer(k, remaining) {
                col_el = col_el.child(footer);
            }
            col_el
        }
        Nav::Lyrics => {
            let mut col_el = col().gap(6.0).key("lyrics");
            if let Some(lines) = &s.lyrics.synced {
                let current = current_line_index(lines, s.progress);
                let shown = lines.iter().take(LIST_CAP);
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
                        col_el = col_el.child(
                            text(&line.text)
                                .font(FONT_UI)
                                .color(k.c.text_muted),
                        );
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
        Nav::Radio => {
            let mut list = col().gap(4.0);
            for (i, station) in s.stations.iter().enumerate() {
                let url = station.stream_url.clone();
                let name = station.name.clone();
                list = list.child(
                    row()
                        .key(format!("station-{i}"))
                        .h(32.0)
                        .px(8.0)
                        .center_y()
                        .on_press(move |_s: &mut State| {
                            session::play_url(&url, &name);
                        })
                        .child(text(&station.name).font(FONT_UI).color(k.c.text_base)),
                );
            }
            list
        }
        Nav::Downloads => {
            let mut list = col().gap(4.0);
            if s.download_titles.is_empty() {
                list = list.child(
                    text("No downloads yet. Enable downloadsEnabled, then run `ymc download <id>`.")
                        .font(FONT_UI)
                        .color(k.c.text_muted),
                );
            }
            let shown = s.download_titles.len().min(LIST_CAP);
            for (i, title) in s.download_titles.iter().take(shown).enumerate() {
                let play_index = i;
                list = list.child(
                    row()
                        .key(format!("dl-{i}"))
                        .h(32.0)
                        .px(8.0)
                        .center_y()
                        .on_press(move |s: &mut State| {
                            if !s.download_tracks.is_empty() {
                                session::play_tracks(s.download_tracks.clone(), play_index);
                            }
                        })
                        .child(text(title).font(FONT_UI).color(k.c.text_base)),
                );
            }
            if let Some(footer) = more_footer(k, s.download_titles.len().saturating_sub(shown)) {
                list = list.child(footer);
            }
            list
        }
        Nav::Stats => col().gap(6.0).child(
            text(&s.stats_text)
                .font(FONT_UI)
                .color(k.c.text_base),
        ),
        Nav::Settings => col()
            .gap(8.0)
            .child(text("Settings live in ~/.youtube-music-cli/config.json").font(FONT_UI).color(k.c.text_muted))
            .child(
                text(format!(
                    "Theme {} · volume {:.0} · shuffle {} · repeat {}",
                    s.theme,
                    s.volume,
                    s.shuffle,
                    s.repeat.as_str()
                ))
                .font(FONT_UI)
                .color(k.c.text_base),
            )
            .child(
                text(match s.sleep_left {
                    Some(secs) => format!("Sleep timer: {}m left", secs / 60),
                    None => "Sleep timer: off".into(),
                })
                .font(FONT_UI)
                .color(k.c.text_muted),
            )
            .child(
                Button::new("Sleep 15m")
                    .on_press(|s: &mut State| {
                        let _ = store::sleep_arm_minutes(15);
                        s.sleep_left = Some(15 * 60);
                    })
                    .build(k)
                    .key("btn-sleep"),
            )
            .child(
                text("Sign in with `ymc login --cookies-file cookies.txt`.")
                    .font(FONT_UI)
                    .color(k.c.text_muted),
            ),
        Nav::Chat => col()
            .gap(8.0)
            .child(
                row()
                    .gap(8.0)
                    .center_y()
                    .child(
                        TextInput::new(&s.chat_prompt)
                            .placeholder("Ask for a playlist")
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

fn player_bar(s: &State, k: &Kit) -> El {
    let now = s
        .current
        .as_ref()
        .map(|t| format!("{} — {}", t.title, t.artist_names()))
        .unwrap_or_else(|| "Nothing playing".into());
    let progress = if s.duration > 0.0 {
        (s.progress / s.duration).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };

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
                .child(text(now).font(FONT_UI).color(k.c.text_muted))
                .child(spacer())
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
                    Button::new("Favorite")
                        .on_press(|s: &mut State| {
                            if let Some(track) = s.current.clone() {
                                session::toggle_favorite(&track);
                                s.favorites = store::FavoritesStore::open().load().unwrap_or_default();
                            }
                        })
                        .build(k)
                        .key("btn-fav"),
                )
                .child(spacer())
                .child(
                    Slider::new("volume", s.volume)
                        .range(0.0..=100.0)
                        .on_change(|_s: &mut State, value, _done| session::set_volume(value))
                        .build(k)
                        .key("volume")
                        .label("Volume"),
                ),
        )
        .child(Progress::new(Some(progress)).build(k).key("progress"))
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
        .child(text(crate::TITLE).font(FONT_MD).color(k.c.text_base))
        .child(spacer())
        .child(album_thumb(s, k, "album-art"));

    let hairline = el().w_full().h(1.0).fill(k.c.border_muted);

    let sidebar = col()
        .key("sidebar")
        .w(SIDEBAR_W)
        .h_full()
        .padding(8.0)
        .gap(4.0)
        .fill(k.c.bg_base)
        .child(nav_item(k, "Home", "nav-home", s.nav == 0, 0))
        .child(nav_item(k, "Search", "nav-search", s.nav == 1, 1))
        .child(nav_item(k, "Queue", "nav-queue", s.nav == 2, 2))
        .child(nav_item(k, "Favorites", "nav-favorites", s.nav == 3, 3))
        .child(nav_item(k, "History", "nav-history", s.nav == 4, 4))
        .child(nav_item(k, "Lyrics", "nav-lyrics", s.nav == 5, 5))
        .child(nav_item(k, "Radio", "nav-radio", s.nav == 6, 6))
        .child(nav_item(k, "Downloads", "nav-downloads", s.nav == 7, 7))
        .child(nav_item(k, "Stats", "nav-stats", s.nav == 8, 8))
        .child(nav_item(k, "Settings", "nav-settings", s.nav == 9, 9))
        .child(nav_item(k, "Chat", "nav-chat", s.nav == 10, 10));

    let queue_pane = col()
        .key("queue-pane")
        .w(240.0)
        .h_full()
        .padding(10.0)
        .gap(6.0)
        .fill(k.c.bg_base)
        .child(text("Queue").font(FONT_UI_SEMIBOLD).color(k.c.text_base))
        .child({
            let mut list = col().gap(2.0);
            for (i, track) in s.queue.iter().take(20).enumerate() {
                list = list.child(
                    text(format!("{}. {}", i + 1, track.title))
                        .font(FONT_UI)
                        .color(if i == s.queue_position {
                            k.c.text_base
                        } else {
                            k.c.text_muted
                        }),
                );
            }
            list
        });

    let content = col()
        .key("content")
        .grow(1.0)
        .min_h(0.0)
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

    let body = row()
        .key("body")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .clip_soft(0.0)
        .child(sidebar)
        .child(el().w(1.0).h_full().fill(k.c.border_muted))
        .child(content)
        .child(el().w(1.0).h_full().fill(k.c.border_muted))
        .child(queue_pane);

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
        .child(player_bar(s, k))
}
