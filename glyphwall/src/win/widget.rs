//! Przyciski na pulpicie (prawy dolny róg, nad zegarem):
//! ◀ nazwa tapety ▶ · pauza · kolory · menu.
//!
//! Okienko jest dzieckiem warstwy ikon pulpitu – widać je na pulpicie,
//! ale zasłaniają je okna programów (nie przeszkadza w pracy).

use super::desktop::{Host, Layout};
use super::util::{log, wide};
use crate::color::to_colorref;
use std::cell::RefCell;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS: PCWSTR = w!("GlyphwallButtons");

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Btn {
    Prev,
    Next,
    Pause,
    Colors,
    Menu,
}

const BG: u32 = 0x14171B;
const BORDER: u32 = 0x2A3037;
const HOVER: u32 = 0x262C33;
const ICON: u32 = 0xC9D1D9;
const LABEL: u32 = 0x9AA4AE;
const ACCENT: u32 = 0x33FF66;

struct State {
    hwnd: HWND,
    name: String,
    paused: bool,
    hover: Option<Btn>,
    tracking: bool,
    scale: f32,
    w: i32,
    h: i32,
    /// (przycisk, prostokąt)
    rects: Vec<(Btn, RECT)>,
    label: RECT,
    on_click: fn(Btn),
}

thread_local! {
    static ST: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn s(v: f32, scale: f32) -> i32 {
    (v * scale).round() as i32
}

fn layout(st: &mut State, hdc: HDC) {
    let sc = st.scale;
    let pad = s(5.0, sc);
    let b = s(26.0, sc);
    let gap = s(3.0, sc);
    // Szerokość nazwy tapety.
    let font = label_font(sc);
    let old = unsafe { SelectObject(hdc, font.into()) };
    let txt: Vec<u16> = st.name.encode_utf16().collect();
    let mut sz = SIZE::default();
    unsafe {
        let _ = GetTextExtentPoint32W(hdc, &txt, &mut sz);
        SelectObject(hdc, old);
        let _ = DeleteObject(font.into());
    }
    let lw = sz.cx.clamp(s(70.0, sc), s(190.0, sc)) + s(12.0, sc);
    let mut x = pad;
    let y = pad;
    let mut rects = Vec::new();
    let mut put = |btn: Btn, x: &mut i32| {
        rects.push((btn, RECT { left: *x, top: y, right: *x + b, bottom: y + b }));
        *x += b + gap;
    };
    put(Btn::Prev, &mut x);
    let label = RECT { left: x, top: y, right: x + lw, bottom: y + b };
    x += lw + gap;
    put(Btn::Next, &mut x);
    x += s(6.0, sc);
    put(Btn::Pause, &mut x);
    put(Btn::Colors, &mut x);
    put(Btn::Menu, &mut x);
    st.w = x - gap + pad;
    st.h = b + 2 * pad;
    st.rects = rects;
    st.label = label;
}

fn label_font(sc: f32) -> HFONT {
    let face = wide("Segoe UI");
    unsafe {
        CreateFontW(
            -s(12.0, sc),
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
        )
    }
}

unsafe fn fill(hdc: HDC, r: &RECT, c: u32) {
    let br = CreateSolidBrush(COLORREF(to_colorref(c)));
    FillRect(hdc, r, br);
    let _ = DeleteObject(br.into());
}

unsafe fn poly(hdc: HDC, pts: &[POINT], c: u32) {
    let br = CreateSolidBrush(COLORREF(to_colorref(c)));
    let pen = CreatePen(PS_SOLID, 1, COLORREF(to_colorref(c)));
    let ob = SelectObject(hdc, br.into());
    let op = SelectObject(hdc, pen.into());
    let _ = Polygon(hdc, pts);
    SelectObject(hdc, ob);
    SelectObject(hdc, op);
    let _ = DeleteObject(br.into());
    let _ = DeleteObject(pen.into());
}

unsafe fn dot(hdc: HDC, cx: i32, cy: i32, r: i32, c: u32) {
    let br = CreateSolidBrush(COLORREF(to_colorref(c)));
    let pen = CreatePen(PS_SOLID, 1, COLORREF(to_colorref(c)));
    let ob = SelectObject(hdc, br.into());
    let op = SelectObject(hdc, pen.into());
    let _ = Ellipse(hdc, cx - r, cy - r, cx + r + 1, cy + r + 1);
    SelectObject(hdc, ob);
    SelectObject(hdc, op);
    let _ = DeleteObject(br.into());
    let _ = DeleteObject(pen.into());
}

fn paint(st: &State, hdc: HDC) {
    let sc = st.scale;
    unsafe {
        // Rysujemy do bufora w pamięci, potem jednym ruchem na ekran.
        let mem = CreateCompatibleDC(Some(hdc));
        let bmp = CreateCompatibleBitmap(hdc, st.w, st.h);
        let ob = SelectObject(mem, bmp.into());
        fill(mem, &RECT { left: 0, top: 0, right: st.w, bottom: st.h }, BORDER);
        let inner = RECT { left: 1, top: 1, right: st.w - 1, bottom: st.h - 1 };
        fill(mem, &inner, BG);
        for (btn, r) in &st.rects {
            if st.hover == Some(*btn) {
                fill(mem, r, HOVER);
            }
            let (cx, cy) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
            let u = s(5.0, sc);
            let col = if st.hover == Some(*btn) { 0xFFFFFF } else { ICON };
            match btn {
                Btn::Prev => poly(mem, &[POINT { x: cx + u / 2, y: cy - u }, POINT { x: cx + u / 2, y: cy + u }, POINT { x: cx - u, y: cy }], col),
                Btn::Next => poly(mem, &[POINT { x: cx - u / 2, y: cy - u }, POINT { x: cx - u / 2, y: cy + u }, POINT { x: cx + u, y: cy }], col),
                Btn::Pause => {
                    if st.paused {
                        poly(mem, &[POINT { x: cx - u / 2, y: cy - u }, POINT { x: cx - u / 2, y: cy + u }, POINT { x: cx + u, y: cy }], ACCENT);
                    } else {
                        let bw = s(3.0, sc).max(2);
                        fill(mem, &RECT { left: cx - bw - s(1.5, sc), top: cy - u, right: cx - s(1.5, sc), bottom: cy + u }, col);
                        fill(mem, &RECT { left: cx + s(1.5, sc), top: cy - u, right: cx + bw + s(1.5, sc), bottom: cy + u }, col);
                    }
                }
                Btn::Colors => {
                    let rr = s(2.6, sc).max(2);
                    dot(mem, cx - s(4.0, sc), cy + s(2.0, sc), rr, 0xFF5577);
                    dot(mem, cx + s(4.0, sc), cy + s(2.0, sc), rr, 0x33FF66);
                    dot(mem, cx, cy - s(4.0, sc), rr, 0x55AAFF);
                }
                Btn::Menu => {
                    let lw = s(11.0, sc);
                    let th = s(1.6, sc).max(1);
                    for k in -1..=1 {
                        let yy = cy + k * s(4.0, sc);
                        fill(mem, &RECT { left: cx - lw / 2, top: yy - th / 2, right: cx + lw / 2 + 1, bottom: yy - th / 2 + th }, col);
                    }
                }
            }
        }
        // Nazwa tapety.
        let font = label_font(sc);
        let of = SelectObject(mem, font.into());
        SetBkMode(mem, TRANSPARENT);
        SetTextColor(mem, COLORREF(to_colorref(LABEL)));
        let mut txt: Vec<u16> = st.name.encode_utf16().collect();
        let mut lr = st.label;
        DrawTextW(mem, &mut txt, &mut lr, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX);
        SelectObject(mem, of);
        let _ = DeleteObject(font.into());
        let _ = BitBlt(hdc, 0, 0, st.w, st.h, Some(mem), 0, 0, SRCCOPY);
        SelectObject(mem, ob);
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(mem);
    }
}

fn hit(st: &State, x: i32, y: i32) -> Option<Btn> {
    st.rects.iter().find(|(_, r)| x >= r.left && x < r.right && y >= r.top && y < r.bottom).map(|(b, _)| *b)
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let x = (lp.0 & 0xFFFF) as i16 as i32;
    let y = ((lp.0 >> 16) & 0xFFFF) as i16 as i32;
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            ST.with(|s| {
                if let Some(st) = s.borrow().as_ref() {
                    paint(st, hdc);
                }
            });
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_SETCURSOR => {
            if let Ok(c) = LoadCursorW(None, IDC_HAND) {
                SetCursor(Some(c));
            }
            LRESULT(1)
        }
        WM_MOUSEMOVE => {
            ST.with(|s| {
                if let Some(st) = s.borrow_mut().as_mut() {
                    if !st.tracking {
                        let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                        let _ = TrackMouseEvent(&mut t);
                        st.tracking = true;
                    }
                    let h = hit(st, x, y);
                    if h != st.hover {
                        st.hover = h;
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                }
            });
            LRESULT(0)
        }
        0x02A3 => {
            // WM_MOUSELEAVE
            ST.with(|s| {
                if let Some(st) = s.borrow_mut().as_mut() {
                    st.tracking = false;
                    st.hover = None;
                }
            });
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let (b, f) = ST.with(|s| s.borrow().as_ref().map(|st| (hit(st, x, y), st.on_click)).unwrap_or((None, |_| {})));
            if let Some(b) = b {
                f(b);
            }
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            let f = ST.with(|s| s.borrow().as_ref().map(|st| st.on_click));
            if let Some(f) = f {
                f(Btn::Menu);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

pub fn register_class() {
    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hinst.into(), lpszClassName: CLASS, ..Default::default() };
        RegisterClassW(&wc);
    }
}

/// Pokazuje (albo przenosi) przyciski w prawym dolnym rogu głównego monitora.
pub fn show(host: &Host, name: &str, paused: bool, on_click: fn(Btn)) {
    hide();
    unsafe {
        let hm = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(hm, &mut mi).as_bool() {
            return;
        }
        let (mut dx, mut dy) = (96u32, 96u32);
        let _ = GetDpiForMonitor(hm, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let scale = dx as f32 / 96.0;
        let mut st = State {
            hwnd: HWND::default(),
            name: name.to_string(),
            paused,
            hover: None,
            tracking: false,
            scale,
            w: 0,
            h: 0,
            rects: Vec::new(),
            label: RECT::default(),
            on_click,
        };
        let sdc = GetDC(None);
        layout(&mut st, sdc);
        ReleaseDC(None, sdc);
        let margin = s(10.0, scale);
        let mut pt = POINT { x: mi.rcWork.right - st.w - margin, y: mi.rcWork.bottom - st.h - margin };
        let _ = ScreenToClient(host.icons_parent, &mut pt);
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let ex = WS_EX_LAYERED | WS_EX_NOACTIVATE;
        let Ok(hwnd) = CreateWindowExW(
            ex,
            CLASS,
            w!("Glyphwall – przyciski"),
            WS_CHILD | WS_CLIPSIBLINGS,
            pt.x,
            pt.y,
            st.w,
            st.h,
            Some(host.icons_parent),
            None,
            Some(hinst.into()),
            None,
        ) else {
            return;
        };
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 238, LWA_ALPHA);
        let rgn = CreateRoundRectRgn(0, 0, st.w + 1, st.h + 1, s(12.0, scale), s(12.0, scale));
        SetWindowRgn(hwnd, Some(rgn), false);
        // Nad ikonami pulpitu.
        let _ = SetWindowPos(hwnd, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        let _ = ShowWindow(hwnd, SW_SHOWNA);
        st.hwnd = hwnd;
        let _ = host.layout == Layout::Raised;
        // Położenie przycisków na ekranie (dla testów automatycznych).
        let (sx, sy) = (mi.rcWork.right - st.w - margin, mi.rcWork.bottom - st.h - margin);
        let centers: Vec<String> = st
            .rects
            .iter()
            .map(|(b, r)| format!("{:?}={},{}", b, sx + (r.left + r.right) / 2, sy + (r.top + r.bottom) / 2))
            .collect();
        log(&format!("Przyciski: {} {}x{} {}", if IsWindowVisible(hwnd).as_bool() { "widoczne" } else { "ukryte" }, st.w, st.h, centers.join(" ")));
        ST.with(|s| *s.borrow_mut() = Some(st));
    }
}

/// Aktualizuje nazwę tapety i stan pauzy.
pub fn update(name: &str, paused: bool) {
    let hwnd = ST.with(|cell| {
        let mut b = cell.borrow_mut();
        let st = b.as_mut()?;
        let resize = st.name != name;
        st.name = name.to_string();
        st.paused = paused;
        if resize {
            let hdc = unsafe { GetDC(None) };
            let old_w = st.w;
            layout(st, hdc);
            unsafe {
                ReleaseDC(None, hdc);
                // Rośnie w lewo – prawa krawędź zostaje przy rogu ekranu.
                let mut r = RECT::default();
                let _ = GetWindowRect(st.hwnd, &mut r);
                let parent = GetParent(st.hwnd).unwrap_or_default();
                let mut pt = POINT { x: r.left - (st.w - old_w), y: r.top };
                let _ = ScreenToClient(parent, &mut pt);
                let _ = SetWindowPos(st.hwnd, None, pt.x, pt.y, st.w, st.h, SWP_NOZORDER | SWP_NOACTIVATE);
                let rgn = CreateRoundRectRgn(0, 0, st.w + 1, st.h + 1, s(12.0, st.scale), s(12.0, st.scale));
                SetWindowRgn(st.hwnd, Some(rgn), false);
            }
        }
        Some(st.hwnd)
    });
    if let Some(h) = hwnd {
        unsafe {
            let _ = InvalidateRect(Some(h), None, false);
        }
    }
}

pub fn hide() {
    let st = ST.with(|s| s.borrow_mut().take());
    if let Some(st) = st {
        unsafe {
            let _ = DestroyWindow(st.hwnd);
        }
    }
}

pub fn alive() -> bool {
    ST.with(|s| s.borrow().as_ref().is_some_and(|st| unsafe { IsWindow(Some(st.hwnd)).as_bool() }))
}
