//! Nakładki na tapetę ("HUD"): zegar, data, użycie CPU/RAM i własny napis,
//! rysowane znakami w stylu tapety.

use crate::color;
use crate::grid::{Cell, Grid};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pos {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    Center,
}

impl Pos {
    pub fn from_id(s: &str) -> Pos {
        match s {
            "top-left" => Pos::TopLeft,
            "bottom-left" => Pos::BottomLeft,
            "bottom-right" => Pos::BottomRight,
            "center" => Pos::Center,
            _ => Pos::TopRight,
        }
    }
}

pub const POSITIONS: &[(&str, &str)] =
    &[("top-left", "Top left"), ("top-right", "Top right"), ("center", "Center"), ("bottom-left", "Bottom left"), ("bottom-right", "Bottom right")];
pub const SIZES: &[(&str, &str)] = &[("small", "Small"), ("medium", "Medium"), ("large", "Large")];

#[derive(Clone, Debug)]
pub struct HudConfig {
    pub clock: bool,
    pub seconds: bool,
    /// "small" | "medium" | "large"
    pub size: String,
    pub date: bool,
    pub system: bool,
    pub text: String,
    pub pos: Pos,
    pub color: u32,
    /// Przyciemnij tapetę pod nakładką (czytelność).
    pub panel: bool,
    pub weather: bool,
    /// "Teraz gra" (Spotify, YouTube…).
    pub music: bool,
    /// Tryb "Invert/Difference": znaki nakładki w kolorze |kolor − to, co pod spodem|,
    /// czyli jasne na ciemnym i ciemne na jasnym – czytelne na każdej tapecie.
    pub invert: bool,
}

impl HudConfig {
    pub fn enabled(&self) -> bool {
        self.clock || self.date || self.system || self.weather || self.music || !self.text.trim().is_empty()
    }
}

/// Dane do wyświetlenia (dostarcza system).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HudData {
    pub h: u32,
    pub m: u32,
    pub s: u32,
    /// 0 = niedziela
    pub weekday: u32,
    pub day: u32,
    /// 1..12
    pub month: u32,
    pub year: u32,
    /// 0..1
    pub cpu: f32,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    /// Gotowy wiersz pogody (pusty = brak danych).
    pub weather: String,
    /// Co teraz gra (pusty = nic).
    pub music: String,
}

const DAYS: [&str; 7] = ["SUNDAY", "MONDAY", "TUESDAY", "WEDNESDAY", "THURSDAY", "FRIDAY", "SATURDAY"];
const MONTHS: [&str; 12] = ["JANUARY", "FEBRUARY", "MARCH", "APRIL", "MAY", "JUNE", "JULY", "AUGUST", "SEPTEMBER", "OCTOBER", "NOVEMBER", "DECEMBER"];

/// Cyfry 3×5 pikseli (wiersze od góry, bity od lewej).
const FONT: [[u8; 5]; 10] = [
    [0b111, 0b101, 0b101, 0b101, 0b111],
    [0b010, 0b110, 0b010, 0b010, 0b111],
    [0b111, 0b001, 0b111, 0b100, 0b111],
    [0b111, 0b001, 0b111, 0b001, 0b111],
    [0b101, 0b101, 0b111, 0b001, 0b001],
    [0b111, 0b100, 0b111, 0b001, 0b111],
    [0b111, 0b100, 0b111, 0b101, 0b111],
    [0b111, 0b001, 0b001, 0b001, 0b001],
    [0b111, 0b101, 0b111, 0b101, 0b111],
    [0b111, 0b101, 0b111, 0b001, 0b111],
];

/// Wiersz nakładki: komórki (None = przezroczyste) w jednym kolorze.
struct Line {
    cells: Vec<Option<char>>,
    color: u32,
}

