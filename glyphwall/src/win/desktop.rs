//! Umieszczanie okna animacji między tapetą a ikonami pulpitu.
//!
//! * Windows 10 i Windows 11 do 23H2: po wiadomości 0x052C do okna `Progman`
//!   Eksplorator tworzy osobne okno `WorkerW` za ikonami – nasze okno staje
//!   się jego dzieckiem.
//! * Windows 11 24H2 i nowsze: `WorkerW` jest dzieckiem `Progman`. Nasze okno
//!   musi być oknem warstwowym (layered), dzieckiem `Progman`, położonym
//!   tuż pod warstwą ikon (`SHELLDLL_DefView`).

use super::util::log;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Layout {
    /// Klasyczny układ: dziecko osobnego `WorkerW`.
    Classic,
    /// Windows 11 24H2+: warstwowe dziecko `Progman` pod `SHELLDLL_DefView`.
    Raised,
}

#[derive(Clone, Copy, Debug)]
pub struct Host {
    pub parent: HWND,
    pub defview: Option<HWND>,
    pub layout: Layout,
}

unsafe fn find(parent: Option<HWND>, after: Option<HWND>, class: PCWSTR) -> Option<HWND> {
    FindWindowExW(parent, after, class, PCWSTR::null()).ok().filter(|h| !h.is_invalid())
}

/// Znajduje okno, pod którym rysujemy (tworzy je wiadomością 0x052C).
pub fn find_host() -> Option<Host> {
    unsafe {
        let progman = find(None, None, w!("Progman"))?;
        for (wp, lp) in [(0xD, 1), (0, 0)] {
            let mut res = 0usize;
            SendMessageTimeoutW(progman, 0x052C, WPARAM(wp), LPARAM(lp), SMTO_NORMAL, 1000, Some(&mut res));
            // Windows 11 24H2+: WorkerW i ikony są dziećmi Progman.
            if let Some(defview) = find(Some(progman), None, w!("SHELLDLL_DefView")) {
                if find(Some(progman), None, w!("WorkerW")).is_some() {
                    log("Pulpit: układ Windows 11 24H2+ (Progman)");
                    return Some(Host { parent: progman, defview: Some(defview), layout: Layout::Raised });
                }
            }
            // Układ klasyczny: WorkerW leżący zaraz za oknem z ikonami.
            let mut found: Option<HWND> = None;
            unsafe extern "system" fn cb(h: HWND, lp: LPARAM) -> windows::core::BOOL {
                let out = &mut *(lp.0 as *mut Option<HWND>);
                if FindWindowExW(Some(h), None, w!("SHELLDLL_DefView"), PCWSTR::null()).is_ok_and(|d| !d.is_invalid()) {
                    if let Ok(wk) = FindWindowExW(None, Some(h), w!("WorkerW"), PCWSTR::null()) {
                        if !wk.is_invalid() {
                            *out = Some(wk);
                            return false.into();
                        }
                    }
                }
                true.into()
            }
            let _ = EnumWindows(Some(cb), LPARAM(&mut found as *mut _ as isize));
            if let Some(wk) = found {
                log("Pulpit: układ klasyczny (WorkerW)");
                return Some(Host { parent: wk, defview: None, layout: Layout::Classic });
            }
        }
        log("Pulpit: nie znaleziono okna WorkerW");
        None
    }
}

/// Wstawia okno `hwnd` za ikony pulpitu na pozycji `rect` (współrzędne ekranu).
pub fn attach(hwnd: HWND, host: &Host, rect: RECT) -> bool {
    unsafe {
        if host.layout == Layout::Raised {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | WS_EX_LAYERED.0 as isize);
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
        }
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        SetWindowLongPtrW(hwnd, GWL_STYLE, (style & !(WS_POPUP.0 as isize)) | (WS_CHILD.0 | WS_CLIPSIBLINGS.0) as isize);
        if SetParent(hwnd, Some(host.parent)).is_err() {
            log("SetParent nie powiódł się");
            return false;
        }
        let mut pt = POINT { x: rect.left, y: rect.top };
        let _ = ScreenToClient(host.parent, &mut pt);
        let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
        let after = match host.layout {
            Layout::Raised => host.defview,
            Layout::Classic => Some(HWND_TOP),
        };
        let _ = SetWindowPos(hwnd, after, pt.x, pt.y, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        GetParent(hwnd).is_ok_and(|p| p == host.parent)
    }
}

/// Odświeża pulpit po zamknięciu animacji (żeby wróciła zwykła tapeta).
pub fn refresh(host: &Host) {
    unsafe {
        let _ = RedrawWindow(Some(host.parent), None, None, RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_UPDATENOW);
    }
}
