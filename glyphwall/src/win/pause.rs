//! Automatyczna pauza animacji: gra/aplikacja na pełnym ekranie, pulpit
//! zasłonięty oknem, zablokowany ekran, wyłączony monitor, praca na baterii.

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN};
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Flags {
    pub manual: bool,
    pub locked: bool,
    pub display_off: bool,
    pub battery: bool,
    pub fullscreen: bool,
}

pub fn on_battery() -> bool {
    let mut st = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut st).is_ok() && st.ACLineStatus == 0 }
}

fn class_of(h: HWND) -> String {
    let mut buf = [0u16; 64];
    let n = unsafe { GetClassNameW(h, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

fn is_shell(h: HWND) -> bool {
    matches!(class_of(h).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "GlyphwallSurface" | "GlyphwallMain")
}

fn cloaked(h: HWND) -> bool {
    let mut v: u32 = 0;
    unsafe { DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut v as *mut _ as *mut _, 4).is_ok() && v != 0 }
}

/// Okno, które naprawdę coś zasłania (widoczne, nie zminimalizowane,
/// nie przezroczysta nakładka typu licznik FPS).
fn is_solid(h: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() || cloaked(h) || is_shell(h) {
            return false;
        }
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        if ex & WS_EX_TRANSPARENT.0 != 0 || ex & WS_EX_NOACTIVATE.0 != 0 {
            return false;
        }
        if ex & WS_EX_LAYERED.0 != 0 {
            // Okna warstwowe to często przezroczyste nakładki innych programów
            // (Discord, NVIDIA, Steam, RGB…). Liczy się tylko wyraźnie nieprzezroczyste.
            let (mut key, mut alpha, mut flags) = (COLORREF(0), 0u8, LAYERED_WINDOW_ATTRIBUTES_FLAGS(0));
            if GetLayeredWindowAttributes(h, Some(&mut key), Some(&mut alpha), Some(&mut flags)).is_err() {
                return false;
            }
            if flags.0 & LWA_COLORKEY.0 != 0 || (flags.0 & LWA_ALPHA.0 != 0 && alpha < 200) {
                return false;
            }
        }
        true
    }
}

/// Opis okna do dziennika: klasa i tytuł.
fn describe(h: HWND) -> String {
    let mut buf = [0u16; 80];
    let n = unsafe { GetWindowTextW(h, &mut buf) }.max(0) as usize;
    format!("{} \"{}\"", class_of(h), String::from_utf16_lossy(&buf[..n]))
}

fn area(r: &RECT) -> i64 {
    ((r.right - r.left).max(0) as i64) * ((r.bottom - r.top).max(0) as i64)
}

fn intersect(a: &RECT, b: &RECT) -> RECT {
    RECT { left: a.left.max(b.left), top: a.top.max(b.top), right: a.right.min(b.right), bottom: a.bottom.min(b.bottom) }
}

/// Czy na pierwszym planie jest gra / prezentacja / okno pełnoekranowe
/// (z powodem do dziennika).
pub fn fullscreen_reason() -> Option<String> {
    unsafe {
        if let Ok(st) = SHQueryUserNotificationState() {
            if st == QUNS_RUNNING_D3D_FULL_SCREEN || st == QUNS_PRESENTATION_MODE {
                return Some(format!("Windows notification state {}", st.0));
            }
        }
        let fg = GetForegroundWindow();
        if fg.is_invalid() || fg == GetShellWindow() || !is_solid(fg) {
            return None;
        }
        let mut wr = RECT::default();
        if GetWindowRect(fg, &mut wr).is_err() {
            return None;
        }
        let hm = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(hm, &mut mi).as_bool() {
            return None;
        }
        let m = mi.rcMonitor;
        (wr.left <= m.left && wr.top <= m.top && wr.right >= m.right && wr.bottom >= m.bottom).then(|| format!("full-screen window {}", describe(fg)))
    }
}

/// Dla każdego prostokąta (monitora): czy jakieś okno zakrywa ≥ 95% jego
/// obszaru roboczego (np. okno zmaksymalizowane).
/// Dla każdego monitora: opis okna, które go zasłania (albo None).
pub fn covered_by(rects: &[RECT]) -> Vec<Option<String>> {
    struct Acc {
        work: Vec<RECT>,
        hit: Vec<Option<String>>,
    }
    unsafe extern "system" fn cb(h: HWND, lp: LPARAM) -> windows::core::BOOL {
        let acc = &mut *(lp.0 as *mut Acc);
        if is_solid(h) {
            let mut r = RECT::default();
            if GetWindowRect(h, &mut r).is_ok() {
                for (i, w) in acc.work.iter().enumerate() {
                    if acc.hit[i].is_none() && area(&intersect(&r, w)) * 100 >= area(w) * 95 {
                        acc.hit[i] = Some(describe(h));
                    }
                }
            }
        }
        true.into()
    }
    let work: Vec<RECT> = rects
        .iter()
        .map(|r| unsafe {
            let hm = MonitorFromRect(r, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            if GetMonitorInfoW(hm, &mut mi).as_bool() {
                // Dla tapety rozciągniętej: obszar roboczy przycięty do prostokąta.
                let wk = intersect(&mi.rcWork, r);
                if area(&wk) > 0 {
                    return wk;
                }
            }
            *r
        })
        .collect();
    let mut acc = Acc { hit: vec![None; work.len()], work };
    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut acc as *mut _ as isize));
    }
    acc.hit
}
