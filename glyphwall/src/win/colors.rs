//! Okno „Kolory tapety”: lista elementów bieżącej tapety z próbkami kolorów.
//! Kliknięcie próbki otwiera systemowy wybór koloru; zmiana działa od razu.

use super::util::{trim_memory, wide};
use crate::color::{to_colorref, from_colorref, to_hex};
use std::cell::RefCell;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::Dialogs::*;
use windows::Win32::UI::Controls::DRAWITEMSTRUCT;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS: PCWSTR = w!("GlyphwallColors");
const ID_SWATCH: usize = 1000;
const ID_RESET: usize = 2000;
const ID_CLOSE: usize = 2001;

pub struct Entry {
    pub id: String,
    pub name: String,
    pub color: u32,
    pub default: u32,
}

/// Wywoływane po zmianie: (klucz tapety, id koloru, nowy kolor; None = przywróć domyślne wszystkie).
pub type OnChange = fn(String, String, Option<u32>);

struct State {
    hwnd: HWND,
    key: String,
    entries: Vec<Entry>,
    swatches: Vec<HWND>,
    hex: Vec<HWND>,
    on_change: OnChange,
    font: HFONT,
    custom: [COLORREF; 16],
}

thread_local! {
    static ST: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn set_text(h: HWND, s: &str) {
    let t = wide(s);
    unsafe {
        let _ = SetWindowTextW(h, PCWSTR(t.as_ptr()));
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_DRAWITEM => {
            let di = &*(lp.0 as *const DRAWITEMSTRUCT);
            let id = di.CtlID as usize;
            let col = ST.with(|s| s.borrow().as_ref().and_then(|st| st.entries.get(id.wrapping_sub(ID_SWATCH)).map(|e| e.color)));
            if let Some(c) = col {
                let frame = CreateSolidBrush(COLORREF(0x606060));
                FillRect(di.hDC, &di.rcItem, frame);
                let _ = DeleteObject(frame.into());
                let mut r = di.rcItem;
                r.left += 2;
                r.top += 2;
                r.right -= 2;
                r.bottom -= 2;
                let br = CreateSolidBrush(COLORREF(to_colorref(c)));
                FillRect(di.hDC, &r, br);
                let _ = DeleteObject(br.into());
            }
            LRESULT(1)
        }
        WM_COMMAND => {
            let id = (wp.0 & 0xFFFF) as usize;
            match id {
                ID_CLOSE => {
                    let _ = DestroyWindow(hwnd);
                }
                ID_RESET => {
                    let cb = ST.with(|s| {
                        let mut b = s.borrow_mut();
                        let st = b.as_mut()?;
                        for (i, e) in st.entries.iter_mut().enumerate() {
                            e.color = e.default;
                            let _ = InvalidateRect(Some(st.swatches[i]), None, true);
                            set_text(st.hex[i], &to_hex(e.color));
                        }
                        Some((st.on_change, st.key.clone()))
                    });
                    if let Some((f, key)) = cb {
                        f(key, String::new(), None);
                    }
                }
                i if (ID_SWATCH..ID_SWATCH + 64).contains(&i) => {
                    let idx = i - ID_SWATCH;
                    // Okno wyboru koloru (bez blokowania stanu na czas wyboru).
                    let start = ST.with(|s| s.borrow().as_ref().and_then(|st| st.entries.get(idx).map(|e| (e.color, st.custom))));
                    if let Some((c, mut custom)) = start {
                        let mut cc = CHOOSECOLORW {
                            lStructSize: std::mem::size_of::<CHOOSECOLORW>() as u32,
                            hwndOwner: hwnd,
                            rgbResult: COLORREF(to_colorref(c)),
                            lpCustColors: custom.as_mut_ptr(),
                            Flags: CC_RGBINIT | CC_FULLOPEN | CC_ANYCOLOR,
                            ..Default::default()
                        };
                        if ChooseColorW(&mut cc).as_bool() {
                            let nc = from_colorref(cc.rgbResult.0);
                            let cb = ST.with(|s| {
                                let mut b = s.borrow_mut();
                                let st = b.as_mut()?;
                                st.custom = custom;
                                let e = st.entries.get_mut(idx)?;
                                e.color = nc;
                                let _ = InvalidateRect(Some(st.swatches[idx]), None, true);
                                set_text(st.hex[idx], &to_hex(nc));
                                Some((st.on_change, st.key.clone(), e.id.clone()))
                            });
                            if let Some((f, key, slot)) = cb {
                                f(key, slot, Some(nc));
                            }
                        }
                    }
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_CTLCOLORSTATIC => {
            // Jasne tło napisów jak w oknie.
            LRESULT(GetSysColorBrush(COLOR_WINDOW).0 as isize)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            let st = ST.with(|s| s.borrow_mut().take());
            if let Some(st) = st {
                let _ = DeleteObject(st.font.into());
            }
            trim_memory();
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

pub fn register_class() {
    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let icon = LoadIconW(Some(hinst.into()), PCWSTR(1 as _)).unwrap_or_default();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: hinst.into(),
            lpszClassName: CLASS,
            hIcon: icon,
            hbrBackground: GetSysColorBrush(COLOR_WINDOW),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        };
        RegisterClassW(&wc);
    }
}

/// Otwiera okno kolorów (zamyka poprzednie).
pub fn open(title: &str, key: String, entries: Vec<Entry>, on_change: OnChange) {
    close();
    unsafe {
        let hm = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let (mut dx, mut dy) = (96u32, 96u32);
        let _ = GetDpiForMonitor(hm, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let sc = dx as f32 / 96.0;
        let s = |v: i32| (v as f32 * sc).round() as i32;
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(hm, &mut mi);

        let n = entries.len() as i32;
        let (cw, ch) = (s(380), s(70) + n * s(34) + s(50));
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let mut r = RECT { left: 0, top: 0, right: cw, bottom: ch };
        let _ = AdjustWindowRectEx(&mut r, style, false, WINDOW_EX_STYLE(0));
        let (ww, wh) = (r.right - r.left, r.bottom - r.top);
        let x = (mi.rcWork.left + mi.rcWork.right - ww) / 2;
        let y = (mi.rcWork.top + mi.rcWork.bottom - wh) / 2;
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let t = wide(&format!("Kolory – {title}"));
        let Ok(hwnd) = CreateWindowExW(WINDOW_EX_STYLE(0), CLASS, PCWSTR(t.as_ptr()), style, x, y, ww, wh, None, None, Some(hinst.into()), None) else {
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
        let mk = |class: PCWSTR, text: &str, st: WINDOW_STYLE, x: i32, y: i32, w: i32, h: i32, id: usize| -> HWND {
            let tw = wide(text);
            let h = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                PCWSTR(tw.as_ptr()),
                WS_CHILD | WS_VISIBLE | st,
                x,
                y,
                w,
                h,
                Some(hwnd),
                Some(HMENU(id as *mut _)),
                Some(hinst.into()),
                None,
            )
            .unwrap_or_default();
            SendMessageW(h, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
            h
        };
        let info = if entries.is_empty() {
            "Ta tapeta nie ma kolorów do zmiany."
        } else {
            "Kliknij kolorowy prostokąt, żeby zmienić kolor. Zmiana działa od razu."
        };
        mk(w!("STATIC"), info, WINDOW_STYLE(0), s(16), s(14), cw - s(32), s(40), 0);
        let mut swatches = Vec::new();
        let mut hex = Vec::new();
        for (i, e) in entries.iter().enumerate() {
            let y = s(62) + i as i32 * s(34);
            mk(w!("STATIC"), &e.name, WINDOW_STYLE(0x200), s(16), y, s(190), s(26), 0);
            swatches.push(mk(w!("BUTTON"), "", WINDOW_STYLE(BS_OWNERDRAW as u32), s(212), y, s(70), s(26), ID_SWATCH + i));
            hex.push(mk(w!("STATIC"), &to_hex(e.color), WINDOW_STYLE(0x200), s(292), y, s(80), s(26), 0));
        }
        let by = ch - s(42);
        mk(w!("BUTTON"), "Przywróć domyślne", WINDOW_STYLE(BS_PUSHBUTTON as u32), s(16), by, s(160), s(30), ID_RESET);
        mk(w!("BUTTON"), "Zamknij", WINDOW_STYLE(BS_PUSHBUTTON as u32), cw - s(116), by, s(100), s(30), ID_CLOSE);
        ST.with(|st| {
            *st.borrow_mut() = Some(State { hwnd, key, entries, swatches, hex, on_change, font, custom: [COLORREF(0xFFFFFF); 16] })
        });
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }
}

pub fn close() {
    let h = ST.with(|s| s.borrow().as_ref().map(|st| st.hwnd));
    if let Some(h) = h {
        unsafe {
            let _ = DestroyWindow(h);
        }
    }
}