/// Duże cyfry z półbloków ▀▄█ (każda komórka = 2 piksele w pionie).
fn big_text(text: &str, scale: usize, color: u32) -> Vec<Line> {
    // Bitmapa w pikselach.
    let mut cols: Vec<Vec<bool>> = Vec::new(); // kolumny pikseli, każda o wysokości 5*scale
    let hpx = 5 * scale;
    for (i, ch) in text.chars().enumerate() {
        if i > 0 {
            for _ in 0..scale {
                cols.push(vec![false; hpx]);
            }
        }
        let glyph: Vec<u8> = match ch {
            '0'..='9' => FONT[ch as usize - '0' as usize].to_vec(),
            ':' => vec![0b0, 0b1, 0b0, 0b1, 0b0],
            _ => vec![0; 5],
        };
        let w = if ch == ':' { 1 } else { 3 };
        for x in 0..w {
            let mut col = vec![false; hpx];
            for (y, row) in glyph.iter().enumerate() {
                let on = (row >> (w - 1 - x)) & 1 == 1;
                for k in 0..scale {
                    col[y * scale + k] = on;
                }
            }
            for _ in 0..scale {
                cols.push(col.clone());
            }
        }
    }
    let rows = hpx.div_ceil(2);
    (0..rows)
        .map(|r| Line {
            cells: cols
                .iter()
                .map(|c| {
                    let top = c.get(2 * r).copied().unwrap_or(false);
                    let bot = c.get(2 * r + 1).copied().unwrap_or(false);
                    match (top, bot) {
                        (true, true) => Some('█'),
                        (true, false) => Some('▀'),
                        (false, true) => Some('▄'),
                        _ => None,
                    }
                })
                .collect(),
            color,
        })
        .collect()
}

/// Wiersz pogody, np. "☂ 4°C · LIGHT RAIN · WARSAW" (kody pogody WMO).
pub fn weather_line(temp_c: f32, code: u32, place: &str, fahrenheit: bool) -> String {
    let (icon, text) = match code {
        0 => ("☀", "CLEAR"),
        1 => ("☀", "MAINLY CLEAR"),
        2 => ("☁", "PARTLY CLOUDY"),
        3 => ("☁", "OVERCAST"),
        45 | 48 => ("≡", "FOG"),
        51..=57 => ("☂", "DRIZZLE"),
        61 | 80 => ("☂", "LIGHT RAIN"),
        63 | 81 => ("☂", "RAIN"),
        65 | 82 => ("☂", "HEAVY RAIN"),
        66 | 67 => ("☂", "FREEZING RAIN"),
        71 | 85 => ("❄", "LIGHT SNOW"),
        73 | 75 | 86 => ("❄", "SNOW"),
        77 => ("❄", "SNOW GRAINS"),
        95..=99 => ("ϟ", "THUNDERSTORM"),
        _ => ("·", "—"),
    };
    let t = if fahrenheit { format!("{:.0}°F", temp_c * 9.0 / 5.0 + 32.0) } else { format!("{temp_c:.0}°C") };
    format!("{icon} {t} · {text} · {}", place.to_uppercase())
}

/// Wiersz "teraz gra": "♪ WYKONAWCA — TYTUŁ" (bez znaków spoza BMP, np. emoji).
pub fn music_line(artist: &str, title: &str) -> String {
    let clean = |s: &str| s.chars().filter(|c| (*c as u32) < 0x10000 && !c.is_control()).collect::<String>().trim().to_uppercase();
    let (a, t) = (clean(artist), clean(title));
    if a.is_empty() || t.contains(&a) {
        format!("♪ {t}")
    } else {
        format!("♪ {a} — {t}")
    }
}

/// Tryb mieszania "Difference": |a − b| dla każdego kanału.
fn difference(a: u32, b: u32) -> u32 {
    let d = |s: u32| ((a >> s) & 0xFF).abs_diff((b >> s) & 0xFF) << s;
    d(16) | d(8) | d(0)
}

fn text_line(s: &str, color: u32) -> Line {
    Line { cells: s.chars().map(|c| if c == ' ' { None } else { Some(c) }).collect(), color }
}

fn bar(v: f32, width: usize) -> String {
    let filled = ((v.clamp(0.0, 1.0) * width as f32).round()) as usize;
    let mut s = String::from("▕");
    for i in 0..width {
        s.push(if i < filled { '█' } else { '░' });
    }
    s.push('▏');
    s
}

