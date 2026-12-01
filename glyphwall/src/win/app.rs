//! Główna logika programu: ukryte okno, reakcja na menu i zdarzenia systemu.

use super::anim::{self, Animator};
use super::colors;
use super::input;
use super::settings;
use super::desktop;
use super::widget::{self, Btn};
use super::pause;
use super::render::{build_grid, write_png};
use super::tray::{self, Cmd, MenuModel, Tray, COLOR_PRESETS, WM_TRAY};
use super::util::{exe_path, log, trim_memory, wide};
use super::wallpaper::{union_rect, Monitor, Wallpaper};
use crate::builtin::{self, BUILTINS};
use crate::charsets::{CHARSETS, CUSTOM_ID};
use crate::config::{Config, Mode, MonitorMode, Paths, Source, State};
use crate::decode;
use crate::effects::{overlay::OVERLAYS, EFFECTS};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::HDC;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{RegisterPowerSettingNotification, POWERBROADCAST_SETTING};
use windows::Win32::System::RemoteDesktop::WTSRegisterSessionNotification;
use windows::Win32::System::SystemServices::{GUID_ACDC_POWER_SOURCE, GUID_CONSOLE_DISPLAY_STATE};
use windows::Win32::System::Threading::{CancelWaitableTimer, CreateWaitableTimerExW, SetWaitableTimer, INFINITE};
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const CLASS_NAME: PCWSTR = w!("GlyphwallMain");
pub const COPY_OPEN_FILE: usize = 1;
pub const COPY_PING: usize = 2;
pub const COPY_EXIT: usize = 3;

const WM_RUN_QUEUE: u32 = WM_APP + 2;
const WM_CHECK_PAUSE: u32 = WM_APP + 3;
const WM_REPAINT: u32 = WM_APP + 4;
const WM_WEATHER: u32 = WM_APP + 5;
const WM_MEDIA: u32 = WM_APP + 6;

const TIMER_TRAY_RETRY: usize = 1;
const TIMER_REAPPLY: usize = 2;
const TIMER_CHECK_WP: usize = 3;
const TIMER_PAUSE_CHECK: usize = 4;
const TIMER_PAUSE_POLL: usize = 5;
const TIMER_WEATHER: usize = 6;

static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static MAIN_HWND: AtomicIsize = AtomicIsize::new(0);

pub struct App {
    hwnd: HWND,
    paths: Paths,
    cfg: Config,
    state: State,
    tray: Tray,
    tray_ok: bool,
    tray_retries: u32,
    pending_balloon: Option<(String, String, bool)>,
    /// Na który monitor trafi nowo wybrana tapeta (None = wszystkie).
    target: Option<usize>,
    monitors: Vec<Monitor>,
    applying: bool,
    /// Czy nasza tapeta jest teraz ustawiona.
    static_active: bool,
    /// Tryb animowany: okna za ikonami.
    animator: Option<Animator>,
    /// Zegar klatek (budzi program tylko wtedy, gdy animacja działa).
    timer: HANDLE,
    timer_on: bool,
    timer_fps: u32,
    flags: pause::Flags,
    hook: Option<HWINEVENTHOOK>,
    /// Ostatni wiersz pogody (dla nakładki).
    weather: String,
    /// Ostatnio zapisane w dzienniku warunki pauzy.
    last_pause_info: String,
    /// Co teraz gra (wiersz nakładki).
    music: String,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Dostęp do stanu programu. Jeśli stan jest już w użyciu (Windows wywołał
/// nas ponownie w trakcie pracy), wiadomość jest pomijana.
fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)))
}

fn monitor_label(i: usize, m: &Monitor) -> String {
    format!("Monitor {} ({}×{})", i + 1, m.w(), m.h())
}

impl App {
    fn balloon(&mut self, title: &str, text: &str, error: bool) {
        if self.tray_ok {
            self.tray.balloon(title, text, error);
        } else {
            self.pending_balloon = Some((title.into(), text.into(), error));
        }
    }

    fn save_cfg(&mut self) {
        if let Err(e) = self.cfg.save(&self.paths.config) {
            log(&format!("Nie zapisano ustawień: {e}"));
        }
    }

    fn menu_model(&mut self) -> MenuModel {
        if self.monitors.is_empty() {
            self.monitors = Wallpaper::new().monitors();
        }
        MenuModel {
            cfg: self.cfg.clone(),
            monitors: self.monitors.iter().enumerate().map(|(i, m)| monitor_label(i, m)).collect(),
            target: self.target,
            paused: self.flags.manual,
        }
    }

