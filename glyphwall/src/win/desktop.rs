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
    /// Okno, w którym leży animacja (pod ikonami).
    pub parent: HWND,
    pub defview: Option<HWND>,
    /// Okno, w którym leżą ikony (tu trafiają przyciski – nad ikonami).
    pub icons_parent: HWND,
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
                    return Some(Host { parent: progman, defview: Some(defview), icons_parent: progman, layout: Layout::Raised });
                }
            }
            // Układ klasyczny: WorkerW leżący zaraz za oknem z ikonami.
            let mut found: Option<(HWND, HWND, HWND)> = None;
            unsafe extern "system" fn cb(h: HWND, lp: LPARAM) -> windows::core::BOOL {
                let out = &mut *(lp.0 as *mut Option<(HWND, HWND, HWND)>);
                if let Ok(dv) = FindWindowExW(Some(h), None, w!("SHELLDLL_DefView"), PCWSTR::null()) {
                    if !dv.is_invalid() {
                        if let Ok(wk) = FindWindowExW(None, Some(h), w!("WorkerW"), PCWSTR::null()) {
                            if !wk.is_invalid() {
                                *out = Some((wk, h, dv));
                                return false.into();
                            }
                        }
                    }
                }
                true.into()
            }
            let _ = EnumWindows(Some(cb), LPARAM(&mut found as *mut _ as isize));
            if let Some((wk, icons, dv)) = found {
                log("Pulpit: układ klasyczny (WorkerW)");
                return Some(Host { parent: wk, defview: Some(dv), icons_parent: icons, layout: Layout::Classic });
            }
        }
        log("Pulpit: nie znaleziono okna WorkerW");
        None
    }
}

/// Tworzy okno animacji od razu jako dziecko warstwy pulpitu i ustawia je
/// za ikonami na pozycji `rect` (współrzędne ekranu).
pub fn create_surface(host: &Host, rect: RECT, class: PCWSTR) -> Option<HWND> {
    unsafe {
        let hinst = windows::Win32::System::LibraryLoader::GetModuleHandleW(None).unwrap_or_default();
        let mut pt = POINT { x: rect.left, y: rect.top };
        let _ = ScreenToClient(host.parent, &mut pt);
        let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
        // W układzie 24H2 okno MUSI być warstwowe (inaczej DWM go nie pokaże).
        let ex = match host.layout {
            Layout::Raised => WS_EX_LAYERED | WS_EX_NOACTIVATE,
            Layout::Classic => WS_EX_NOACTIVATE,
        };
        let hwnd = CreateWindowExW(
            ex,
            class,
            w!("Glyphwall"),
            WS_CHILD | WS_CLIPSIBLINGS,
            pt.x,
            pt.y,
            w,
            h,
            Some(host.parent),
            None,
            Some(hinst.into()),
            None,
        )
        .ok()?;
        if host.layout == Layout::Raised {
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
            // Kolejność: ikony (DefView) → my → tapeta Windows (WorkerW).
            let _ = SetWindowPos(hwnd, host.defview, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            if let Some(wk) = find(Some(host.parent), None, w!("WorkerW")) {
                let _ = SetWindowPos(wk, Some(hwnd), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        } else {
            let _ = SetWindowPos(hwnd, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
        let _ = ShowWindow(hwnd, SW_SHOWNA);
        log_tree(host);
        Some(hwnd)
    }
}

/// Zapisuje w dzienniku układ okien pulpitu (pomaga w diagnozie).
fn log_tree(host: &Host) {
    unsafe {
        let mut line = format!("Drzewo pulpitu ({:?}):", host.layout);
        let mut c = GetWindow(host.parent, GW_CHILD).ok();
        let mut n = 0;
        while let Some(h) = c.filter(|h| !h.is_invalid()) {
            let mut buf = [0u16; 64];
            let k = GetClassNameW(h, &mut buf).max(0) as usize;
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
            let vis = IsWindowVisible(h).as_bool();
            line.push_str(&format!(" [{} ex={:#x} vis={}]", String::from_utf16_lossy(&buf[..k]), ex, vis));
            c = GetWindow(h, GW_HWNDNEXT).ok();
            n += 1;
            if n > 12 {
                break;
            }
        }
        let pex = GetWindowLongPtrW(host.parent, GWL_EXSTYLE) as u32;
        line.push_str(&format!(" rodzic ex={pex:#x}"));
        log(&line);
    }
}

/// Odświeża pulpit po zamknięciu animacji (żeby wróciła zwykła tapeta).
pub fn refresh(host: &Host) {
    unsafe {
        let _ = RedrawWindow(Some(host.parent), None, None, RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_UPDATENOW);
    }
}