/// Układa nakładkę i nakłada ją na `g` (siatka wyjściowa: kopia tapety).
/// Zwraca prostokąt nakładki w komórkach: (x, y, szerokość, wysokość).
pub fn stamp(g: &mut Grid, cfg: &HudConfig, d: &HudData) -> Option<(i32, i32, i32, i32)> {
    if !cfg.enabled() || g.cols < 4 || g.rows < 2 {
        return None;
    }
    let dim = color::scale(cfg.color, 0.62);
    let mut lines: Vec<Line> = Vec::new();
    if cfg.clock {
        let t = if cfg.seconds { format!("{:02}:{:02}:{:02}", d.h, d.m, d.s) } else { format!("{:02}:{:02}", d.h, d.m) };
        match cfg.size.as_str() {
            "small" => lines.push(text_line(&t, cfg.color)),
            "large" => lines.extend(big_text(&t, 2, cfg.color)),
            _ => lines.extend(big_text(&t, 1, cfg.color)),
        }
    }
    if cfg.date {
        if !lines.is_empty() {
            lines.push(text_line("", dim));
        }
        let day = DAYS[(d.weekday % 7) as usize];
        let month = MONTHS[(d.month.clamp(1, 12) - 1) as usize];
        lines.push(text_line(&format!("{day} · {} {month} {}", d.day, d.year), dim));
    }
    if cfg.weather {
        let w = if d.weather.is_empty() { "WEATHER · LOADING…".to_string() } else { d.weather.clone() };
        if cfg.date && !lines.is_empty() {
            lines.push(text_line(&w, dim));
        } else {
            if !lines.is_empty() {
                lines.push(text_line("", dim));
            }
            lines.push(text_line(&w, dim));
        }
    }
    // "Teraz gra": nie może poszerzać panelu – przycinamy do szerokości
    // pozostałych wierszy (zegar, data…), a sam wiersz ma najwyżej 44 znaki.
    let music_at = (cfg.music && !d.music.is_empty()).then_some(lines.len());
    if cfg.system {
        if !lines.is_empty() {
            lines.push(text_line("", dim));
        }
        let ram = if d.ram_total_gb > 0.0 { d.ram_used_gb / d.ram_total_gb } else { 0.0 };
        let r = format!("RAM {} {:>3.0}%  {:.1}/{:.0} GB", bar(ram, 12), ram * 100.0, d.ram_used_gb, d.ram_total_gb);
        let mut c = format!("CPU {} {:>3.0}%", bar(d.cpu, 12), d.cpu * 100.0);
        // Ta sama szerokość obu wierszy – paski zaczynają się w jednym miejscu.
        while c.chars().count() < r.chars().count() {
            c.push(' ');
        }
        lines.push(text_line(&c, dim));
        lines.push(text_line(&r, dim));
    }
    let txt = cfg.text.trim();
    if !txt.is_empty() {
        if !lines.is_empty() {
            lines.push(text_line("", dim));
        }
        for l in txt.lines().take(6) {
            lines.push(text_line(l, cfg.color));
        }
    }
    if let Some(at) = music_at {
        let others = lines.iter().map(|l| l.cells.len()).max().unwrap_or(0);
        let maxw = if others >= 12 { others } else { 44 };
        let mut m: Vec<char> = d.music.chars().collect();
        if m.len() > maxw {
            m.truncate(maxw.saturating_sub(1));
            while m.last() == Some(&' ') {
                m.pop();
            }
            m.push('…');
        }
        let line = text_line(&m.into_iter().collect::<String>(), dim);
        if at > 0 && !cfg.date && !cfg.weather {
            lines.insert(at, text_line("", dim));
            lines.insert(at + 1, line);
        } else {
            lines.insert(at, line);
        }
    }
    if lines.is_empty() {
        return None;
    }
    let w = lines.iter().map(|l| l.cells.len()).max().unwrap_or(0) as i32;
    let h = lines.len() as i32;
    let (cols, rows) = (g.cols as i32, g.rows as i32);
    let (mx, my) = (3.min(cols / 8), 1.min(rows / 8).max(if rows > 20 { 2 } else { 0 }));
    let x0 = match cfg.pos {
        Pos::TopLeft | Pos::BottomLeft => mx,
        Pos::TopRight | Pos::BottomRight => cols - mx - w,
        Pos::Center => (cols - w) / 2,
    };
    let y0 = match cfg.pos {
        Pos::TopLeft | Pos::TopRight => my,
        Pos::BottomLeft | Pos::BottomRight => rows - my - h,
        Pos::Center => (rows - h) / 2,
    };
    // Przyciemnienie tapety pod nakładką (z marginesem 1–2 komórek).
    if cfg.panel {
        for y in (y0 - 1).max(0)..(y0 + h + 1).min(rows) {
            for x in (x0 - 2).max(0)..(x0 + w + 2).min(cols) {
                let c = &mut g.cells[(y * cols + x) as usize];
                c.fg = color::scale(c.fg, 0.22);
                c.bg = color::scale(c.bg, 0.45);
            }
        }
    }
    for (i, l) in lines.iter().enumerate() {
        let y = y0 + i as i32;
        if y < 0 || y >= rows {
            continue;
        }
        // Wyrównanie wiersza do strony nakładki.
        let lx = match cfg.pos {
            Pos::TopRight | Pos::BottomRight => x0 + w - l.cells.len() as i32,
            Pos::Center => x0 + (w - l.cells.len() as i32) / 2,
            _ => x0,
        };
        for (k, ch) in l.cells.iter().enumerate() {
            let x = lx + k as i32;
            if let (Some(ch), true) = (ch, x >= 0 && x < cols) {
                let c = &mut g.cells[(y * cols + x) as usize];
                let fg = if cfg.invert {
                    // To, co widać pod spodem: tło wymieszane ze znakiem tapety.
                    let under = if c.ch == ' ' { c.bg } else { color::lerp(c.bg, c.fg, 0.45) };
                    difference(l.color, under)
                } else {
                    l.color
                };
                *c = Cell::new(*ch, fg, c.bg);
            }
        }
    }
    Some((x0, y0, w, h))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> HudConfig {
        HudConfig {
            clock: true,
            seconds: true,
            size: "large".into(),
            date: true,
            system: true,
            text: "hello\nworld".into(),
            pos: Pos::TopRight,
            color: 0xFFFFFF,
            panel: true,
            invert: false,
            weather: true,
            music: true,
        }
    }

    #[test]
    fn stamps_on_all_sizes_and_positions() {
        let d = HudData { h: 21, m: 37, s: 5, weekday: 1, day: 30, month: 11, year: 2026, cpu: 0.23, ram_used_gb: 9.8, ram_total_gb: 16.0, weather: weather_line(4.2, 61, "Warsaw", false), music: music_line("Some Very Long Artist Name", "An Extremely Long Song Title (Official Video) [Remastered 2026]") };
        for &(c, r) in &[(1usize, 1usize), (8, 4), (80, 24), (240, 65)] {
            for (id, _) in POSITIONS {
                let mut g = Grid::new(c, r, Cell::new(' ', 0x808080, 0x101010));
                let mut k = cfg();
                k.pos = Pos::from_id(id);
                stamp(&mut g, &k, &d);
            }
        }
        let mut g = Grid::new(120, 40, Cell::new(' ', 0x808080, 0x101010));
        stamp(&mut g, &cfg(), &d);
        assert!(g.cells.iter().any(|c| c.ch == '█'));
        let text: String = g.cells.iter().map(|c| c.ch).collect();
        assert!(text.contains("MONDAY · 30 NOVEMBER 2026"));
        assert!(text.contains("hello"));
        assert!(text.contains("4°C · LIGHT RAIN · WARSAW"));
        assert!(text.contains("♪ SOME VERY LONG ARTIST NAME"));
        // Wiersz muzyki nie poszerza panelu: przycięty z "…".
        assert!(text.contains('…'));
    }

    #[test]
    fn invert_is_readable_on_light_and_dark() {
        assert_eq!(difference(0xFFFFFF, 0x000000), 0xFFFFFF);
        assert_eq!(difference(0xFFFFFF, 0xFFFFFF), 0x000000);
        let d = HudData::default();
        let mut k = cfg();
        k.invert = true;
        k.panel = false;
        let mut g = Grid::new(120, 40, Cell::new(' ', 0x000000, 0xF0F0F0));
        stamp(&mut g, &k, &d);
        let c = g.cells.iter().find(|c| c.ch == '█').unwrap();
        assert!(crate::color::luminance(c.fg) < 0.2);
    }

    #[test]
    fn big_digits_have_expected_size() {
        let l = big_text("12:34", 1, 0);
        assert_eq!(l.len(), 3);
        assert_eq!(l[0].cells.len(), 3 * 4 + 1 + 4);
        let l = big_text("8", 2, 0);
        assert_eq!(l.len(), 5);
        assert_eq!(l[0].cells.len(), 6);
    }
}