    fn command(&mut self, cmd: Cmd) {
        log(&format!("Polecenie: {cmd:?}"));
        match cmd {
            Cmd::Load => self.open_picker(),
            Cmd::Recent(i) => {
                if let Some(p) = self.cfg.recent_files.get(i).cloned() {
                    self.set_source(Source::File { path: p });
                }
            }
            Cmd::Builtin(i) => {
                if let Some(b) = BUILTINS.get(i) {
                    self.set_source(Source::Builtin { id: b.id.into() });
                }
            }
            Cmd::Target(t) => self.target = t,
            Cmd::Monitors(m) => {
                self.cfg.monitors = m;
                self.changed();
            }
            Cmd::Charset(i) => {
                self.cfg.charset = match i {
                    Some(i) => CHARSETS[i].id.into(),
                    None => CUSTOM_ID.into(),
                };
                self.changed();
            }
            Cmd::FontSize(s) => {
                self.cfg.font_size = s;
                self.changed();
            }
            Cmd::Colors(i) => {
                let p = &COLOR_PRESETS[i];
                self.cfg.color_mode = p.mode;
                self.cfg.bg_color = crate::color::to_hex(p.bg);
                if p.mode == crate::convert::ColorMode::Mono {
                    self.cfg.fg_color = crate::color::to_hex(p.fg);
                }
                self.changed();
            }
            Cmd::Brightness(v) => {
                self.cfg.brightness = v;
                self.changed();
            }
            Cmd::Contrast(v) => {
                self.cfg.contrast = v;
                self.changed();
            }
            Cmd::Fit(f) => {
                self.cfg.fit = f;
                self.changed();
            }
            Cmd::Invert => {
                self.cfg.invert = !self.cfg.invert;
                self.changed();
            }
            Cmd::Refresh => self.apply(),
            Cmd::OpenConfig => {
                self.save_cfg();
                let p = HSTRING::from(self.paths.config.as_os_str());
                unsafe {
                    ShellExecuteW(None, w!("open"), w!("notepad.exe"), &p, PCWSTR::null(), SW_SHOWNORMAL);
                }
            }
            Cmd::Reload => {
                let (cfg, err) = Config::load(&self.paths.config);
                self.cfg = cfg;
                if let Some(e) = err {
                    self.balloon("Settings file error", &e, true);
                }
                self.apply();
            }
            Cmd::Mode(m) => {
                self.cfg.mode = m;
                self.changed();
            }
            Cmd::Effect(i) => {
                if let Some(e) = EFFECTS.get(i) {
                    if self.cfg.mode == Mode::Static {
                        // Wybór tapety animowanej = przejście do trybu animowanego.
                        self.cfg.mode = Mode::Animated;
                    }
                    self.set_source(Source::Builtin { id: e.id.into() });
                }
            }
            Cmd::Overlay(i) => {
                if let Some(o) = OVERLAYS.get(i) {
                    self.cfg.overlay_effect = o.0.into();
                    self.changed();
                }
            }
            Cmd::Fps(f) => {
                self.cfg.fps = f;
                self.save_cfg();
                self.update_timer();
            }
            Cmd::Pause => {
                self.flags.manual = !self.flags.manual;
                self.update_timer();
                self.update_tip();
                self.refresh_widget(false);
            }
            Cmd::AutoPause(i) => {
                match i {
                    0 => self.cfg.pause_fullscreen = !self.cfg.pause_fullscreen,
                    1 => self.cfg.pause_covered = !self.cfg.pause_covered,
                    2 => self.cfg.pause_locked = !self.cfg.pause_locked,
                    _ => self.cfg.pause_battery = !self.cfg.pause_battery,
                }
                self.save_cfg();
                self.check_pause();
            }
            Cmd::Next(d) => self.next_wallpaper(d),
            Cmd::OpenColors => self.open_colors(),
            Cmd::SetColor(key, slot, val) => self.set_color(key, slot, val),
            Cmd::ToggleButtons => {
                self.cfg.show_buttons = !self.cfg.show_buttons;
                self.save_cfg();
                self.refresh_widget(true);
            }
            Cmd::ShowMenu => {}
            Cmd::WeatherCity => input::ask("Glyphwall – weather", "Your city (e.g. Warsaw, London, New York):", &self.cfg.weather_city, on_city),
            Cmd::SetWeatherCity(c) => {
                self.cfg.weather_city = c.lines().next().unwrap_or("").trim().chars().take(60).collect();
                if !self.cfg.weather_city.is_empty() {
                    self.cfg.hud_weather = true;
                }
                self.weather.clear();
                self.hud_changed();
                self.refresh_weather();
            }
            Cmd::OpenLog => {
                let p = HSTRING::from(self.paths.log.as_os_str());
                unsafe {
                    ShellExecuteW(None, w!("open"), w!("notepad.exe"), &p, PCWSTR::null(), SW_SHOWNORMAL);
                }
            }
            Cmd::OpenSettings => {
                let mut walls: Vec<(Cmd, String, bool)> = vec![(
                    Cmd::Builtin(0),
                    "Glyphwall (welcome screen)".into(),
                    matches!(&self.cfg.source, Source::Builtin { id } if id == "welcome"),
                )];
                for (i, e) in EFFECTS.iter().enumerate().filter(|(_, e)| crate::effects::is_ready(e)) {
                    let cur = matches!(&self.cfg.source, Source::Builtin { id } if id == e.id);
                    walls.push((Cmd::Effect(i), format!("{} · {}", e.category, e.name), cur));
                }
                let m = settings::Model { cfg: self.cfg.clone(), paused: self.flags.manual, autostart: super::util::autostart_enabled(), walls };
                settings::open(m, on_settings);
            }
            Cmd::Autostart(on) => {
                if super::util::set_autostart(on) {
                    self.cfg.autostart = on;
                    self.save_cfg();
                } else {
                    self.balloon("Error", "Could not change the Windows startup setting.", true);
                }
            }
            Cmd::HudToggle(i) => {
                let c = &mut self.cfg;
                match i {
                    0 => c.hud_clock = !c.hud_clock,
                    1 => c.hud_seconds = !c.hud_seconds,
                    2 => c.hud_date = !c.hud_date,
                    3 => c.hud_system = !c.hud_system,
                    4 => c.hud_panel = !c.hud_panel,
                    5 => c.hud_invert = !c.hud_invert,
                    6 => c.hud_weather = !c.hud_weather,
                    7 => c.weather_fahrenheit = !c.weather_fahrenheit,
                    _ => c.hud_music = !c.hud_music,
                }
                if i == 8 {
                    super::media::watch(self.cfg.hud_music, self.hwnd, WM_MEDIA);
                }
                if i == 6 && self.cfg.hud_weather && self.cfg.weather_city.trim().is_empty() {
                    // Pierwsze włączenie pogody – zapytaj o miasto.
                    input::ask("Glyphwall – weather", "Your city (e.g. Warsaw, London, New York):", "", on_city);
                }
                self.hud_changed();
                if i == 6 || i == 7 {
                    self.refresh_weather();
                }
            }
            Cmd::HudSize(i) => {
                self.cfg.hud_size = crate::hud::SIZES[i].0.into();
                self.hud_changed();
            }
            Cmd::HudPos(i) => {
                self.cfg.hud_position = crate::hud::POSITIONS[i].0.into();
                self.hud_changed();
            }
            Cmd::HudText => input::ask("Glyphwall – custom text", "Text shown on the wallpaper (up to 6 lines, empty = none):", &self.cfg.hud_text, on_hud_text),
            Cmd::SetHudText(t) => {
                self.cfg.hud_text = t.lines().take(6).map(|l| l.chars().take(80).collect::<String>()).collect::<Vec<_>>().join("\n");
                self.hud_changed();
            }
            Cmd::HudColor => {
                let d = Config::default();
                let hc = crate::color::parse_hex(&self.cfg.hud_color).unwrap_or(0xD9D9D9);
                let def = crate::color::parse_hex(&d.hud_color).unwrap_or(0xD9D9D9);
                colors::open("Overlays", "__hud".into(), vec![colors::Entry { id: "text".into(), name: "Overlay text".into(), color: hc, default: def }], on_color);
            }
            Cmd::Exit => self.exit(),
            Cmd::OpenFile(p) => self.open_file(&p),
            Cmd::Ping => self.balloon("Glyphwall is already running", "Its icon is in the system tray next to the clock (sometimes under the ^ arrow).", false),
        }
    }

