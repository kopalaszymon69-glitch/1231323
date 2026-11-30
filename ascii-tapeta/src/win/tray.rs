//! Ikona w zasobniku systemowym (obok zegara) i jej menu.

use super::util::{copy_to_buf, wide};
use crate::builtin::BUILTINS;
use crate::charsets::{CHARSETS, CUSTOM_ID};
use crate::config::{Config, MonitorMode, Source};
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
        copy_to_buf(&mut nid.szTip, "AsciiTapeta – kliknij prawym przyciskiem");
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
    /// Plik przekazany z drugiej kopii programu albo okna wyboru pliku.
    OpenFile(String),
    /// Ktoś uruchomił program drugi raz bez pliku.
    Ping,
}

pub const FONT_SIZES: &[u32] = &[6, 8, 10, 12, 14, 16, 20, 24, 32, 48];
pub const LEVELS: &[i32] = &[-60, -40, -20, 0, 20, 40, 60];

pub struct ColorPreset {
    pub name: &'static str,
    pub mode: ColorMode,
    pub fg: u32,
    pub bg: u32,
}

pub const COLOR_PRESETS: &[ColorPreset] = &[
    ColorPreset { name: "Kolory z obrazu (na czarnym)", mode: ColorMode::Original, fg: 0xFFFFFF, bg: 0x000000 },
    ColorPreset { name: "Kolory z obrazu (na granacie)", mode: ColorMode::Original, fg: 0xFFFFFF, bg: 0x0B1020 },
    ColorPreset { name: "Zielony terminal", mode: ColorMode::Mono, fg: 0x33FF66, bg: 0x000000 },
    ColorPreset { name: "Bursztynowy monitor", mode: ColorMode::Mono, fg: 0xFFB000, bg: 0x0A0600 },
    ColorPreset { name: "Biały na czarnym", mode: ColorMode::Mono, fg: 0xE8E8E8, bg: 0x000000 },
    ColorPreset { name: "Czarny na białym", mode: ColorMode::Mono, fg: 0x141414, bg: 0xF4F4F0 },
    ColorPreset { name: "Cyjan na granacie", mode: ColorMode::Mono, fg: 0x40E0FF, bg: 0x001020 },
    ColorPreset { name: "Różowy neon", mode: ColorMode::Mono, fg: 0xFF4FD8, bg: 0x12001A },
    ColorPreset { name: "Czerwony alarm", mode: ColorMode::Mono, fg: 0xFF3B30, bg: 0x0A0000 },
];

/// Dane potrzebne do zbudowania menu (kopia, żeby nie blokować stanu programu).
pub struct MenuModel {
    pub cfg: Config,
    /// Opisy monitorów, np. "Monitor 1 (1920×1080)".
    pub monitors: Vec<String>,
    pub target: Option<usize>,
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
const ID_EXIT: u32 = 999;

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
    root.item(ID_LOAD, "Wczytaj obraz / GIF / TXT…", false, true);

    let recent = Menu::new();
    if c.recent_files.is_empty() {
        recent.item(0, "(brak)", false, false);
    }
    for (i, p) in c.recent_files.iter().enumerate() {
        let cur = matches!(&c.source, Source::File { path } if path == p);
        recent.radio(ID_RECENT + i as u32, &file_name(p), cur);
    }
    root.sub("Ostatnie pliki", recent);

    let bi = Menu::new();
    for (i, b) in BUILTINS.iter().enumerate() {
        let cur = matches!(&c.source, Source::Builtin { id } if id == b.id);
        bi.radio(ID_BUILTIN + i as u32, b.name, cur);
    }
    root.sub("Wbudowane tapety", bi);

    if m.monitors.len() > 1 {
        let mons = Menu::new();
        mons.radio(ID_MON_SEP, "Osobna tapeta na każdym monitorze", c.monitors == MonitorMode::Separate);
        mons.radio(ID_MON_SPAN, "Jedna tapeta rozciągnięta na wszystkie", c.monitors == MonitorMode::Span);
        if c.monitors == MonitorMode::Separate {
            mons.sep();
            mons.item(0, "Nowo wybrana tapeta trafi na:", false, false);
            mons.radio(ID_TARGET_ALL, "    wszystkie monitory", m.target.is_none());
            for (i, name) in m.monitors.iter().enumerate() {
                mons.radio(ID_TARGET + i as u32, &format!("    tylko {name}"), m.target == Some(i));
            }
        }
        root.sub("Kilka monitorów", mons);
    }
    root.sep();

    let cs = Menu::new();
    for (i, s) in CHARSETS.iter().enumerate() {
        cs.radio(ID_CHARSET + i as u32, s.name, c.charset == s.id);
    }
    cs.radio(ID_CHARSET_CUSTOM, &format!("Własny  ({})", c.custom_charset.chars().take(20).collect::<String>()), c.charset == CUSTOM_ID);
    root.sub("Zestaw znaków", cs);

    let fs = Menu::new();
    for (i, s) in FONT_SIZES.iter().enumerate() {
        fs.radio(ID_FONT + i as u32, &format!("{s} px"), c.font_size == *s);
    }
    root.sub("Rozmiar czcionki", fs);

    let co = Menu::new();
    let (fg, bg) = (c.fg(), c.bg());
    for (i, p) in COLOR_PRESETS.iter().enumerate() {
        let cur = p.mode == c.color_mode && p.bg == bg && (p.mode == ColorMode::Original || p.fg == fg);
        co.radio(ID_COLORS + i as u32, p.name, cur);
    }
    root.sub("Kolory", co);

    let br = Menu::new();
    for (i, v) in LEVELS.iter().enumerate() {
        br.radio(ID_BRIGHT + i as u32, &signed(*v), c.brightness == *v);
    }
    root.sub("Jasność", br);
    let ct = Menu::new();
    for (i, v) in LEVELS.iter().enumerate() {
        ct.radio(ID_CONTRAST + i as u32, &signed(*v), c.contrast == *v);
    }
    root.sub("Kontrast", ct);

    let fit = Menu::new();
    fit.radio(ID_FIT, "Wypełnij ekran (przytnij brzegi)", c.fit == Fit::Fill);
    fit.radio(ID_FIT + 1, "Zmieść cały obraz", c.fit == Fit::Fit);
    fit.radio(ID_FIT + 2, "Rozciągnij", c.fit == Fit::Stretch);
    root.sub("Dopasowanie obrazu", fit);
    root.item(ID_INVERT, "Odwróć jasność", c.invert, true);
    root.sep();
    root.item(ID_REFRESH, "Odśwież tapetę", false, true);
    root.item(ID_OPEN_CFG, "Otwórz plik ustawień (JSON)", false, true);
    root.item(ID_RELOAD, "Wczytaj ustawienia ponownie", false, true);
    root.sep();
    root.item(ID_EXIT, "Wyjście (przywróć poprzednią tapetę)", false, true);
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
