//! Best-effort Windows desktop integration. Failures are ignored so playback still works.

pub fn notify(title: &str, body: &str) {
    let _ = notify_rust::Notification::new()
        .summary("YouTube Music")
        .body(&format!("{title} — {body}"))
        .show();
}

pub fn set_now_playing(title: &str, artist: &str) {
    #[cfg(windows)]
    {
        start_media_keys();
        crate::smtc::update(title, artist, true);
    }
    #[cfg(not(windows))]
    {
        let _ = (title, artist);
    }
}

pub fn start_desktop_integration() {
    #[cfg(windows)]
    {
        start_media_keys();
        crate::smtc::ensure();
    }
}

#[cfg(windows)]
pub fn media_keys_supported() -> bool {
    true
}

#[cfg(not(windows))]
pub fn media_keys_supported() -> bool {
    false
}

#[cfg(windows)]
fn start_media_keys() {
    use std::sync::Once;
    static START: Once = Once::new();
    START.call_once(|| {
        std::thread::Builder::new()
            .name("ymc-media-keys".into())
            .spawn(media_key_loop)
            .ok();
    });
}

#[cfg(windows)]
fn media_key_loop() {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        HOT_KEY_MODIFIERS, MOD_NOREPEAT, RegisterHotKey, VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE,
        VK_MEDIA_PREV_TRACK,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetMessageW, MSG, WM_HOTKEY};

    unsafe {
        let _ = RegisterHotKey(
            None,
            1,
            HOT_KEY_MODIFIERS(MOD_NOREPEAT.0),
            VK_MEDIA_PLAY_PAUSE.0 as u32,
        );
        let _ = RegisterHotKey(
            None,
            2,
            HOT_KEY_MODIFIERS(MOD_NOREPEAT.0),
            VK_MEDIA_NEXT_TRACK.0 as u32,
        );
        let _ = RegisterHotKey(
            None,
            3,
            HOT_KEY_MODIFIERS(MOD_NOREPEAT.0),
            VK_MEDIA_PREV_TRACK.0 as u32,
        );
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).into() {
            if msg.message == WM_HOTKEY {
                match msg.wParam.0 as i32 {
                    1 => {
                        let _ = crate::PlayerSession::new(
                            store::ConfigStore::open()
                                .map(|s| s.config)
                                .unwrap_or_default(),
                        )
                        .toggle_pause();
                    }
                    2 => {
                        let _ = crate::PlayerSession::new(
                            store::ConfigStore::open()
                                .map(|s| s.config)
                                .unwrap_or_default(),
                        )
                        .skip();
                    }
                    3 => {
                        let _ = crate::PlayerSession::new(
                            store::ConfigStore::open()
                                .map(|s| s.config)
                                .unwrap_or_default(),
                        )
                        .back();
                    }
                    _ => {}
                }
            }
        }
    }
}