    fn changed(&mut self) {
        self.save_cfg();
        self.apply();
    }

    /// Otwiera okno wyboru pliku w osobnym, krótko żyjącym procesie –
    /// dzięki temu główny program nie ładuje do pamięci rozszerzeń
    /// Eksploratora i zostaje lekki.
    fn open_picker(&mut self) {
        unsafe {
            let _ = AllowSetForegroundWindow(ASFW_ANY);
        }
        if let Err(e) = std::process::Command::new(exe_path()).arg("--pick").spawn() {
            self.balloon("Error", &format!("Could not open the file picker: {e}"), true);
        }
    }

    pub fn open_file(&mut self, path: &str) {
        let path = path.trim().trim_matches('"').to_string();
        if path.is_empty() {
            return;
        }
        self.set_source(Source::File { path });
    }

    fn set_source(&mut self, src: Source) {
        if let Source::File { path } = &src {
            let p = Path::new(path);
            let check = match decode::detect(p) {
                Ok(decode::Kind::Text) => decode::load_text(p).map(|_| ()),
                Ok(_) => decode::load_image(p).map(|_| ()),
                Err(e) => Err(e),
            };
            if let Err(e) = check {
                let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                self.balloon("This file cannot be used", &format!("{name}: {e}"), true);
                trim_memory();
                return;
            }
            self.cfg.add_recent(path);
        }
        if self.monitors.is_empty() {
            self.monitors = Wallpaper::new().monitors();
        }
        match (self.cfg.monitors, self.target) {
            (MonitorMode::Separate, Some(i)) if i < self.monitors.len() => {
                self.cfg.monitor_sources.insert(self.monitors[i].id.clone(), src);
            }
            _ => {
                self.cfg.source = src;
                self.cfg.monitor_sources.clear();
            }
        }
        self.changed();
    }

    pub fn apply(&mut self) {
        self.applying = true;
        let t0 = std::time::Instant::now();
        let r = match self.cfg.mode {
            Mode::Static => {
                self.stop_anim();
                self.apply_static().map(|w| {
                    self.static_active = true;
                    w
                })
            }
            Mode::Animated => {
                // Pod animacją ma leżeć zwykła tapeta użytkownika.
                if self.static_active || self.state.backup.is_some() {
                    self.restore_wallpaper();
                }
                match self.start_anim() {
                    Ok(w) => Ok(w),
                    Err(e) => {
                        log(&format!("Animacja niedostępna: {e}"));
                        self.balloon("Could not start the animation", &format!("{e}. Switching to a static wallpaper."), true);
                        self.apply_static().map(|w| {
                            self.static_active = true;
                            w
                        })
                    }
                }
            }
        };
        self.applying = false;
        match r {
            Ok(warnings) => {
                if !warnings.is_empty() {
                    self.balloon("Some wallpapers could not be loaded", &warnings.join("\n"), true);
                }
                log(&format!("Tapeta ustawiona w {} ms ({:?})", t0.elapsed().as_millis(), self.cfg.mode));
            }
            Err(e) => {
                log(&format!("Błąd: {e}"));
                self.balloon("Could not set the wallpaper", &e, true);
            }
        }
        self.update_tip();
        self.refresh_widget(true);
        trim_memory();
    }

    fn source_name(&self) -> String {
        match &self.cfg.source {
            Source::Builtin { id } => builtin::name_of(id).to_string(),
            Source::File { path } => Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        }
    }

    /// Przyciski na pulpicie: utwórz (albo tylko odśwież nazwę i stan pauzy).
    fn refresh_widget(&mut self, recreate: bool) {
        if !self.cfg.show_buttons {
            widget::hide();
            return;
        }
        let name = self.source_name();
        if recreate || !widget::alive() {
            let host = self.animator.as_ref().map(|a| a.host).or_else(desktop::find_host);
            if let Some(h) = host {
                // Przyciski pod nakładką z zegarem (jeśli jest), inaczej w rogu.
                let anchor = match self.animator.as_ref().and_then(|a| a.hud_rect()) {
                    Some(r) => widget::Anchor::Under(r),
                    None => widget::Anchor::Corner,
                };
                let style = widget::Style {
                    font: self.cfg.font.clone(),
                    font_px: self.animator.as_ref().map(|a| a.hud_font_px()).unwrap_or(14),
                    color: crate::color::parse_hex(&self.cfg.hud_color).unwrap_or(0xD9D9D9),
                    panel: self.cfg.hud_panel || matches!(anchor, widget::Anchor::Corner),
                };
                widget::show(&h, &name, self.flags.manual, anchor, style, on_widget);
            }
        } else {
            widget::update(&name, self.flags.manual);
        }
    }

