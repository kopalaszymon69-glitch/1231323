//! Ustawienia programu – plik `Glyphwall.json` obok pliku .exe.
//! Brakujące pola dostają wartości domyślne, więc stary plik zawsze działa.

use crate::color;
use crate::convert::{ColorMode, Fit, Params};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Zwykła tapeta Windows (PNG) – 0% CPU.
    #[default]
    Static,
    /// Animacja w oknie za ikonami pulpitu.
    Animated,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum MonitorMode {
    /// Osobna tapeta na każdym monitorze.
    #[default]
    Separate,
    /// Jedna tapeta rozciągnięta na wszystkie monitory.
    Span,
}

/// Co jest wyświetlane: plik użytkownika albo wbudowana tapeta.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Source {
    Builtin { id: String },
    File { path: String },
}

impl Default for Source {
    fn default() -> Self {
        Source::Builtin { id: "welcome".into() }
    }
}

fn zero() -> u32 {
    0
}

/// Wersja formatu ustawień (do automatycznych poprawek po aktualizacji).
pub const CONFIG_VERSION: u32 = 2;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    #[serde(default = "zero")]
    pub config_version: u32,
    pub mode: Mode,
    pub source: Source,
    pub monitors: MonitorMode,
    /// Osobne źródło dla konkretnych monitorów (klucz: identyfikator monitora).
    pub monitor_sources: BTreeMap<String, Source>,

    pub font: String,
    pub font_size: u32,
    pub charset: String,
    pub custom_charset: String,
    /// -100..100
    pub brightness: i32,
    /// -100..100
    pub contrast: i32,
    pub invert: bool,
    pub color_mode: ColorMode,
    pub fg_color: String,
    pub bg_color: String,
    pub fit: Fit,
    /// Pliki .txt: dobierz rozmiar czcionki tak, żeby tekst wypełnił ekran.
    pub text_autosize: bool,

    pub fps: u32,
    pub overlay_effect: String,
    pub pause_fullscreen: bool,
    pub pause_covered: bool,
    pub pause_locked: bool,
    pub pause_battery: bool,

    pub autostart: bool,
    pub recent_files: Vec<String>,
    /// Przyciski do zmiany tapety w prawym dolnym rogu pulpitu.
    pub show_buttons: bool,
    /// Własne kolory tapet: id tapety → (id koloru → "#RRGGBB").
    pub effect_colors: BTreeMap<String, BTreeMap<String, String>>,

    /// Nakładki na tapetę (tryb animowany): zegar, data, CPU/RAM, napis.
    pub hud_clock: bool,
    pub hud_seconds: bool,
    /// "small" | "medium" | "large"
    pub hud_size: String,
    pub hud_date: bool,
    pub hud_system: bool,
    pub hud_text: String,
    /// "top-left" | "top-right" | "center" | "bottom-left" | "bottom-right"
    pub hud_position: String,
    pub hud_color: String,
    pub hud_panel: bool,
    /// Tryb "Invert (difference)" dla lepszej widoczności.
    pub hud_invert: bool,
    /// Pogoda w nakładce (Open-Meteo, co 30 min).
    pub hud_weather: bool,
    pub weather_city: String,
    pub weather_fahrenheit: bool,
    /// "Teraz gra" w nakładce (Spotify, YouTube…).
    pub hud_music: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            config_version: CONFIG_VERSION,
            mode: Mode::Animated,
            source: Source::default(),
            monitors: MonitorMode::Separate,
            monitor_sources: BTreeMap::new(),
            font: "Consolas".into(),
            font_size: 14,
            charset: "standard".into(),
            custom_charset: " .:-=+*#%@".into(),
            brightness: 0,
            contrast: 0,
            invert: false,
            color_mode: ColorMode::Mono,
            fg_color: "#33FF66".into(),
            bg_color: "#000000".into(),
            fit: Fit::Fill,
            text_autosize: true,
            fps: 12,
            overlay_effect: "none".into(),
            pause_fullscreen: true,
            pause_covered: true,
            pause_locked: true,
            pause_battery: true,
            autostart: false,
            recent_files: Vec::new(),
            show_buttons: true,
            effect_colors: BTreeMap::new(),
            hud_clock: true,
            hud_seconds: false,
            hud_size: "medium".into(),
            hud_date: true,
            hud_system: false,
            hud_text: String::new(),
            hud_position: "top-right".into(),
            hud_color: "#D9D9D9".into(),
            hud_panel: true,
            hud_invert: false,
            hud_weather: false,
            weather_city: String::new(),
            weather_fahrenheit: false,
            hud_music: true,
        }
    }
}

