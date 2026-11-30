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
    Settings,
    /// Prawy przycisk myszy na przyciskach – menu.
    Menu,
}

/// Gdzie postawić przyciski: pod nakładką (zegar) albo w rogu ekranu.
#[derive(Clone, Copy)]
pub enum Anchor {
    /// Prostokąt panelu nakładki na ekranie (przyciski idą pod nim, tej samej szerokości).
    Under(RECT),
    Corner,
}

/// Wygląd przycisków – taki sam jak nakładki (czcionka, rozmiar, kolor).
#[derive(Clone)]
pub struct Style {
    pub font: String,
    /// Wysokość znaku w pikselach (jak znaki tapety).
    pub font_px: i32,
    /// Kolor tekstu nakładki.
    pub color: u32,
    /// Przyciemnione tło jak pod nakładką (inaczej przezroczyste).
    pub panel: bool,
}

/// Przezroczystość tła (0–255) – podobnie jak przyciemnienie pod nakładką.
const BG_ALPHA: u8 = 150;
const HOVER: u32 = 0x262626;

struct State {
    hwnd: HWND,
    name: String,
    paused: bool,
    hover: Option<Btn>,
    tracking: bool,
    style: Style,
    /// Stała szerokość (= szerokość panelu nakładki) albo dopasowana do treści.
    fixed_w: Option<i32>,
    /// Rysowanie z kanałem alfa (UpdateLayeredWindow); false = zapasowe.
    ulw: bool,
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
    let b = ((st.style.font_px as f32) * 1.7).round() as i32;
    let font = label_font(&st.style);
    let old = unsafe { SelectObject(hdc, font.into()) };
    let txt: Vec<u16> = st.name.to_uppercase().encode_utf16().collect();
    let mut sz = SIZE::default();
    unsafe {
        let _ = GetTextExtentPoint32W(hdc, &txt, &mut sz);
        SelectObject(hdc, old);
        let _ = DeleteObject(font.into());
    }
    let w = st.fixed_w.unwrap_or(b * 3 + sz.cx + b / 2).max(b * 4);
    // ◀ nazwa ▶ ⚙ – strzałki przy nazwie, koło zębate przy prawej krawędzi.
    st.rects = vec![
        (Btn::Prev, RECT { left: 0, top: 0, right: b, bottom: b }),
        (Btn::Next, RECT { left: w - 2 * b, top: 0, right: w - b, bottom: b }),
        (Btn::Settings, RECT { left: w - b, top: 0, right: w, bottom: b }),
    ];
    st.label = RECT { left: b, top: 0, right: w - 2 * b, bottom: b };
    st.w = w;
    st.h = b;
}