    /// Kolejna/poprzednia tapeta z listy wbudowanych.
    fn next_wallpaper(&mut self, delta: i32) {
        let mut ids: Vec<&str> = vec!["welcome"];
        ids.extend(EFFECTS.iter().filter(|e| crate::effects::is_ready(e)).map(|e| e.id));
        let cur = match &self.cfg.source {
            Source::Builtin { id } => ids.iter().position(|x| x == id),
            _ => None,
        };
        let n = ids.len() as i32;
        let next = match cur {
            Some(i) => (i as i32 + delta).rem_euclid(n),
            None => if delta >= 0 { 1.min(n - 1) } else { n - 1 },
        };
        self.target = None;
        self.set_source(Source::Builtin { id: ids[next as usize].to_string() });
    }

    /// Okno kolorów dla bieżącej tapety.
    fn open_colors(&mut self) {
        let (key, title, entries) = match &self.cfg.source {
            Source::Builtin { id } => {
                let slots = crate::effects::find(id).map(|e| (e.make)().colors()).unwrap_or(&[]);
                let cur = self.cfg.colors_for(id, slots);
                let entries = slots
                    .iter()
                    .zip(cur)
                    .map(|(s, c)| colors::Entry { id: s.id.into(), name: s.name.into(), color: c, default: s.default })
                    .collect();
                (id.clone(), builtin::name_of(id).to_string(), entries)
            }
            Source::File { .. } => {
                let d = Config::default();
                let entries = vec![
                    colors::Entry { id: "fg".into(), name: "Characters (single-color mode)".into(), color: self.cfg.fg(), default: d.fg() },
                    colors::Entry { id: "bg".into(), name: "Background".into(), color: self.cfg.bg(), default: d.bg() },
                ];
                ("__file".to_string(), self.source_name(), entries)
            }
        };
        colors::open(&title, key, entries, on_color);
    }

