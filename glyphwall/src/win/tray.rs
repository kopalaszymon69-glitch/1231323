//! Ikona w zasobniku systemowym (obok zegara) i jej menu.

use super::util::{copy_to_buf, wide};
use crate::builtin::BUILTINS;
use crate::charsets::{CHARSETS, CUSTOM_ID};
use crate::config::{Config, Mode, MonitorMode, Source};
use crate::effects::{overlay::OVERLAYS, CATEGORIES, EFFECTS};
use crate::convert::{ColorMode, Fit};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const WM_TRAY: u32 = WM_APP + 1;
const TRAY_ID: u32 = 1;

pub struct Tray {
    hwnd: HWND,
    icon: HICON,
}

impl Tray {
    pub fn new(hwnd: HWND, icon: HICON) -> Tray {
        Tray { hwnd, icon }
    }

    fn base(&self) -> NOTIFYICONDATAW {
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: TRAY_ID,
            ..Default::default()
        };
        nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        nid.uCallbackMessage = WM_TRAY;
        nid.hIcon = self.icon;
        copy_to_buf(&mut nid.szTip, "Glyphwall");
        nid
    }

    /// Dodaje ikonę. Zwraca false, gdy pasek zadań jeszcze nie działa
    /// (np. tuż po starcie Windows) – wtedy próbujemy ponownie później.
    pub fn add(&self) -> bool {
        let nid = self.base();
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            Shell_NotifyIconW(NIM_ADD, &nid).as_bool()
        }
    }

    pub fn remove(&self) {
        let nid = self.base();
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
        }
    }

    pub fn set_tip(&self, tip: &str) {
        let mut nid = self.base();
        nid.uFlags = NIF_TIP;
        copy_to_buf(&mut nid.szTip, tip);
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    /// Dymek z powiadomieniem nad ikoną.
    pub fn balloon(&self, title: &str, text: &str, error: bool) {
        let mut nid = self.base();
        nid.uFlags = NIF_INFO;
        copy_to_buf(&mut nid.szInfoTitle, title);
        copy_to_buf(&mut nid.szInfo, text);
        nid.dwInfoFlags = if error { NIIF_ERROR } else { NIIF_INFO };
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }
}

// ---------------------------------------------------------------------------
// Menu
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    Load,
    Recent(usize),
    Builtin(usize),
    Target(Option<usize>),
    Monitors(MonitorMode),
    Charset(Option<usize>),
    FontSize(u32),
    Colors(usize),
    Brightness(i32),
    Contrast(i32),
    Fit(Fit),
    Invert,
    Refresh,
    OpenConfig,
    Reload,
    Exit,
    Mode(Mode),
    /// Indeks w `effects::EFFECTS`.
    Effect(usize),
    Overlay(usize),
    Fps(u32),
    Pause,
    /// 0 – pełny ekran, 1 – zasłonięty pulpit, 2 – blokada, 3 – bateria
    AutoPause(usize),
    /// Następna/poprzednia tapeta (przyciski na pulpicie).
    Next(i32),
    /// Okno „Kolory tapety”.
    OpenColors,
    /// Zmiana koloru z okna kolorów: (klucz tapety, id koloru, kolor; None = domyślne).
    SetColor(String, String, Option<u32>),
    ToggleButtons,
    /// Menu otwarte z przycisku na pulpicie.
    ShowMenu,
    /// Nakładki: 0 zegar, 1 sekundy, 2 data, 3 CPU/RAM, 4 przyciemnienie, 5 invert
    HudToggle(usize),
    HudSize(usize),
    HudPos(usize),
    /// Okno do wpisania własnego napisu.
    HudText,
    SetHudText(String),
    HudColor,
    /// Okno ustawień.
    OpenSettings,
    /// Dziennik zdarzeń w Notatniku.
    OpenLog,
    /// Okno do wpisania miasta dla pogody.
    WeatherCity,
    SetWeatherCity(String),
    Autostart(bool),
    /// Plik przekazany z drugiej kopii programu albo okna wyboru pliku.
    OpenFile(String),
    /// Ktoś uruchomił program drugi raz bez pliku.
    Ping,
}

pub const FONT_SIZES: &[u32] = &[6, 8, 10, 12, 14, 16, 20, 24, 32, 48];
pub const FPS: &[u32] = &[10, 12, 15, 24, 30, 60, 120, 144, 240];
pub const LEVELS: &[i32] = &[-60, -40, -20, 0, 20, 40, 60];

