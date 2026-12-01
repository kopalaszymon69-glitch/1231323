//! "Teraz gra": tytuł i wykonawca z Spotify, YouTube w przeglądarce i innych
//! odtwarzaczy – przez systemowy panel multimediów Windows (GSMTC).
//! Sprawdzane w osobnym wątku co 2 s; do okna trafia tylko zmiana.

use std::sync::atomic::{AtomicBool, Ordering};
use windows::Media::Control::{GlobalSystemMediaTransportControlsSessionManager as Manager, GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

static RUNNING: AtomicBool = AtomicBool::new(false);
static ENABLED: AtomicBool = AtomicBool::new(false);

/// Co teraz gra: (wykonawca, tytuł) – tylko gdy faktycznie odtwarza.
fn now_playing(mgr: &Manager) -> Option<(String, String)> {
    let s = mgr.GetCurrentSession().ok()?;
    let playing = s.GetPlaybackInfo().ok()?.PlaybackStatus().ok()? == Status::Playing;
    if !playing {
        return None;
    }
    let p = s.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
    let title = p.Title().map(|h| h.to_string()).unwrap_or_default();
    let artist = p.Artist().map(|h| h.to_string()).unwrap_or_default();
    if title.trim().is_empty() {
        return None;
    }
    Some((artist, title))
}

/// Włącza/wyłącza śledzenie; przy pierwszym włączeniu startuje wątek.
/// Zmiany trafiają do `hwnd` jako `msg` (LPARAM = Box<Option<(wykonawca, tytuł)>>).
pub fn watch(enabled: bool, hwnd: HWND, msg: u32) {
    ENABLED.store(enabled, Ordering::Relaxed);
    if !enabled || RUNNING.swap(true, Ordering::Relaxed) {
        return;
    }
    let h = hwnd.0 as isize;
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let mut mgr: Option<Manager> = None;
        let mut last: Option<Option<(String, String)>> = None;
        loop {
            if !ENABLED.load(Ordering::Relaxed) {
                last = None;
                std::thread::sleep(std::time::Duration::from_secs(3));
                continue;
            }
            if mgr.is_none() {
                mgr = Manager::RequestAsync().ok().and_then(|op| op.join().ok());
            }
            let cur = mgr.as_ref().and_then(now_playing);
            if last.as_ref() != Some(&cur) {
                let p = Box::into_raw(Box::new(cur.clone())) as isize;
                unsafe {
                    if PostMessageW(Some(HWND(h as *mut _)), msg, WPARAM(0), LPARAM(p)).is_err() {
                        drop(Box::from_raw(p as *mut Option<(String, String)>));
                    }
                }
                last = Some(cur);
            }
            // Bez dostępu do panelu multimediów (stary Windows) – rzadziej.
            std::thread::sleep(std::time::Duration::from_secs(if mgr.is_some() { 2 } else { 30 }));
        }
    });
}