    /// Pobierz pogodę teraz (w tle) i ustaw kolejne odświeżenie za 30 min.
    fn refresh_weather(&mut self) {
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER_WEATHER);
        }
        if !self.cfg.hud_weather || self.cfg.weather_city.trim().is_empty() || self.animator.is_none() {
            return;
        }
        super::weather::spawn(self.cfg.weather_city.clone(), self.hwnd, WM_WEATHER);
        unsafe {
            SetTimer(Some(self.hwnd), TIMER_WEATHER, 30 * 60 * 1000, None);
        }
    }

    /// Zmienił się utwór (albo muzyka ucichła).
    fn on_media(&mut self, m: Option<(String, String)>) {
        self.music = m.map(|(a, t)| crate::hud::music_line(&a, &t)).unwrap_or_default();
        let line = self.music.clone();
        let before = self.animator.as_ref().and_then(|a| a.hud_rect());
        if let Some(a) = self.animator.as_mut() {
            a.set_music(line);
        }
        // Panel urósł albo się zmniejszył o wiersz – przyciski idą za nim.
        if self.animator.as_ref().and_then(|a| a.hud_rect()) != before {
            self.refresh_widget(true);
        }
    }

    fn on_weather(&mut self, r: Result<super::weather::Weather, String>) {
        match r {
            Ok(w) => {
                self.weather = crate::hud::weather_line(w.temp_c, w.code, &w.place, self.cfg.weather_fahrenheit);
                log(&format!("Pogoda: {}", self.weather));
            }
            Err(e) => {
                log(&format!("Pogoda: błąd {e}"));
                if e.contains("not found") {
                    self.balloon("Weather", &format!("{e}. Set your city in Settings → Overlays."), true);
                }
                if self.weather.is_empty() {
                    self.weather = "WEATHER UNAVAILABLE".into();
                }
                // Ponów za 10 minut.
                unsafe {
                    SetTimer(Some(self.hwnd), TIMER_WEATHER, 10 * 60 * 1000, None);
                }
            }
        }
        let line = self.weather.clone();
        if let Some(a) = self.animator.as_mut() {
            a.set_weather(line);
        }
    }

    /// Zmieniły się ustawienia nakładki.
    fn hud_changed(&mut self) {
        self.save_cfg();
        let hud = self.cfg.hud();
        if let Some(a) = self.animator.as_mut() {
            a.set_hud(hud);
        }
        self.update_timer();
        // Przyciski idą za nakładką (inna pozycja/rozmiar).
        self.refresh_widget(true);
    }

    fn set_color(&mut self, key: String, slot: String, val: Option<u32>) {
        if key == "__hud" {
            self.cfg.hud_color = match val {
                Some(c) => crate::color::to_hex(c),
                None => Config::default().hud_color,
            };
            let _ = slot;
            self.hud_changed();
            return;
        }
        if key == "__file" {
            let d = Config::default();
            match (slot.as_str(), val) {
                ("fg", Some(c)) => self.cfg.fg_color = crate::color::to_hex(c),
                ("bg", Some(c)) => self.cfg.bg_color = crate::color::to_hex(c),
                _ => {
                    self.cfg.fg_color = d.fg_color;
                    self.cfg.bg_color = d.bg_color;
                }
            }
            self.changed();
            return;
        }
        match val {
            Some(c) => {
                self.cfg.effect_colors.entry(key.clone()).or_default().insert(slot, crate::color::to_hex(c));
            }
            None => {
                self.cfg.effect_colors.remove(&key);
            }
        }
        self.save_cfg();
        let slots = crate::effects::find(&key).map(|e| (e.make)().colors()).unwrap_or(&[]);
        let colors = self.cfg.colors_for(&key, slots);
        match self.animator.as_mut() {
            Some(a) => a.recolor(&key, &colors),
            None => self.apply(),
        }
    }

    // ---------------------------------------------------------------------
    // Tryb animowany
    // ---------------------------------------------------------------------

    fn start_anim(&mut self) -> Result<Vec<String>, String> {
        self.stop_anim();
        let mons = Wallpaper::new().monitors();
        self.monitors = mons.clone();
        let (a, warnings) = Animator::start(anim::targets(&mons, &self.cfg), &self.cfg)?;
        self.animator = Some(a);
        super::media::watch(self.cfg.hud_music, self.hwnd, WM_MEDIA);
        if !self.music.is_empty() {
            let line = self.music.clone();
            if let Some(a) = self.animator.as_mut() {
                a.set_music(line);
            }
        }
        if !self.weather.is_empty() {
            let line = self.weather.clone();
            if let Some(a) = self.animator.as_mut() {
                a.set_weather(line);
            }
        } else {
            self.refresh_weather();
        }
        unsafe {
            if self.hook.is_none() {
                let h = SetWinEventHook(0x0003, 0x0017, None, Some(win_event), 0, 0, 0x0000 | 0x0002);
                if !h.is_invalid() {
                    self.hook = Some(h);
                }
            }
            SetTimer(Some(self.hwnd), TIMER_PAUSE_POLL, 1500, None);
        }
        self.check_pause();
        Ok(warnings)
    }

    fn stop_anim(&mut self) {
        if let Some(a) = self.animator.take() {
            a.stop();
        }
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER_PAUSE_POLL);
            if let Some(h) = self.hook.take() {
                let _ = UnhookWinEvent(h);
            }
        }
        self.update_timer();
    }

    fn global_pause(&self) -> bool {
        let f = &self.flags;
        f.manual
            || f.display_off
            || (self.cfg.pause_locked && f.locked)
            || (self.cfg.pause_battery && f.battery)
            || (self.cfg.pause_fullscreen && f.fullscreen)
    }

    /// Sprawdza warunki pauzy (pełny ekran, zasłonięty pulpit, bateria).
    fn check_pause(&mut self) {
        let Some(a) = self.animator.as_mut() else {
            self.update_timer();
            return;
        };
        if !a.alive() {
            // Eksplorator został zrestartowany – okna zniknęły.
            unsafe {
                SetTimer(Some(self.hwnd), TIMER_REAPPLY, 1500, None);
            }
            return;
        }
        let fs = pause::fullscreen_reason();
        self.flags.fullscreen = fs.is_some();
        self.flags.battery = pause::on_battery();
        let cov_by = pause::covered_by(&a.monitor_rects());
        // Dziennik: powód pauzy (tylko gdy się zmienia).
        let mut why = Vec::new();
        if let Some(f) = &fs {
            why.push(format!("pełny ekran: {f}"));
        }
        if self.flags.battery {
            why.push("bateria".into());
        }
        for (i, c) in cov_by.iter().enumerate() {
            if let Some(c) = c {
                why.push(format!("monitor {} zasłonięty przez {c}", i + 1));
            }
        }
        let why = why.join("; ");
        if why != self.last_pause_info {
            log(&format!("Warunki pauzy: {}", if why.is_empty() { "brak" } else { &why }));
            self.last_pause_info = why;
        }
        let cov: Vec<bool> = cov_by.iter().map(|c| c.is_some()).collect();
        for (s, c) in a.surfaces.iter_mut().zip(cov) {
            if s.covered && !c {
                // Odsłonięty pulpit: dorysuj to, co mogło się nie odświeżyć.
                unsafe {
                    let _ = windows::Win32::Graphics::Gdi::InvalidateRect(Some(s.hwnd), None, false);
                }
            }
            s.covered = c;
        }
        self.update_timer();
    }

    /// Włącza zegar klatek tylko wtedy, gdy coś faktycznie trzeba animować.
    fn update_timer(&mut self) {
        let need = !self.global_pause() && self.animator.as_ref().is_some_and(|a| a.needs_frames(false, self.cfg.pause_covered));
        let fps = self.cfg.fps.clamp(1, 60);
        unsafe {
            if need && (!self.timer_on || self.timer_fps != fps) {
                let period = (1000 / fps).max(1);
                let due: i64 = -(period as i64) * 10_000;
                if SetWaitableTimer(self.timer, &due, period as i32, None, None, false).is_ok() {
                    if !self.timer_on {
                        if let Some(a) = self.animator.as_mut() {
                            a.reset_clock();
                        }
                    }
                    self.timer_on = true;
                    self.timer_fps = fps;
                    log(&format!("Animacja: start ({fps} FPS)"));
                }
            } else if !need && self.timer_on {
                let _ = CancelWaitableTimer(self.timer);
                self.timer_on = false;
                log(&format!("Animacja: pauza {:?}", self.flags));
            } else if !need && self.animator.is_some() && !self.timer_on && self.timer_fps != u32::MAX {
                // Animacja nie wystartowała – zapisz dlaczego (raz).
                log(&format!("Animacja: wstrzymana od startu {:?}, pauza przy zasłonięciu: {}", self.flags, self.cfg.pause_covered));
                self.timer_fps = u32::MAX;
            }
        }
        self.update_tip();
    }

    fn tick(&mut self) {
        let pc = self.cfg.pause_covered;
        if let Some(a) = self.animator.as_mut() {
            a.tick(pc);
        }
    }

    fn update_tip(&self) {
        let name = match &self.cfg.source {
            Source::Builtin { id } => builtin::name_of(id).to_string(),
            Source::File { path } => Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        };
        let f = &self.flags;
        let state = if self.animator.is_none() {
            ""
        } else if f.manual {
            " (paused)"
        } else if f.display_off {
            " (paused: screen off)"
        } else if self.cfg.pause_locked && f.locked {
            " (paused: screen locked)"
        } else if self.cfg.pause_battery && f.battery {
            " (paused: on battery)"
        } else if self.cfg.pause_fullscreen && f.fullscreen {
            " (paused: full-screen app)"
        } else if self.cfg.pause_covered && self.animator.as_ref().is_some_and(|a| a.surfaces.iter().all(|s| s.covered)) {
            " (paused: desktop covered)"
        } else {
            ""
        };
        self.tray.set_tip(&format!("Glyphwall – {name}{state}"));
    }

    fn apply_static(&mut self) -> Result<Vec<String>, String> {
        let wp = Wallpaper::new();
        let mons = wp.monitors();
        self.monitors = mons.clone();
        if self.target.is_some_and(|t| t >= mons.len()) {
            self.target = None;
        }
        let dd = self.paths.data_dir.clone();
        if self.state.backup.is_none() && !wp.is_ours(&mons, &dd) {
            self.state.backup = Some(wp.backup(&mons, &dd));
            self.state.save(&self.paths.state);
        }
        // Nowa nazwa pliku przy każdej zmianie – Windows nie odświeża tapety,
        // jeśli ścieżka się nie zmieniła.
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        let mut warnings = Vec::new();
        let mut created: Vec<PathBuf> = Vec::new();
        if self.cfg.monitors == MonitorMode::Span && mons.len() > 1 {
            let u = union_rect(&mons);
            let (w, h) = ((u.right - u.left) as usize, (u.bottom - u.top) as usize);
            let dpi = mons.iter().find(|m| m.rect.left <= 0 && m.rect.top <= 0 && m.rect.right > 0 && m.rect.bottom > 0).unwrap_or(&mons[0]).dpi;
            let (grid, mut atlas) = build_grid(&self.cfg.source, w, h, dpi, &self.cfg)?;
            let path = dd.join(format!("tapeta_{stamp}_wszystkie.png"));
            write_png(&grid, &mut atlas, w, h, self.cfg.bg(), &path)?;
            wp.set_span(&path)?;
            created.push(path);
        } else {
            let mut items = Vec::new();
            for (i, m) in mons.iter().enumerate() {
                let src = self.cfg.source_for(&m.id).clone();
                let (grid, mut atlas) = match build_grid(&src, m.w(), m.h(), m.dpi, &self.cfg) {
                    Ok(x) => x,
                    Err(e) => {
                        warnings.push(format!("{}: {e}", monitor_label(i, m)));
                        build_grid(&Source::default(), m.w(), m.h(), m.dpi, &self.cfg)?
                    }
                };
                let path = dd.join(format!("tapeta_{stamp}_monitor{}.png", i + 1));
                write_png(&grid, &mut atlas, m.w(), m.h(), self.cfg.bg(), &path)?;
                items.push((m.id.clone(), path.clone()));
                created.push(path);
            }
            wp.set_per_monitor(&items)?;
        }
        cleanup_generated(&dd, &created);
        Ok(warnings)
    }

    fn restore_wallpaper(&mut self) {
        if let Some(b) = self.state.backup.take() {
            Wallpaper::new().restore(&b);
            self.state.save(&self.paths.state);
        }
        self.static_active = false;
        cleanup_generated(&self.paths.data_dir, &[]);
    }

    fn exit(&mut self) {
        widget::hide();
        colors::close();
        settings::close();
        self.stop_anim();
        self.restore_wallpaper();
        self.tray.remove();
        self.save_cfg();
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }

    fn on_timer(&mut self, id: usize) {
        if id == TIMER_PAUSE_POLL {
            self.check_pause();
            return;
        }
        unsafe {
            let _ = KillTimer(Some(self.hwnd), id);
        }
        match id {
            TIMER_TRAY_RETRY => self.add_tray(),
            TIMER_PAUSE_CHECK => self.check_pause(),
            TIMER_WEATHER => self.refresh_weather(),
            TIMER_REAPPLY => {
                self.monitors.clear();
                if self.static_active || self.animator.is_some() {
                    self.apply();
                }
            }
            TIMER_CHECK_WP => {
                if self.static_active && !self.applying {
                    let wp = Wallpaper::new();
                    let mons = wp.monitors();
                    if !wp.is_ours(&mons, &self.paths.data_dir) {
                        // Użytkownik sam wybrał tapetę w ustawieniach Windows –
                        // nie walczymy z nim i nie "przywracamy" starej.
                        log("Tapeta zmieniona poza programem");
                        self.state.backup = None;
                        self.state.save(&self.paths.state);
                        self.static_active = false;
                        self.balloon(
                            "Wallpaper changed in Windows settings",
                            "Glyphwall will not overwrite it. To go back to ASCII, pick a wallpaper from the menu.",
                            false,
                        );
                    }
                }
            }
            _ => {}
        }
    }

    fn add_tray(&mut self) {
        self.tray_ok = self.tray.add();
        if self.tray_ok {
            self.update_tip();
            if let Some((t, m, e)) = self.pending_balloon.take() {
                self.tray.balloon(&t, &m, e);
            }
        } else if self.tray_retries < 60 {
            self.tray_retries += 1;
            unsafe {
                SetTimer(Some(self.hwnd), TIMER_TRAY_RETRY, 2000, None);
            }
        }
    }
}