impl Config {
    pub fn fg(&self) -> u32 {
        color::parse_hex(&self.fg_color).unwrap_or(0x33FF66)
    }
    pub fn bg(&self) -> u32 {
        color::parse_hex(&self.bg_color).unwrap_or(0)
    }

    pub fn params(&self) -> Params {
        Params {
            brightness: self.brightness.clamp(-100, 100) as f32 / 100.0,
            contrast: self.contrast.clamp(-100, 100) as f32 / 100.0,
            invert: self.invert,
            color_mode: self.color_mode,
            fg: self.fg(),
            bg: self.bg(),
            fit: self.fit,
        }
    }

    /// Poprawia wartości spoza dozwolonych zakresów.
    pub fn sanitize(&mut self) {
        self.font_size = self.font_size.clamp(4, 96);
        self.fps = self.fps.clamp(1, 240);
        self.brightness = self.brightness.clamp(-100, 100);
        self.contrast = self.contrast.clamp(-100, 100);
        if self.font.trim().is_empty() {
            self.font = "Consolas".into();
        }
        self.recent_files.truncate(10);
    }

    pub fn hud(&self) -> crate::hud::HudConfig {
        crate::hud::HudConfig {
            clock: self.hud_clock,
            seconds: self.hud_seconds,
            size: self.hud_size.clone(),
            date: self.hud_date,
            system: self.hud_system,
            text: self.hud_text.clone(),
            pos: crate::hud::Pos::from_id(&self.hud_position),
            color: color::parse_hex(&self.hud_color).unwrap_or(0xD9D9D9),
            panel: self.hud_panel,
            invert: self.hud_invert,
            weather: self.hud_weather && !self.weather_city.trim().is_empty(),
            music: self.hud_music,
        }
    }

    /// Kolory tapety: zapisane przez użytkownika albo domyślne.
    pub fn colors_for(&self, effect_id: &str, slots: &[crate::effects::ColorSlot]) -> Vec<u32> {
        let saved = self.effect_colors.get(effect_id);
        slots
            .iter()
            .map(|s| saved.and_then(|m| m.get(s.id)).and_then(|h| color::parse_hex(h)).unwrap_or(s.default))
            .collect()
    }

    pub fn add_recent(&mut self, path: &str) {
        self.recent_files.retain(|p| !p.eq_ignore_ascii_case(path));
        self.recent_files.insert(0, path.to_string());
        self.recent_files.truncate(10);
    }

    pub fn source_for(&self, monitor_id: &str) -> &Source {
        if self.monitors == MonitorMode::Separate {
            if let Some(s) = self.monitor_sources.get(monitor_id) {
                return s;
            }
        }
        &self.source
    }

    /// Wczytuje ustawienia. Uszkodzony plik jest odkładany jako `.bad`,
    /// a program startuje z ustawieniami domyślnymi.
    pub fn load(path: &Path) -> (Config, Option<String>) {
        match std::fs::read_to_string(path) {
            Ok(text) => match serde_json::from_str::<Config>(text.trim_start_matches('\u{feff}')) {
                Ok(mut c) => {
                    if c.config_version < 2 {
                        // Wersja 2: domyślnie tryb animowany.
                        c.mode = Mode::Animated;
                    }
                    c.config_version = CONFIG_VERSION;
                    c.sanitize();
                    (c, None)
                }
                Err(e) => {
                    let bad = path.with_extension("json.bad");
                    let _ = std::fs::copy(path, &bad);
                    (Config::default(), Some(format!("The settings file has an error ({e}). Default settings were used; the old file was saved as {}.", bad.display())))
                }
            },
            Err(_) => (Config::default(), None),
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, path).map_err(|e| e.to_string())
    }
}