pub struct ColorPreset {
    pub name: &'static str,
    pub mode: ColorMode,
    pub fg: u32,
    pub bg: u32,
}

pub const COLOR_PRESETS: &[ColorPreset] = &[
    ColorPreset { name: "Original colors (on black)", mode: ColorMode::Original, fg: 0xFFFFFF, bg: 0x000000 },
    ColorPreset { name: "Original colors (on navy)", mode: ColorMode::Original, fg: 0xFFFFFF, bg: 0x0B1020 },
    ColorPreset { name: "Green terminal", mode: ColorMode::Mono, fg: 0x33FF66, bg: 0x000000 },
    ColorPreset { name: "Amber monitor", mode: ColorMode::Mono, fg: 0xFFB000, bg: 0x0A0600 },
    ColorPreset { name: "White on black", mode: ColorMode::Mono, fg: 0xE8E8E8, bg: 0x000000 },
    ColorPreset { name: "Black on white", mode: ColorMode::Mono, fg: 0x141414, bg: 0xF4F4F0 },
    ColorPreset { name: "Cyan on navy", mode: ColorMode::Mono, fg: 0x40E0FF, bg: 0x001020 },
    ColorPreset { name: "Pink neon", mode: ColorMode::Mono, fg: 0xFF4FD8, bg: 0x12001A },
    ColorPreset { name: "Red alert", mode: ColorMode::Mono, fg: 0xFF3B30, bg: 0x0A0000 },
];

/// Dane potrzebne do zbudowania menu (kopia, żeby nie blokować stanu programu).
pub struct MenuModel {
    pub cfg: Config,
    /// Opisy monitorów, np. "Monitor 1 (1920×1080)".
    pub monitors: Vec<String>,
    pub target: Option<usize>,
    pub paused: bool,
}

// Zakresy identyfikatorów poleceń.
const ID_LOAD: u32 = 100;
const ID_RECENT: u32 = 200;
const ID_BUILTIN: u32 = 300;
const ID_TARGET_ALL: u32 = 400;
const ID_TARGET: u32 = 401;
const ID_MON_SEP: u32 = 450;
const ID_MON_SPAN: u32 = 451;
const ID_CHARSET: u32 = 500;
const ID_CHARSET_CUSTOM: u32 = 599;
const ID_FONT: u32 = 600;
const ID_COLORS: u32 = 700;
const ID_BRIGHT: u32 = 800;
const ID_CONTRAST: u32 = 850;
const ID_FIT: u32 = 900;
const ID_INVERT: u32 = 950;
const ID_REFRESH: u32 = 960;
const ID_OPEN_CFG: u32 = 961;
const ID_RELOAD: u32 = 962;
const ID_MODE_ANIM: u32 = 970;
const ID_MODE_STATIC: u32 = 971;
const ID_PAUSE: u32 = 972;
const ID_COLORS_WIN: u32 = 973;
const ID_BUTTONS: u32 = 974;
const ID_HUD: u32 = 1300;
const ID_HUD_SIZE: u32 = 1320;
const ID_HUD_POS: u32 = 1330;
const ID_HUD_TEXT: u32 = 1340;
const ID_HUD_COLOR: u32 = 1341;
const ID_SETTINGS: u32 = 1350;
const ID_WEATHER_CITY: u32 = 1351;
const ID_EXIT: u32 = 999;
const ID_EFFECT: u32 = 1000;
const ID_OVERLAY: u32 = 1100;
const ID_FPS: u32 = 1150;
const ID_AUTO: u32 = 1200;

struct Menu(HMENU);

impl Menu {
    fn new() -> Menu {
        Menu(unsafe { CreatePopupMenu().unwrap_or_default() })
    }
    fn item(&self, id: u32, text: &str, checked: bool, enabled: bool) {
        let w = wide(text);
        let mut f = MF_STRING;
        if checked {
            f |= MF_CHECKED;
        }
        if !enabled {
            f |= MF_GRAYED;
        }
        unsafe {
            let _ = AppendMenuW(self.0, f, id as usize, PCWSTR(w.as_ptr()));
        }
    }
    /// Pozycja z kropką (wybór jednej z kilku opcji).
    fn radio(&self, id: u32, text: &str, checked: bool) {
        self.item(id, text, false, true);
        if checked {
            unsafe {
                let _ = CheckMenuRadioItem(self.0, id, id, id, MF_BYCOMMAND.0);
            }
        }
    }
    fn sep(&self) {
        unsafe {
            let _ = AppendMenuW(self.0, MF_SEPARATOR, 0, PCWSTR::null());
        }
    }
    fn sub(&self, text: &str, child: Menu) {
        let w = wide(text);
        unsafe {
            let _ = AppendMenuW(self.0, MF_POPUP, child.0 .0 as usize, PCWSTR(w.as_ptr()));
        }
    }
}