fn label_font(style: &Style) -> HFONT {
    let face = wide(&style.font);
    unsafe {
        CreateFontW(
            -style.font_px,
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
            // Bez tła (przezroczyste) – bez wygładzania, żeby nie było ciemnych obwódek.
            if style.panel { ANTIALIASED_QUALITY } else { NONANTIALIASED_QUALITY },
            (FIXED_PITCH.0 | FF_MODERN.0) as u32,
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

/// Rysuje przyciski do 32-bitowej bitmapy w pamięci; tło dostaje
/// przezroczystość jak panel nakładki, znaki i ikonki są w pełni kryjące.
fn draw(st: &State, mem: HDC, bits: *mut u32) {
    let sc = st.style.font_px as f32 / 14.0;
    let dim = crate::color::scale(st.style.color, 0.62);
    unsafe {
        let n = (st.w * st.h) as usize;
        std::slice::from_raw_parts_mut(bits, n).fill(0);
        for (btn, r) in &st.rects {
            let hot = st.hover == Some(*btn);
            if hot {
                fill(mem, r, HOVER);
            }
            let (cx, cy) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
            let u = s(3.5, sc).max(2);
            let col = if hot { st.style.color } else { dim };
            match btn {
                Btn::Prev => poly(mem, &[POINT { x: cx + u / 2, y: cy - u }, POINT { x: cx + u / 2, y: cy + u }, POINT { x: cx - u, y: cy }], col),
                Btn::Next => poly(mem, &[POINT { x: cx - u / 2, y: cy - u }, POINT { x: cx - u / 2, y: cy + u }, POINT { x: cx + u, y: cy }], col),
                Btn::Menu => {}
                Btn::Settings => {
                    // Koło zębate: pierścień z 8 zębami.
                    let rr = s(4.2, sc).max(3);
                    for k in 0..8 {
                        let a = k as f32 * std::f32::consts::FRAC_PI_4;
                        let d = rr as f32 + s(1.4, sc) as f32;
                        dot(mem, cx + (d * a.cos()).round() as i32, cy + (d * a.sin()).round() as i32, s(1.3, sc).max(1), col);
                    }
                    dot(mem, cx, cy, rr, col);
                    dot(mem, cx, cy, s(1.8, sc).max(1), if hot { HOVER } else { 0 });
                }
            }
        }
        // Nazwa tapety – wielkimi literami, jak data w nakładce.
        let font = label_font(&st.style);
        let of = SelectObject(mem, font.into());
        SetBkMode(mem, TRANSPARENT);
        SetTextColor(mem, COLORREF(to_colorref(dim)));
        let mut txt: Vec<u16> = st.name.to_uppercase().encode_utf16().collect();
        let mut lr = st.label;
        DrawTextW(mem, &mut txt, &mut lr, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX);
        SelectObject(mem, of);
        let _ = DeleteObject(font.into());
        let _ = GdiFlush();
        // Kanał alfa: czarne tło półprzezroczyste (albo całkiem przezroczyste),
        // wszystko inne kryjące. Kolory muszą być "premultiplied".
        let bg_a = if st.style.panel { BG_ALPHA as u32 } else { 0 };
        for p in std::slice::from_raw_parts_mut(bits, n) {
            let rgb = *p & 0xFFFFFF;
            *p = if rgb == 0 { bg_a << 24 } else { 0xFF00_0000 | rgb };
        }
    }
}

/// Odświeża wygląd przycisków na ekranie. Zwraca false, gdy rysowanie z
/// kanałem alfa się nie udało.
fn present(st: &State) -> bool {
    let mut done = true;
    unsafe {
        let sdc = GetDC(None);
        let mem = CreateCompatibleDC(Some(sdc));
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: st.w,
                biHeight: -st.h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        if let Ok(bmp) = CreateDIBSection(Some(mem), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) {
            let ob = SelectObject(mem, bmp.into());
            draw(st, mem, bits as *mut u32);
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
            let size = SIZE { cx: st.w, cy: st.h };
            let src = POINT { x: 0, y: 0 };
            let ok = st.ulw && UpdateLayeredWindow(st.hwnd, Some(sdc), None, Some(&size), Some(mem), Some(&src), COLORREF(0), Some(&blend), ULW_ALPHA).is_ok();
            if !ok {
                done = !st.ulw;
                // Zapas: zwykłe rysowanie z jednolitą przezroczystością.
                let wdc = GetDC(Some(st.hwnd));
                let _ = BitBlt(wdc, 0, 0, st.w, st.h, Some(mem), 0, 0, SRCCOPY);
                ReleaseDC(Some(st.hwnd), wdc);
            }
            SelectObject(mem, ob);
            let _ = DeleteObject(bmp.into());
        }
        let _ = DeleteDC(mem);
        ReleaseDC(None, sdc);
    }
    done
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
            let _ = hdc;
            let _ = EndPaint(hwnd, &ps);
            ST.with(|s| {
                if let Some(st) = s.borrow().as_ref() {
                    if !st.ulw {
                        let _ = present(st);
                    }
                }
            });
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
                        let _ = present(st);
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
                    let _ = present(st);
                }
            });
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
pub fn show(host: &Host, name: &str, paused: bool, anchor: Anchor, style: Style, on_click: fn(Btn)) {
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
            fixed_w: match anchor {
                Anchor::Under(r) => Some(r.right - r.left),
                Anchor::Corner => None,
            },
            style,
            ulw: true,
            w: 0,
            h: 0,
            rects: Vec::new(),
            label: RECT::default(),
            on_click,
        };
        let sdc = GetDC(None);
        layout(&mut st, sdc);
        ReleaseDC(None, sdc);
        let margin = s(8.0, scale);
        // Pozycja na ekranie: pod nakładką (wyrównana do jej strony) albo w rogu.
        let (sx, sy) = match anchor {
            Anchor::Under(r) => {
                // Dokładnie pod panelem nakładki, tej samej szerokości.
                let x = r.left;
                let mut y = r.bottom;
                if y + st.h > mi.rcWork.bottom {
                    y = r.top - st.h;
                }
                (x.clamp(mi.rcMonitor.left, mi.rcMonitor.right - st.w), y.max(mi.rcMonitor.top))
            }
            Anchor::Corner => (mi.rcWork.right - st.w - margin, mi.rcWork.bottom - st.h - margin),
        };
        let mut pt = POINT { x: sx, y: sy };
        let _ = ScreenToClient(host.icons_parent, &mut pt);
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let ex = WS_EX_LAYERED | WS_EX_NOACTIVATE;
        let Ok(hwnd) = CreateWindowExW(
            ex,
            CLASS,
            w!("Glyphwall – buttons"),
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
        st.hwnd = hwnd;
        if !present(&st) {
            // Rysowanie z kanałem alfa nie działa – zwykłe okno warstwowe.
            log("Przyciski: tryb zapasowy (bez UpdateLayeredWindow)");
            st.ulw = false;
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 220, LWA_ALPHA);
            present(&st);
        }
        // Nad ikonami pulpitu.
        let _ = SetWindowPos(hwnd, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        let _ = ShowWindow(hwnd, SW_SHOWNA);
        st.hwnd = hwnd;
        let _ = host.layout == Layout::Raised;
        // Położenie przycisków na ekranie (dla testów automatycznych).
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
    ST.with(|cell| {
        let mut b = cell.borrow_mut();
        let Some(st) = b.as_mut() else { return };
        st.name = name.to_string();
        st.paused = paused;
        let (ow, oh) = (st.w, st.h);
        let hdc = unsafe { GetDC(None) };
        layout(st, hdc);
        unsafe {
            ReleaseDC(None, hdc);
            if (st.w, st.h) != (ow, oh) {
                // Przyciski w rogu rosną w lewo – prawa krawędź zostaje przy rogu ekranu.
                let mut r = RECT::default();
                let _ = GetWindowRect(st.hwnd, &mut r);
                let parent = GetParent(st.hwnd).unwrap_or_default();
                let mut pt = POINT { x: r.left - (st.w - ow), y: r.top };
                let _ = ScreenToClient(parent, &mut pt);
                let _ = SetWindowPos(st.hwnd, None, pt.x, pt.y, st.w, st.h, SWP_NOZORDER | SWP_NOACTIVATE);
            }
        }
        let _ = present(st);
    });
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