/// Stan programu (nie ustawienia): kopia zapasowa tapety użytkownika.
/// Trzymany w %LOCALAPPDATA%\Glyphwall\state.json.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub backup: Option<WallpaperBackup>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WallpaperBackup {
    /// Sposób dopasowania tapety (IDesktopWallpaper: DESKTOP_WALLPAPER_POSITION).
    pub position: i32,
    /// Kolor tła pulpitu (COLORREF).
    pub bg_colorref: u32,
    /// Tapeta z SystemParametersInfo (zapas).
    pub spi_path: String,
    /// (identyfikator monitora, ścieżka tapety, kopia pliku tapety)
    pub monitors: Vec<MonitorBackup>,
    /// Folder pokazu slajdów, jeśli był włączony.
    pub slideshow_folder: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MonitorBackup {
    pub id: String,
    pub path: String,
    pub copy: String,
}

impl State {
    pub fn load(path: &Path) -> State {
        std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }
    pub fn save(&self, path: &Path) {
        if let Ok(t) = serde_json::to_string_pretty(self) {
            let tmp = path.with_extension("tmp");
            if std::fs::write(&tmp, t).is_ok() {
                let _ = std::fs::rename(&tmp, path);
            }
        }
    }
}

/// Gdzie trzymać pliki programu.
pub struct Paths {
    pub exe_dir: PathBuf,
    pub config: PathBuf,
    pub data_dir: PathBuf,
    pub state: PathBuf,
    pub log: PathBuf,
}

impl Paths {
    /// `appdata`/`localappdata` – foldery użytkownika (zapas, gdy obok .exe
    /// nie da się zapisywać, np. w Program Files).
    pub fn resolve(exe_dir: PathBuf, appdata: Option<PathBuf>, localappdata: Option<PathBuf>) -> Paths {
        let local = exe_dir.join("Glyphwall.json");
        let config = if dir_writable(&exe_dir) {
            local
        } else if let Some(a) = appdata {
            let d = a.join("Glyphwall");
            let _ = std::fs::create_dir_all(&d);
            d.join("Glyphwall.json")
        } else {
            local
        };
        let data_dir = localappdata.map(|l| l.join("Glyphwall")).unwrap_or_else(|| exe_dir.join("Glyphwall_dane"));
        let _ = std::fs::create_dir_all(&data_dir);
        let log = data_dir.join("Glyphwall.log");
        let state = data_dir.join("state.json");
        Paths { exe_dir, config, data_dir, state, log }
    }
}

fn dir_writable(dir: &Path) -> bool {
    let probe = dir.join(".asciitapeta_write_test");
    let ok = std::fs::write(&probe, b"x").is_ok();
    let _ = std::fs::remove_file(&probe);
    ok
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn partial_json_uses_defaults() {
        let c: Config = serde_json::from_str(r#"{"font_size": 20, "source": {"type":"file","path":"C:\\a.png"}}"#).unwrap();
        assert_eq!(c.font_size, 20);
        assert_eq!(c.fps, 12);
        assert_eq!(c.source, Source::File { path: "C:\\a.png".into() });
    }
    #[test]
    fn roundtrip() {
        let c = Config::default();
        let t = serde_json::to_string(&c).unwrap();
        let d: Config = serde_json::from_str(&t).unwrap();
        assert_eq!(d.fg_color, c.fg_color);
        assert_eq!(d.mode, Mode::Animated);
    }
}