fn file_name(p: &str) -> String {
    std::path::Path::new(p).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| p.to_string())
}

fn signed(v: i32) -> String {
    if v > 0 {
        format!("+{v}")
    } else {
        v.to_string()
    }
}

fn build(m: &MenuModel) -> Menu {
    let c = &m.cfg;
    let root = Menu::new();
    let anim = c.mode == Mode::Animated;

    // Tapety animowane w kategoriach.
    let walls = Menu::new();
    let welcome_on = matches!(&c.source, Source::Builtin { id } if id == "welcome");
    for (i, b) in BUILTINS.iter().enumerate() {
        walls.radio(ID_BUILTIN + i as u32, b.name, welcome_on);
    }
    walls.sep();
    let ready = EFFECTS.iter().filter(|e| crate::effects::is_ready(e)).count();
    for cat in CATEGORIES {
        if !EFFECTS.iter().any(|e| e.category == *cat && crate::effects::is_ready(e)) {
            continue;
        }
        let sub = Menu::new();
        for (i, e) in EFFECTS.iter().enumerate().filter(|(_, e)| e.category == *cat && crate::effects::is_ready(e)) {
            let cur = matches!(&c.source, Source::Builtin { id } if id == e.id);
            sub.radio(ID_EFFECT + i as u32, e.name, cur);
        }
        walls.sub(cat, sub);
    }
    root.sub(&format!("Animated wallpapers ({ready})"), walls);
    root.item(ID_LOAD, "Load image / GIF / TXT…", false, true);

    let recent = Menu::new();
    if c.recent_files.is_empty() {
        recent.item(0, "(none)", false, false);
    }
    for (i, p) in c.recent_files.iter().enumerate() {
        let cur = matches!(&c.source, Source::File { path } if path == p);
        recent.radio(ID_RECENT + i as u32, &file_name(p), cur);
    }
    root.sub("Recent files", recent);

    let ov = Menu::new();
    for (i, (id, name)) in OVERLAYS.iter().enumerate() {
        ov.radio(ID_OVERLAY + i as u32, name, c.overlay_effect == *id || (i == 0 && !OVERLAYS.iter().any(|o| o.0 == c.overlay_effect)));
    }
    root.sub("Image effect", ov);
    root.sep();

    root.radio(ID_MODE_ANIM, "Animated mode (behind icons)", anim);
    root.radio(ID_MODE_STATIC, "Static mode (0% CPU)", !anim);
    root.item(ID_PAUSE, "Pause", m.paused, anim);
    root.item(ID_COLORS_WIN, "Wallpaper colors…", false, true);
    root.item(ID_BUTTONS, "Desktop buttons", c.show_buttons, true);

    let hud = Menu::new();
    hud.item(ID_HUD, "Clock", c.hud_clock, true);
    hud.item(ID_HUD + 1, "Show seconds", c.hud_seconds, c.hud_clock);
    let hs = Menu::new();
    for (i, (id, name)) in crate::hud::SIZES.iter().enumerate() {
        hs.radio(ID_HUD_SIZE + i as u32, name, c.hud_size == *id);
    }
    hud.sub("Clock size", hs);
    hud.item(ID_HUD + 2, "Date", c.hud_date, true);
    hud.item(ID_HUD + 3, "CPU && RAM usage", c.hud_system, true);
    hud.item(ID_HUD + 8, "Now playing (Spotify, YouTube…)", c.hud_music, true);
    hud.item(ID_HUD + 6, "Weather", c.hud_weather, true);
    let city = if c.weather_city.trim().is_empty() { "Weather city…".to_string() } else { format!("Weather city: {}…", c.weather_city.trim()) };
    hud.item(ID_WEATHER_CITY, &city, false, true);
    hud.item(ID_HUD + 7, "Fahrenheit (°F)", c.weather_fahrenheit, c.hud_weather);
    let label = if c.hud_text.trim().is_empty() { "Custom text…".to_string() } else { format!("Custom text: {}…", c.hud_text.lines().next().unwrap_or("").chars().take(24).collect::<String>()) };
    hud.item(ID_HUD_TEXT, &label, !c.hud_text.trim().is_empty(), true);
    hud.sep();
    let hp = Menu::new();
    for (i, (id, name)) in crate::hud::POSITIONS.iter().enumerate() {
        hp.radio(ID_HUD_POS + i as u32, name, c.hud_position == *id);
    }
    hud.sub("Position", hp);
    hud.item(ID_HUD_COLOR, "Overlay color…", false, true);
    hud.item(ID_HUD + 5, "Invert (difference) – readable on any wallpaper", c.hud_invert, true);
    hud.item(ID_HUD + 4, "Dim wallpaper behind overlay", c.hud_panel, true);
    root.sub(if anim { "Overlays" } else { "Overlays (animated mode only)" }, hud);

    let fps = Menu::new();
    for (i, f) in FPS.iter().enumerate() {
        let note = match *f {
            12 => "  (default)",
            60 => "  (smooth)",
            120 | 144 | 240 => "  (more CPU)",
            _ => "",
        };
        fps.radio(ID_FPS + i as u32, &format!("{f} FPS{note}"), c.fps == *f);
    }
    root.sub("Frame rate (FPS)", fps);

    let auto = Menu::new();
    auto.item(ID_AUTO, "When a game or video is full screen", c.pause_fullscreen, true);
    auto.item(ID_AUTO + 1, "When the desktop is covered by a window", c.pause_covered, true);
    auto.item(ID_AUTO + 2, "When the screen is locked", c.pause_locked, true);
    auto.item(ID_AUTO + 3, "When the laptop is on battery", c.pause_battery, true);
    root.sub("Auto-pause", auto);

    if m.monitors.len() > 1 {
        let mons = Menu::new();
        mons.radio(ID_MON_SEP, "Separate wallpaper on each monitor", c.monitors == MonitorMode::Separate);
        mons.radio(ID_MON_SPAN, "One wallpaper spanning all monitors", c.monitors == MonitorMode::Span);
        if c.monitors == MonitorMode::Separate {
            mons.sep();
            mons.item(0, "Next chosen wallpaper goes to:", false, false);
            mons.radio(ID_TARGET_ALL, "    all monitors", m.target.is_none());
            for (i, name) in m.monitors.iter().enumerate() {
                mons.radio(ID_TARGET + i as u32, &format!("    only {name}"), m.target == Some(i));
            }
        }
        root.sub("Multiple monitors", mons);
    }

    // Wygląd obrazów i tekstu.
    let look = Menu::new();
    let fs = Menu::new();
    for (i, s) in FONT_SIZES.iter().enumerate() {
        fs.radio(ID_FONT + i as u32, &format!("{s} px"), c.font_size == *s);
    }
    look.sub("Character size", fs);
    let cs = Menu::new();
    for (i, s) in CHARSETS.iter().enumerate() {
        cs.radio(ID_CHARSET + i as u32, s.name, c.charset == s.id);
    }
    cs.radio(ID_CHARSET_CUSTOM, &format!("Custom  ({})", c.custom_charset.chars().take(20).collect::<String>()), c.charset == CUSTOM_ID);
    look.sub("Character set (images)", cs);
    let co = Menu::new();
    let (fg, bg) = (c.fg(), c.bg());
    for (i, p) in COLOR_PRESETS.iter().enumerate() {
        let cur = p.mode == c.color_mode && p.bg == bg && (p.mode == ColorMode::Original || p.fg == fg);
        co.radio(ID_COLORS + i as u32, p.name, cur);
    }
    look.sub("Colors (images & text)", co);
    let br = Menu::new();
    for (i, v) in LEVELS.iter().enumerate() {
        br.radio(ID_BRIGHT + i as u32, &signed(*v), c.brightness == *v);
    }
    look.sub("Brightness", br);
    let ct = Menu::new();
    for (i, v) in LEVELS.iter().enumerate() {
        ct.radio(ID_CONTRAST + i as u32, &signed(*v), c.contrast == *v);
    }
    look.sub("Contrast", ct);
    let fit = Menu::new();
    fit.radio(ID_FIT, "Fill screen (crop edges)", c.fit == Fit::Fill);
    fit.radio(ID_FIT + 1, "Fit whole image", c.fit == Fit::Fit);
    fit.radio(ID_FIT + 2, "Stretch", c.fit == Fit::Stretch);
    look.sub("Image fit", fit);
    look.item(ID_INVERT, "Invert brightness", c.invert, true);
    root.sub("Appearance", look);
    root.sep();
    root.item(ID_SETTINGS, "Settings…", false, true);
    root.item(ID_REFRESH, "Refresh wallpaper", false, true);
    root.item(ID_OPEN_CFG, "Open settings file (JSON)", false, true);
    root.item(ID_RELOAD, "Reload settings", false, true);
    root.sep();
    root.item(ID_EXIT, "Exit (restore previous wallpaper)", false, true);
    root
}

