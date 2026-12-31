//! Best-effort Windows SMTC. Failures are ignored so playback still works.

#![cfg(windows)]

use std::sync::{Mutex, OnceLock};
use windows::Media::{
    MediaPlaybackStatus, SystemMediaTransportControls, SystemMediaTransportControlsButton,
    SystemMediaTransportControlsButtonPressedEventArgs,
};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, GetForegroundWindow};
use windows::core::{HSTRING, factory};

fn cell() -> &'static Mutex<Option<SystemMediaTransportControls>> {
    static CELL: OnceLock<Mutex<Option<SystemMediaTransportControls>>> = OnceLock::new();
    CELL.get_or_init(|| Mutex::new(None))
}

pub fn ensure() {
    let mut slot = cell().lock().expect("smtc");
    if slot.is_some() {
        return;
    }
    if let Ok(controls) = controls_for_hwnd(find_hwnd()) {
        let _ = controls.SetIsEnabled(true);
        let _ = controls.SetIsPlayEnabled(true);
        let _ = controls.SetIsPauseEnabled(true);
        let _ = controls.SetIsNextEnabled(true);
        let _ = controls.SetIsPreviousEnabled(true);
        let _ = controls.ButtonPressed(&windows::Foundation::TypedEventHandler::<
            SystemMediaTransportControls,
            SystemMediaTransportControlsButtonPressedEventArgs,
        >::new(|_, args| {
            let Some(args) = args.as_ref() else {
                return Ok(());
            };
            match args.Button()? {
                SystemMediaTransportControlsButton::Play
                | SystemMediaTransportControlsButton::Pause => {
                    let session = crate::PlayerSession::new(
                        store::ConfigStore::open()
                            .map(|s| s.config)
                            .unwrap_or_default(),
                    );
                    let _ = session.toggle_pause();
                }
                SystemMediaTransportControlsButton::Next => {
                    let session = crate::PlayerSession::new(
                        store::ConfigStore::open()
                            .map(|s| s.config)
                            .unwrap_or_default(),
                    );
                    let _ = session.skip();
                }
                SystemMediaTransportControlsButton::Previous => {
                    let session = crate::PlayerSession::new(
                        store::ConfigStore::open()
                            .map(|s| s.config)
                            .unwrap_or_default(),
                    );
                    let _ = session.back();
                }
                _ => {}
            }
            Ok(())
        }));
        *slot = Some(controls);
    }
}

pub fn update(title: &str, artist: &str, playing: bool) {
    ensure();
    let slot = cell().lock().expect("smtc");
    let Some(controls) = slot.as_ref() else {
        return;
    };
    let status = if playing {
        MediaPlaybackStatus::Playing
    } else {
        MediaPlaybackStatus::Paused
    };
    let _ = controls.SetPlaybackStatus(status);
    if let Ok(updater) = controls.DisplayUpdater() {
        let _ = updater.SetAppMediaId(&HSTRING::from("youtube-music-cli-rune"));
        if let Ok(music) = updater.MusicProperties() {
            let _ = music.SetTitle(&HSTRING::from(title));
            let _ = music.SetArtist(&HSTRING::from(artist));
        }
        let _ = updater.Update();
    }
}

fn find_hwnd() -> HWND {
    unsafe {
        match FindWindowW(None, &HSTRING::from("YouTube Music")) {
            Ok(named) if !named.0.is_null() => named,
            _ => GetForegroundWindow(),
        }
    }
}

fn controls_for_hwnd(hwnd: HWND) -> windows::core::Result<SystemMediaTransportControls> {
    let interop: ISystemMediaTransportControlsInterop =
        factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
    unsafe { interop.GetForWindow(hwnd) }
}
