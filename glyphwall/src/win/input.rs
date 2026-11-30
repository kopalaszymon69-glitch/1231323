//! Małe okno do wpisania tekstu (np. własny napis na tapecie).

use super::util::wide;
use std::cell::RefCell;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS: PCWSTR = w!("GlyphwallInput");
const ID_EDIT: usize = 10;
const ID_OK: usize = 11;
const ID_CANCEL: usize = 12;

struct State {
    hwnd: HWND,
    edit: HWND,
    font: HFONT,
    on_ok: fn(String),
}

thread_local! {
    static ST: RefCell<Option<State>> = const { RefCell::new(None) };
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_COMMAND => {
            match wp.0 & 0xFFFF {
                ID_OK => {
                    let r = ST.with(|s| {
                        let b = s.borrow();
                        let st = b.as_ref()?;
                        let n = GetWindowTextLengthW(st.edit).max(0) as usize;
                        let mut buf = vec![0u16; n + 1];
                        let k = GetWindowTextW(st.edit, &mut buf).max(0) as usize;
                        Some((String::from_utf16_lossy(&buf[..k]).replace("\r\n", "\n"), st.on_ok))
                    });
                    let _ = DestroyWindow(hwnd);
                    if let Some((t, f)) = r {
                        f(t);
                    }
                }
                ID_CANCEL => {
                    let _ = DestroyWindow(hwnd);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_CTLCOLORSTATIC => LRESULT(GetSysColorBrush(COLOR_WINDOW).0 as isize),
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            if let Some(st) = ST.with(|s| s.borrow_mut().take()) {
                let _ = DeleteObject(st.font.into());
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

pub fn register_class() {
    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: hinst.into(),
            lpszClassName: CLASS,
            hIcon: LoadIconW(Some(hinst.into()), PCWSTR(1 as _)).unwrap_or_default(),
            hbrBackground: GetSysColorBrush(COLOR_WINDOW),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        };
        RegisterClassW(&wc);
    }
}

/// Pokazuje okno z polem tekstowym; po "OK" wywołuje `on_ok(tekst)`.
pub fn ask(title: &str, prompt: &str, initial: &str, on_ok: fn(String)) {
    if let Some(h) = ST.with(|s| s.borrow().as_ref().map(|st| st.hwnd)) {
        unsafe {
            let _ = DestroyWindow(h);
        }
    }
    unsafe {
        let hm = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let (mut dx, mut dy) = (96u32, 96u32);
        let _ = GetDpiForMonitor(hm, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let sc = dx as f32 / 96.0;
        let s = |v: i32| (v as f32 * sc).round() as i32;
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(hm, &mut mi);
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU;
        let (cw, ch) = (s(420), s(200));
        let mut r = RECT { left: 0, top: 0, right: cw, bottom: ch };
        let _ = AdjustWindowRectEx(&mut r, style, false, WINDOW_EX_STYLE(0));
        let (ww, wh) = (r.right - r.left, r.bottom - r.top);
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let t = wide(title);
        let Ok(hwnd) = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS,
            PCWSTR(t.as_ptr()),
            style,
            (mi.rcWork.left + mi.rcWork.right - ww) / 2,
            (mi.rcWork.top + mi.rcWork.bottom - wh) / 2,
            ww,
            wh,
            None,
            None,
            Some(hinst.into()),
            None,
        ) else {
            return;
        };
        let face = wide("Segoe UI");
        let font = CreateFontW(
            -s(13),
            0,
            0,
            0,
            FW_NORMAL.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_TT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            0,
            PCWSTR(face.as_ptr()),
        );
        let mk = |class: PCWSTR, text: &str, ex: WINDOW_EX_STYLE, st: WINDOW_STYLE, x: i32, y: i32, w: i32, h: i32, id: usize| -> HWND {
            let tw = wide(text);
            let h = CreateWindowExW(ex, class, PCWSTR(tw.as_ptr()), WS_CHILD | WS_VISIBLE | st, x, y, w, h, Some(hwnd), Some(HMENU(id as *mut _)), Some(hinst.into()), None)
                .unwrap_or_default();
            SendMessageW(h, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
            h
        };
        mk(w!("STATIC"), prompt, WINDOW_EX_STYLE(0), WINDOW_STYLE(0), s(14), s(12), cw - s(28), s(22), 0);
        let es = WINDOW_STYLE((ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32) | WS_VSCROLL | WS_TABSTOP;
        let edit = mk(w!("EDIT"), &initial.replace('\n', "\r\n"), WS_EX_CLIENTEDGE, es, s(14), s(38), cw - s(28), s(100), ID_EDIT);
        mk(w!("BUTTON"), "OK", WINDOW_EX_STYLE(0), WINDOW_STYLE(BS_DEFPUSHBUTTON as u32) | WS_TABSTOP, cw - s(214), ch - s(46), s(96), s(30), ID_OK);
        mk(w!("BUTTON"), "Cancel", WINDOW_EX_STYLE(0), WINDOW_STYLE(BS_PUSHBUTTON as u32) | WS_TABSTOP, cw - s(110), ch - s(46), s(96), s(30), ID_CANCEL);
        ST.with(|st| *st.borrow_mut() = Some(State { hwnd, edit, font, on_ok }));
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(edit));
    }
}