fn decode(id: u32) -> Option<Cmd> {
    let r = |base: u32, n: usize| (base..base + n as u32).contains(&id).then(|| (id - base) as usize);
    Some(match id {
        ID_LOAD => Cmd::Load,
        ID_TARGET_ALL => Cmd::Target(None),
        ID_MON_SEP => Cmd::Monitors(MonitorMode::Separate),
        ID_MON_SPAN => Cmd::Monitors(MonitorMode::Span),
        ID_CHARSET_CUSTOM => Cmd::Charset(None),
        ID_INVERT => Cmd::Invert,
        ID_REFRESH => Cmd::Refresh,
        ID_OPEN_CFG => Cmd::OpenConfig,
        ID_RELOAD => Cmd::Reload,
        ID_EXIT => Cmd::Exit,
        ID_MODE_ANIM => Cmd::Mode(Mode::Animated),
        ID_MODE_STATIC => Cmd::Mode(Mode::Static),
        ID_PAUSE => Cmd::Pause,
        ID_COLORS_WIN => Cmd::OpenColors,
        ID_BUTTONS => Cmd::ToggleButtons,
        ID_HUD_TEXT => Cmd::HudText,
        ID_HUD_COLOR => Cmd::HudColor,
        ID_SETTINGS => Cmd::OpenSettings,
        ID_WEATHER_CITY => Cmd::WeatherCity,
        _ => {
            if let Some(i) = r(ID_RECENT, 10) {
                Cmd::Recent(i)
            } else if let Some(i) = r(ID_BUILTIN, BUILTINS.len()) {
                Cmd::Builtin(i)
            } else if let Some(i) = r(ID_TARGET, 16) {
                Cmd::Target(Some(i))
            } else if let Some(i) = r(ID_CHARSET, CHARSETS.len()) {
                Cmd::Charset(Some(i))
            } else if let Some(i) = r(ID_FONT, FONT_SIZES.len()) {
                Cmd::FontSize(FONT_SIZES[i])
            } else if let Some(i) = r(ID_COLORS, COLOR_PRESETS.len()) {
                Cmd::Colors(i)
            } else if let Some(i) = r(ID_BRIGHT, LEVELS.len()) {
                Cmd::Brightness(LEVELS[i])
            } else if let Some(i) = r(ID_CONTRAST, LEVELS.len()) {
                Cmd::Contrast(LEVELS[i])
            } else if let Some(i) = r(ID_FIT, 3) {
                Cmd::Fit([Fit::Fill, Fit::Fit, Fit::Stretch][i])
            } else if let Some(i) = r(ID_EFFECT, EFFECTS.len()) {
                Cmd::Effect(i)
            } else if let Some(i) = r(ID_OVERLAY, OVERLAYS.len()) {
                Cmd::Overlay(i)
            } else if let Some(i) = r(ID_FPS, FPS.len()) {
                Cmd::Fps(FPS[i])
            } else if let Some(i) = r(ID_AUTO, 4) {
                Cmd::AutoPause(i)
            } else if let Some(i) = r(ID_HUD, 9) {
                Cmd::HudToggle(i)
            } else if let Some(i) = r(ID_HUD_SIZE, crate::hud::SIZES.len()) {
                Cmd::HudSize(i)
            } else if let Some(i) = r(ID_HUD_POS, crate::hud::POSITIONS.len()) {
                Cmd::HudPos(i)
            } else {
                return None;
            }
        }
    })
}

/// Pokazuje menu przy kursorze i zwraca wybrane polecenie.
pub fn show_menu(hwnd: HWND, model: &MenuModel) -> Option<Cmd> {
    let menu = build(model);
    unsafe {
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        // Bez tego menu nie znika po kliknięciu obok (znany wymóg Windows).
        let _ = SetForegroundWindow(hwnd);
        let id = TrackPopupMenuEx(menu.0, (TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY).0, pt.x, pt.y, hwnd, None);
        let _ = PostMessageW(Some(hwnd), WM_NULL, windows::Win32::Foundation::WPARAM(0), windows::Win32::Foundation::LPARAM(0));
        let _ = DestroyMenu(menu.0);
        decode(id.0 as u32)
    }
}
