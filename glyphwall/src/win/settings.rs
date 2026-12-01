//! Okno ustawień: tapeta, animacja, nakładki, automatyczna pauza, autostart.
//! Każda zmiana działa od razu (bez przycisku "Zapisz").

use super::tray::{Cmd, FPS};
use super::util::wide;
use crate::config::{Config, Mode};
use std::cell::RefCell;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS: PCWSTR = w!("GlyphwallSettings");

pub struct Model {
    pub cfg: Config,
    pub paused: bool,
    pub autostart: bool,
    /// Lista tapet: (polecenie wyboru, nazwa w liście, czy to obecna).
    pub walls: Vec<(Cmd, String, bool)>,
}

/// Co robi kontrolka o danym id.
enum Act {
    Wall,
    Cmd(Cmd),
    Overlay,
    Fps,
    HudSize,
    HudPos,
    Autostart,
    Close,
}

struct State {
    hwnd: HWND,
    fonts: (HFONT, HFONT),
    walls: Vec<Cmd>,
    acts: Vec<(usize, Act, HWND)>,
    on: fn(Cmd),
}

thread_local! {
    static ST: RefCell<Option<State>> = const { RefCell::new(None) };
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_COMMAND => {
            let id = wp.0 & 0xFFFF;
            let code = (wp.0 >> 16) & 0xFFFF;
            let mut close = false;
            let cmd = ST.with(|s| {
                let b = s.borrow();
                let st = b.as_ref()?;
                let (_, act, h) = st.acts.iter().find(|a| a.0 == id)?;
                let sel = || SendMessageW(*h, CB_GETCURSEL, None, None).0.max(0) as usize;
                let combo_changed = code == CBN_SELCHANGE as usize;
                let clicked = code == BN_CLICKED as usize;
                match act {
                    Act::Wall if combo_changed => st.walls.get(sel()).cloned().map(|c| (c, st.on)),
                    Act::Overlay if combo_changed => Some((Cmd::Overlay(sel()), st.on)),
                    Act::Fps if combo_changed => FPS.get(sel()).map(|f| (Cmd::Fps(*f), st.on)),
                    Act::HudSize if combo_changed => Some((Cmd::HudSize(sel()), st.on)),
                    Act::HudPos if combo_changed => Some((Cmd::HudPos(sel()), st.on)),
                    Act::Autostart if clicked => {
                        let on = SendMessageW(*h, BM_GETCHECK, None, None).0 == 1;
                        Some((Cmd::Autostart(on), st.on))
                    }
                    Act::Cmd(c) if clicked => Some((c.clone(), st.on)),
                    Act::Close if clicked => {
                        close = true;
                        None
                    }
                    _ => None,
                }
            });
            if let Some((c, f)) = cmd {
                f(c);
            }
            if close {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_CTLCOLORSTATIC => {
            SetBkMode(HDC(wp.0 as *mut _), TRANSPARENT);
            LRESULT(GetSysColorBrush(COLOR_WINDOW).0 as isize)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            if let Some(st) = ST.with(|s| s.borrow_mut().take()) {
                let _ = DeleteObject(st.fonts.0.into());
                let _ = DeleteObject(st.fonts.1.into());
            }
            super::util::trim_memory();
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

pub fn close() {
    if let Some(h) = ST.with(|s| s.borrow().as_ref().map(|st| st.hwnd)) {
        unsafe {
            let _ = DestroyWindow(h);
        }
    }
}

fn font(px: i32, bold: bool) -> HFONT {
    let face = wide("Segoe UI");
    unsafe {
        CreateFontW(
            -px,
            0,
            0,
            0,
            if bold { FW_SEMIBOLD.0 as i32 } else { FW_NORMAL.0 as i32 },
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

/// Otwiera okno ustawień (zamyka poprzednie).
pub fn open(m: Model, on: fn(Cmd)) {
    close();
    unsafe {
        let hm = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let (mut dx, mut dy) = (96u32, 96u32);
        let _ = GetDpiForMonitor(hm, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let sc = dx as f32 / 96.0;
        let s = |v: i32| (v as f32 * sc).round() as i32;
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(hm, &mut mi);
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let (cw, ch) = (s(660), s(556));
        let mut r = RECT { left: 0, top: 0, right: cw, bottom: ch };
        let _ = AdjustWindowRectEx(&mut r, style, false, WINDOW_EX_STYLE(0));
        let (ww, wh) = (r.right - r.left, r.bottom - r.top);
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let Ok(hwnd) = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS,
            w!("Glyphwall – Settings"),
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
        let (normal, bold) = (font(s(13), false), font(s(12), true));
        let mut acts: Vec<(usize, Act, HWND)> = Vec::new();
        let mut next_id = 100usize;
        let mut ctl = |class: PCWSTR, text: &str, st: WINDOW_STYLE, x: i32, y: i32, w: i32, h: i32, f: HFONT| -> (usize, HWND) {
            let id = next_id;
            next_id += 1;
            let t = wide(text);
            let hw = CreateWindowExW(WINDOW_EX_STYLE(0), class, PCWSTR(t.as_ptr()), WS_CHILD | WS_VISIBLE | st, x, y, w, h, Some(hwnd), Some(HMENU(id as *mut _)), Some(hinst.into()), None)
                .unwrap_or_default();
            SendMessageW(hw, WM_SETFONT, Some(WPARAM(f.0 as usize)), Some(LPARAM(1)));
            (id, hw)
        };
        let c = &m.cfg;
        let col = [s(18), s(340)];
        let wcol = s(300);
        let rowh = s(26);

        // Pomocnicze: nagłówek, pole wyboru, lista, przycisk.
        macro_rules! title {
            ($x:expr, $y:expr, $t:expr) => {
                ctl(w!("STATIC"), $t, WINDOW_STYLE(0), $x, $y, wcol, s(20), bold);
            };
        }
        macro_rules! check {
            ($x:expr, $y:expr, $t:expr, $on:expr, $act:expr) => {
                check!($x, $y, wcol, $t, $on, $act)
            };
            ($x:expr, $y:expr, $w:expr, $t:expr, $on:expr, $act:expr) => {{
                let (id, h) = ctl(w!("BUTTON"), $t, WINDOW_STYLE(BS_AUTOCHECKBOX as u32) | WS_TABSTOP, $x, $y, $w, s(22), normal);
                SendMessageW(h, BM_SETCHECK, Some(WPARAM(if $on { 1 } else { 0 })), None);
                acts.push((id, $act, h));
            }};
        }
        macro_rules! combo {
            ($x:expr, $y:expr, $label:expr, $items:expr, $sel:expr, $act:expr) => {{
                let lw = if $label.is_empty() { 0 } else { s(110) };
                if !$label.is_empty() {
                    ctl(w!("STATIC"), $label, WINDOW_STYLE(0x200), $x, $y, lw, s(24), normal);
                }
                let (id, h) = ctl(w!("COMBOBOX"), "", WINDOW_STYLE(CBS_DROPDOWNLIST as u32) | WS_VSCROLL | WS_TABSTOP, $x + lw, $y, wcol - lw, s(320), normal);
                for it in $items {
                    let t = wide(&it);
                    SendMessageW(h, CB_ADDSTRING, None, Some(LPARAM(t.as_ptr() as isize)));
                }
                SendMessageW(h, CB_SETCURSEL, Some(WPARAM($sel)), None);
                acts.push((id, $act, h));
            }};
        }
        macro_rules! button {
            ($x:expr, $y:expr, $w:expr, $t:expr, $act:expr) => {{
                let (id, h) = ctl(w!("BUTTON"), $t, WINDOW_STYLE(BS_PUSHBUTTON as u32) | WS_TABSTOP, $x, $y, $w, s(28), normal);
                acts.push((id, $act, h));
            }};
        }

        // ---- lewa kolumna ----
        let x = col[0];
        let mut y = s(16);
        title!(x, y, "WALLPAPER");
        y += s(24);
        let wsel = m.walls.iter().position(|w| w.2).unwrap_or(0);
        combo!(x, y, "", m.walls.iter().map(|w| w.1.clone()), wsel, Act::Wall);
        y += s(32);
        button!(x, y, s(170), "Load image / GIF / TXT…", Act::Cmd(Cmd::Load));
        button!(x + s(176), y, wcol - s(176), "Wallpaper colors…", Act::Cmd(Cmd::OpenColors));
        y += s(36);
        let osel = crate::effects::overlay::OVERLAYS.iter().position(|o| o.0 == c.overlay_effect).unwrap_or(0);
        combo!(x, y, "Image effect", crate::effects::overlay::OVERLAYS.iter().map(|o| o.1.to_string()), osel, Act::Overlay);
        y += s(44);
        title!(x, y, "ANIMATION");
        y += s(24);
        let (id, h) = ctl(w!("BUTTON"), "Animated (behind icons)", WINDOW_STYLE(BS_AUTORADIOBUTTON as u32) | WS_GROUP | WS_TABSTOP, x, y, s(170), s(22), normal);
        SendMessageW(h, BM_SETCHECK, Some(WPARAM((c.mode == Mode::Animated) as usize)), None);
        acts.push((id, Act::Cmd(Cmd::Mode(Mode::Animated)), h));
        let (id, h) = ctl(w!("BUTTON"), "Static (0% CPU)", WINDOW_STYLE(BS_AUTORADIOBUTTON as u32), x + s(176), y, s(130), s(22), normal);
        SendMessageW(h, BM_SETCHECK, Some(WPARAM((c.mode == Mode::Static) as usize)), None);
        acts.push((id, Act::Cmd(Cmd::Mode(Mode::Static)), h));
        y += rowh + s(4);
        let fsel = FPS.iter().position(|f| *f == c.fps).unwrap_or(1);
        combo!(x, y, "Frame rate", FPS.iter().map(|f| format!("{f} FPS")), fsel, Act::Fps);
        y += s(32);
        check!(x, y, "Paused", m.paused, Act::Cmd(Cmd::Pause));
        y += s(36);
        title!(x, y, "AUTO-PAUSE");
        y += s(24);
        check!(x, y, "When a game or video is full screen", c.pause_fullscreen, Act::Cmd(Cmd::AutoPause(0)));
        y += rowh;
        check!(x, y, "When the desktop is covered by a window", c.pause_covered, Act::Cmd(Cmd::AutoPause(1)));
        y += rowh;
        check!(x, y, "When the screen is locked", c.pause_locked, Act::Cmd(Cmd::AutoPause(2)));
        y += rowh;
        check!(x, y, "When the laptop is on battery", c.pause_battery, Act::Cmd(Cmd::AutoPause(3)));

        // ---- prawa kolumna ----
        let x = col[1];
        let mut y = s(16);
        title!(x, y, "OVERLAYS");
        y += s(24);
        check!(x, y, s(140), "Clock", c.hud_clock, Act::Cmd(Cmd::HudToggle(0)));
        check!(x + s(150), y, wcol - s(150), "Seconds", c.hud_seconds, Act::Cmd(Cmd::HudToggle(1)));
        y += rowh;
        check!(x, y, s(140), "Date", c.hud_date, Act::Cmd(Cmd::HudToggle(2)));
        check!(x + s(150), y, wcol - s(150), "CPU && RAM usage", c.hud_system, Act::Cmd(Cmd::HudToggle(3)));
        y += rowh;
        check!(x, y, "Now playing (Spotify, YouTube…)", c.hud_music, Act::Cmd(Cmd::HudToggle(8)));
        y += rowh;
        check!(x, y, s(85), "Weather", c.hud_weather, Act::Cmd(Cmd::HudToggle(6)));
        check!(x + s(90), y, s(55), "°F", c.weather_fahrenheit, Act::Cmd(Cmd::HudToggle(7)));
        button!(x + s(150), y - s(3), wcol - s(150), if c.weather_city.trim().is_empty() { "Set city…" } else { "Change city…" }, Act::Cmd(Cmd::WeatherCity));
        y += rowh + s(6);
        let ssel = crate::hud::SIZES.iter().position(|v| v.0 == c.hud_size).unwrap_or(1);
        combo!(x, y, "Clock size", crate::hud::SIZES.iter().map(|v| v.1.to_string()), ssel, Act::HudSize);
        y += s(32);
        let psel = crate::hud::POSITIONS.iter().position(|v| v.0 == c.hud_position).unwrap_or(1);
        combo!(x, y, "Position", crate::hud::POSITIONS.iter().map(|v| v.1.to_string()), psel, Act::HudPos);
        y += s(34);
        check!(x, y, "Invert (difference) – readable anywhere", c.hud_invert, Act::Cmd(Cmd::HudToggle(5)));
        y += rowh;
        check!(x, y, "Dim the wallpaper behind the overlay", c.hud_panel, Act::Cmd(Cmd::HudToggle(4)));
        y += rowh + s(4);
        button!(x, y, s(146), "Custom text…", Act::Cmd(Cmd::HudText));
        button!(x + s(152), y, wcol - s(152), "Overlay color…", Act::Cmd(Cmd::HudColor));
        y += s(44);
        title!(x, y, "GENERAL");
        y += s(24);
        check!(x, y, "Start with Windows", m.autostart, Act::Autostart);
        y += rowh;
        check!(x, y, "Show buttons on the desktop", c.show_buttons, Act::Cmd(Cmd::ToggleButtons));
        y += rowh + s(8);
        button!(x, y, s(146), "Open settings file", Act::Cmd(Cmd::OpenConfig));
        button!(x + s(152), y, wcol - s(152), "Open log file", Act::Cmd(Cmd::OpenLog));
        y += s(34);
        button!(x + s(152), y, wcol - s(152), "Close", Act::Close);

        let walls = m.walls.iter().map(|w| w.0.clone()).collect();
        ST.with(|st| *st.borrow_mut() = Some(State { hwnd, fonts: (normal, bold), walls, acts, on }));
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }
}