/// Usuwa wygenerowane przez nas pliki tapet (poza podanymi).
fn cleanup_generated(dir: &Path, keep: &[PathBuf]) {
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if name.starts_with("tapeta_") && name.ends_with(".png") && !keep.contains(&p) {
                let _ = std::fs::remove_file(&p);
            }
        }
    }
}

fn show_menu(hwnd: HWND) {
    let Some(model) = with_app(|a| a.menu_model()) else { return };
    if let Some(cmd) = tray::show_menu(hwnd, &model) {
        defer(hwnd, cmd);
    }
}

thread_local! {
    static QUEUE: RefCell<std::collections::VecDeque<Cmd>> = const { RefCell::new(std::collections::VecDeque::new()) };
}

/// Polecenia wykonujemy z kolejki, a nie od razu: w trakcie obsługi
/// wiadomości wysłanej przez inny proces (np. WM_COPYDATA) Windows
/// blokuje wywołania COM do Eksploratora, a ustawianie tapety ich wymaga.
fn defer(hwnd: HWND, cmd: Cmd) {
    QUEUE.with(|q| q.borrow_mut().push_back(cmd));
    unsafe {
        let _ = PostMessageW(Some(hwnd), WM_RUN_QUEUE, WPARAM(0), LPARAM(0));
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TRAY => {
            match lp.0 as u32 {
                WM_RBUTTONUP | WM_CONTEXTMENU => show_menu(hwnd),
                WM_LBUTTONDBLCLK => defer(hwnd, Cmd::Load),
                _ => {}
            }
            LRESULT(0)
        }
        WM_RUN_QUEUE => {
            while let Some(cmd) = QUEUE.with(|q| q.borrow_mut().pop_front()) {
                if cmd == Cmd::ShowMenu {
                    show_menu(hwnd);
                } else {
                    with_app(|a| a.command(cmd));
                }
            }
            LRESULT(0)
        }
        WM_COPYDATA => {
            let cds = &*(lp.0 as *const COPYDATASTRUCT);
            let text = if cds.lpData.is_null() || cds.cbData < 2 {
                String::new()
            } else {
                let s = std::slice::from_raw_parts(cds.lpData as *const u16, cds.cbData as usize / 2);
                String::from_utf16_lossy(s).trim_end_matches('\0').to_string()
            };
            match cds.dwData {
                COPY_OPEN_FILE => defer(hwnd, Cmd::OpenFile(text)),
                COPY_EXIT => defer(hwnd, Cmd::Exit),
                COPY_PING => {
                    // Inny plik .exe (np. nowa wersja) – ustępujemy mu miejsca.
                    if !text.is_empty() && text != super::util::exe_signature() {
                        log("Uruchomiono inną wersję programu – zamykanie tej kopii");
                        defer(hwnd, Cmd::Exit);
                        return LRESULT(2);
                    }
                    defer(hwnd, Cmd::Ping);
                    // 3 = ten sam plik .exe (starsze wersje programu zwracają 1).
                    return LRESULT(3);
                }
                _ => {}
            }
            LRESULT(1)
        }
        WM_TIMER => {
            with_app(|a| a.on_timer(wp.0));
            LRESULT(0)
        }
        WM_CHECK_PAUSE => {
            // Zmiana okna na pierwszym planie itp. – sprawdź za chwilę.
            SetTimer(Some(hwnd), TIMER_PAUSE_CHECK, 300, None);
            LRESULT(0)
        }
        WM_MEDIA => {
            let m = *Box::from_raw(lp.0 as *mut Option<(String, String)>);
            with_app(|a| a.on_media(m));
            LRESULT(0)
        }
        WM_WEATHER => {
            let r = *Box::from_raw(lp.0 as *mut Result<super::weather::Weather, String>);
            with_app(|a| a.on_weather(r));
            LRESULT(0)
        }
        WM_REPAINT => {
            with_app(|a| {
                if let Some(an) = &a.animator {
                    an.repaint_all();
                }
            });
            LRESULT(0)
        }
        WM_WTSSESSION_CHANGE => {
            // 7 = blokada, 8 = odblokowanie, 2/1 = odłączenie/podłączenie konsoli
            let code = wp.0 as u32;
            with_app(|a| {
                match code {
                    7 | 2 => a.flags.locked = true,
                    8 | 1 => a.flags.locked = false,
                    _ => {}
                }
                a.update_timer();
            });
            LRESULT(0)
        }
        WM_POWERBROADCAST => {
            match wp.0 as u32 {
                0x8013 => {
                    // PBT_POWERSETTINGCHANGE: ekran włączony/wyłączony, zasilanie
                    let ps = &*(lp.0 as *const POWERBROADCAST_SETTING);
                    let v = ps.Data[0];
                    let guid = ps.PowerSetting;
                    with_app(|a| {
                        if guid == GUID_CONSOLE_DISPLAY_STATE {
                            a.flags.display_off = v == 0;
                        } else if guid == GUID_ACDC_POWER_SOURCE {
                            a.flags.battery = v != 0;
                        }
                        a.update_timer();
                    });
                }
                0x000A => {
                    with_app(|a| a.check_pause());
                }
                0x0012 | 0x0007 => {
                    // Wybudzenie ze snu – sprawdź okna i pauzę.
                    SetTimer(Some(hwnd), TIMER_PAUSE_CHECK, 1000, None);
                }
                _ => {}
            }
            LRESULT(1)
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED => {
            // Zmiana rozdzielczości / podłączenie monitora: przerysuj po chwili.
            SetTimer(Some(hwnd), TIMER_REAPPLY, 2000, None);
            LRESULT(0)
        }
        WM_SETTINGCHANGE => {
            if wp.0 == SPI_SETDESKWALLPAPER.0 as usize {
                let busy = with_app(|a| a.applying).unwrap_or(true);
                if !busy {
                    SetTimer(Some(hwnd), TIMER_CHECK_WP, 1500, None);
                }
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_QUERYENDSESSION => LRESULT(1),
        WM_ENDSESSION => {
            if wp.0 != 0 {
                // Wylogowanie/wyłączenie: jeśli program nie startuje z Windows,
                // przywracamy tapetę użytkownika.
                with_app(|a| {
                    if !a.cfg.autostart {
                        a.restore_wallpaper();
                    }
                    a.save_cfg();
                });
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        m if m != 0 && m == TASKBAR_CREATED.load(Ordering::Relaxed) => {
            // Eksplorator został uruchomiony ponownie – ikona i okna animacji zniknęły.
            with_app(|a| {
                a.tray_retries = 0;
                a.add_tray();
                if a.animator.is_some() {
                    SetTimer(Some(hwnd), TIMER_REAPPLY, 1500, None);
                }
            });
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

pub fn run(paths: Paths, file_arg: Option<String>) {
    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let big_icon = LoadIconW(Some(hinst.into()), PCWSTR(1 as _)).unwrap_or_default();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: hinst.into(),
            lpszClassName: CLASS_NAME,
            hIcon: big_icon,
            ..Default::default()
        };
        RegisterClassW(&wc);
        let tb = wide("TaskbarCreated");
        TASKBAR_CREATED.store(RegisterWindowMessageW(PCWSTR(tb.as_ptr())), Ordering::Relaxed);
        let hwnd = match CreateWindowExW(
            WS_EX_TOOLWINDOW,
            CLASS_NAME,
            w!("Glyphwall"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(hinst.into()),
            None,
        ) {
            Ok(h) => h,
            Err(e) => {
                log(&format!("Nie można utworzyć okna: {e}"));
                return;
            }
        };
        let cx = GetSystemMetrics(SM_CXSMICON);
        let cy = GetSystemMetrics(SM_CYSMICON);
        let small_icon = LoadImageW(Some(hinst.into()), PCWSTR(1 as _), IMAGE_ICON, cx, cy, LR_DEFAULTCOLOR)
            .map(|h| HICON(h.0))
            .unwrap_or(big_icon);

        MAIN_HWND.store(hwnd.0 as isize, Ordering::Relaxed);
        anim::register_class();
        widget::register_class();
        input::register_class();
        settings::register_class();
        colors::register_class();
        let _ = WTSRegisterSessionNotification(hwnd, 0);
        let _ = RegisterPowerSettingNotification(HANDLE(hwnd.0), &GUID_CONSOLE_DISPLAY_STATE, DEVICE_NOTIFY_WINDOW_HANDLE);
        let _ = RegisterPowerSettingNotification(HANDLE(hwnd.0), &GUID_ACDC_POWER_SOURCE, DEVICE_NOTIFY_WINDOW_HANDLE);
        // Zegar wysokiej rozdzielczości (Windows 10 1803+), bez podnoszenia
        // rozdzielczości zegara całego systemu.
        let timer = CreateWaitableTimerExW(None, PCWSTR::null(), 0x2, 0x1F0003)
            .or_else(|_| CreateWaitableTimerExW(None, PCWSTR::null(), 0, 0x1F0003))
            .unwrap_or_default();

        let first_run = !paths.config.exists();
        let (cfg, cfg_err) = Config::load(&paths.config);
        let state = State::load(&paths.state);
        let app = App {
            hwnd,
            tray: Tray::new(hwnd, small_icon),
            paths,
            cfg,
            state,
            tray_ok: false,
            tray_retries: 0,
            pending_balloon: None,
            target: None,
            monitors: Vec::new(),
            applying: false,
            static_active: false,
            animator: None,
            timer,
            timer_on: false,
            timer_fps: 0,
            flags: pause::Flags { battery: pause::on_battery(), ..Default::default() },
            hook: None,
            weather: String::new(),
            last_pause_info: "?".into(),
            music: String::new(),
        };
        APP.with(|a| *a.borrow_mut() = Some(app));
        with_app(|a| {
            a.add_tray();
            a.save_cfg();
            if let Some(e) = cfg_err {
                a.balloon("Settings file error", &e, true);
            } else if first_run {
                a.balloon(
                    "Glyphwall is running",
                    "RIGHT-click the Glyphwall icon in the system tray (next to the clock) to choose a wallpaper.",
                    false,
                );
            }
            match &file_arg {
                Some(f) => a.open_file(f),
                None => a.apply(),
            }
        });

        // Pętla programu: czekamy na wiadomości systemu albo na zegar klatek.
        // Gdy animacja stoi (pauza, tryb statyczny), program w ogóle się nie budzi.
        let mut msg = MSG::default();
        'outer: loop {
            let on = with_app(|a| a.timer_on).unwrap_or(false);
            let handles = [timer];
            let r = MsgWaitForMultipleObjectsEx(if on { Some(&handles[..]) } else { None }, INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            if on && r.0 == 0 {
                with_app(|a| a.tick());
            }
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    break 'outer;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        APP.with(|a| a.borrow_mut().take());
    }
}

fn main_hwnd() -> HWND {
    HWND(MAIN_HWND.load(Ordering::Relaxed) as *mut _)
}

/// Kliknięcie przycisku na pulpicie.
fn on_widget(b: Btn) {
    let cmd = match b {
        Btn::Prev => Cmd::Next(-1),
        Btn::Next => Cmd::Next(1),
        Btn::Settings => Cmd::OpenSettings,
        Btn::Menu => Cmd::ShowMenu,
    };
    defer(main_hwnd(), cmd);
}

/// Miasto wpisane w okienku pogody.
fn on_city(t: String) {
    defer(main_hwnd(), Cmd::SetWeatherCity(t));
}

/// Zmiana w oknie ustawień.
fn on_settings(c: Cmd) {
    defer(main_hwnd(), c);
}

/// Tekst wpisany w okienku "custom text".
fn on_hud_text(t: String) {
    defer(main_hwnd(), Cmd::SetHudText(t));
}

/// Zmiana w oknie kolorów.
fn on_color(key: String, slot: String, val: Option<u32>) {
    defer(main_hwnd(), Cmd::SetColor(key, slot, val));
}

/// WM_PAINT okna animacji.
pub fn paint_surface(hwnd: HWND, hdc: HDC) {
    let done = with_app(|a| a.animator.as_mut().is_some_and(|an| an.paint(hwnd, hdc))).unwrap_or(false);
    if !done {
        // Stan programu chwilowo zajęty – dorysujemy za moment.
        let main = HWND(MAIN_HWND.load(Ordering::Relaxed) as *mut _);
        unsafe {
            let _ = PostMessageW(Some(main), WM_REPAINT, WPARAM(0), LPARAM(0));
        }
    }
}

/// Zmiana okna na pierwszym planie, minimalizacja itp. (z innych programów).
unsafe extern "system" fn win_event(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    let main = HWND(MAIN_HWND.load(Ordering::Relaxed) as *mut _);
    let _ = PostMessageW(Some(main), WM_CHECK_PAUSE, WPARAM(0), LPARAM(0));
}

/// Zapasowe przywrócenie tapety (np. po awarii programu).
pub fn emergency_restore(paths: &Paths) -> bool {
    let mut st = State::load(&paths.state);
    if let Some(b) = st.backup.take() {
        Wallpaper::new().restore(&b);
        st.save(&paths.state);
        cleanup_generated(&paths.data_dir, &[]);
        true
    } else {
        false
    }
}
