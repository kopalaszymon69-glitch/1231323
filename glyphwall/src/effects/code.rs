//! Tapety: Kod i terminale.
//!
//! * cyfrowy deszcz (`matrix`, `matrix_katakana`, `red_alert`, `binary_falls`)
//!   – jeden silnik `Rain` sparametryzowany stylem;
//! * terminale (`amber_crt`, `hex_dump`, `boot_log`) – tekst dopisywany na dole
//!   i przewijany w górę.

use super::*;
use std::fmt::Write as _;

pub fn matrix() -> Box<dyn Effect> {
    Box::new(Rain::new(RainStyle {
        chars: "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789abcdefghijkmnopqrstuvwxyz@#$%&*+=<>?!/\\|{}[]:;",
        kana: false,
        palette: &[
            ColorSlot { id: "head", name: "Głowa strumienia", default: 0xC4F2CE },
            ColorSlot { id: "tail", name: "Ogon", default: 0x3DB85A },
            ColorSlot { id: "tail_end", name: "Koniec ogona", default: 0x002F0A },
            ColorSlot { id: "bg", name: "Tło", default: 0x010502 },
        ],
        levels: 8,
        speed: (5.5, 14.0),
        len: (0.25, 0.8),
        density: 0.4,
        per_col: 1,
        mutate: 0.12,
        alert: false,
    }))
}

pub fn matrix_katakana() -> Box<dyn Effect> {
    Box::new(Rain::new(RainStyle {
        chars: "0123456789",
        kana: true,
        palette: &[
            ColorSlot { id: "head", name: "Głowa strumienia", default: 0xC2F6EA },
            ColorSlot { id: "tail", name: "Ogon", default: 0x38B898 },
            ColorSlot { id: "tail_end", name: "Koniec ogona", default: 0x002821 },
            ColorSlot { id: "bg", name: "Tło", default: 0x010504 },
        ],
        levels: 8,
        speed: (4.0, 10.0),
        len: (0.3, 0.85),
        density: 0.4,
        per_col: 1,
        mutate: 0.1,
        alert: false,
    }))
}

pub fn red_alert() -> Box<dyn Effect> {
    Box::new(Rain::new(RainStyle {
        chars: "0123456789ABCDEF#$%&*+=<>/\\|!?",
        kana: false,
        palette: &[
            ColorSlot { id: "head", name: "Głowa strumienia", default: 0xD88A7C },
            ColorSlot { id: "tail", name: "Ogon", default: 0x9E2C22 },
            ColorSlot { id: "tail_end", name: "Koniec ogona", default: 0x200002 },
            ColorSlot { id: "bg", name: "Tło", default: 0x050101 },
            ColorSlot { id: "alert", name: "Napis ALERT", default: 0xE0604E },
        ],
        levels: 8,
        speed: (4.0, 10.0),
        len: (0.25, 0.7),
        density: 0.35,
        per_col: 1,
        mutate: 0.1,
        alert: true,
    }))
}

pub fn binary_falls() -> Box<dyn Effect> {
    Box::new(Rain::new(RainStyle {
        chars: "01",
        kana: false,
        palette: &[
            ColorSlot { id: "head", name: "Głowa strumienia", default: 0xBEEAFA },
            ColorSlot { id: "tail", name: "Ogon", default: 0x3A9ED2 },
            ColorSlot { id: "tail_end", name: "Koniec ogona", default: 0x00163E },
            ColorSlot { id: "bg", name: "Tło", default: 0x01030A },
        ],
        levels: 6,
        speed: (8.0, 16.0),
        len: (0.6, 1.4),
        density: 0.3,
        per_col: 2,
        mutate: 0.06,
        alert: false,
    }))
}

pub fn amber_crt() -> Box<dyn Effect> {
    Box::new(Amber::new())
}

pub fn hex_dump() -> Box<dyn Effect> {
    Box::new(HexDump::new())
}

pub fn boot_log() -> Box<dyn Effect> {
    Box::new(BootLog::new())
}

// ---------------------------------------------------------------------------
// Kolory ustawiane przez użytkownika
// ---------------------------------------------------------------------------

/// Domyślne kolory slotów jako tablica (brakujące pozycje = czarny).
pub(super) fn slot_defaults<const N: usize>(slots: &[ColorSlot]) -> [u32; N] {
    let mut a = [0; N];
    for (d, s) in a.iter_mut().zip(slots) {
        *d = s.default;
    }
    a
}

/// Kopiuje kolory użytkownika (w kolejności slotów) do tablicy efektu.
pub(super) fn copy_colors(dst: &mut [u32], src: &[u32]) {
    for (d, s) in dst.iter_mut().zip(src) {
        *d = s & 0xFFFFFF;
    }
}

// ===========================================================================
// Cyfrowy deszcz – wspólny silnik
// ===========================================================================
//
// Każda komórka ma własną "jasność" `val` (1 = tuż za głową), która maleje
// z szybkością zależną od strumienia, który ją zapalił. Kolor zmienia się
// tylko przy przejściu na inny z `RAIN_LV` poziomów – mało przerysowań.

/// Maks. liczba poziomów jasności ogona.
const RAIN_MAX: usize = 12;
/// Znacznik komórki do przerysowania.
const DIRTY: u8 = 255;

/// Indeksy kolorów deszczu (kolejność slotów w `RainStyle::palette`).
const R_HEAD: usize = 0;
const R_TAIL: usize = 1;
const R_END: usize = 2;
const R_BG: usize = 3;
const R_ALERT: usize = 4;

struct RainStyle {
    /// Znaki (ASCII); `kana` dokłada katakanę półszerokości U+FF66–U+FF9D.
    chars: &'static str,
    kana: bool,
    /// Kolory: głowa, ogon, koniec ogona, tło (+ napis ALERT).
    palette: &'static [ColorSlot],
    /// Poziomy jasności ogona (mniej = mniej przerysowań).
    levels: usize,
    /// Prędkość strumieni (wiersze/s).
    speed: (f32, f32),
    /// Długość ogona jako ułamek wysokości ekranu.
    len: (f32, f32),
    /// Jaka część strumieni jest aktywna (0..1).
    density: f32,
    /// Strumieni na kolumnę.
    per_col: usize,
    /// Szansa zmiany znaku w ogonie (na komórkę na sekundę).
    mutate: f32,
    /// Co jakiś czas ramka „ALERT" na środku.
    alert: bool,
}

#[derive(Clone, Copy, Default)]
struct Drop {
    /// Pozycja głowy (wiersze, ułamkowo).
    y: f32,
    v: f32,
    len: f32,
    /// Ostatni zapalony wiersz (= wiersz głowy).
    last: i32,
    /// Czas do startu (gdy nieaktywny).
    wait: f32,
    on: bool,
}

struct Rain {
    st: RainStyle,
    /// Kolory wg slotów (`R_*`).
    col: [u32; 5],
    /// Ramka alarmu: obramowanie jasne/ciemne, napis jasny/ciemny, wnętrze.
    acol: [u32; 5],
    chars: Vec<char>,
    pal: [u32; RAIN_MAX + 1],
    lv: f32,
    cols: usize,
    rows: usize,
    val: Vec<f32>,
    rate: Vec<f32>,
    lvl: Vec<u8>,
    drops: Vec<Drop>,
    alert_at: f32,
    alert_end: f32,
    mut_acc: f32,
}

#[inline]
fn rain_level(v: f32, lv: f32) -> u8 {
    ((v * lv).ceil() as i32).clamp(1, lv as i32) as u8
}

impl Rain {
    fn new(st: RainStyle) -> Rain {
        Rain {
            col: slot_defaults(st.palette),
            acol: [0; 5],
            st,
            chars: Vec::new(),
            pal: [0; RAIN_MAX + 1],
            lv: 8.0,
            cols: 0,
            rows: 0,
            val: Vec::new(),
            rate: Vec::new(),
            lvl: Vec::new(),
            drops: Vec::new(),
            alert_at: 0.0,
            alert_end: 0.0,
            mut_acc: 0.0,
        }
    }

    /// Start strumienia z głową w wierszu `y`.
    fn launch(st: &RainStyle, rows: usize, d: &mut Drop, rng: &mut Rng, y: f32) {
        d.on = true;
        d.y = y;
        d.last = y.floor() as i32 - 1;
        d.v = rng.range(st.speed.0, st.speed.1);
        d.len = (rng.range(st.len.0, st.len.1) * rows as f32).max(4.0);
    }

    /// Strumień zniknął – przerwa przed kolejnym (zależna od gęstości).
    fn rest(st: &RainStyle, rows: usize, d: &mut Drop, rng: &mut Rng) {
        d.on = false;
        let travel = rows as f32 / d.v.max(0.5);
        let k = (1.0 - st.density) / st.density.max(0.05);
        d.wait = travel * k * rng.range(0.3, 1.7);
    }

    /// Obszar ramki alarmu (z marginesem): x, y, szer., wys.
    fn alert_rect(&self) -> Option<(usize, usize, usize, usize)> {
        let (w, h) = (21, 5);
        if self.cols < w + 2 || self.rows < h + 2 {
            return None;
        }
        Some(((self.cols - w) / 2, (self.rows - h) / 2, w, h))
    }

    fn draw_alert(&self, g: &mut Grid, age: f32) {
        let Some((ax, ay, aw, ah)) = self.alert_rect() else { return };
        let bg = self.col[R_BG];
        let ibg = self.acol[4];
        // miganie: ok. 2 razy na sekundę
        let on = (age / 0.5).fract() < 0.62;
        let (bc, tc) = if on { (self.acol[0], self.acol[2]) } else { (self.acol[1], self.acol[3]) };
        for y in 0..ah {
            for x in 0..aw {
                let (gx, gy) = ((ax + x) as i32, (ay + y) as i32);
                // margines 1 komórki – czyste tło wokół ramki
                if x == 0 || y == 0 || x == aw - 1 || y == ah - 1 {
                    g.set(gx, gy, Cell::new(' ', bg, bg));
                    continue;
                }
                let (bx, by, bw, bh) = (x - 1, y - 1, aw - 2, ah - 2);
                let ch = match (bx, by) {
                    (0, 0) => '┌',
                    (0, _) if by == bh - 1 => '└',
                    (_, 0) if bx == bw - 1 => '┐',
                    _ if bx == bw - 1 && by == bh - 1 => '┘',
                    (0, _) => '│',
                    _ if bx == bw - 1 => '│',
                    _ if by == 0 || by == bh - 1 => '─',
                    _ => ' ',
                };
                g.set(gx, gy, Cell::new(ch, bc, ibg));
            }
        }
        let text = "A L E R T";
        let tx = ax as i32 + (aw as i32 - text.chars().count() as i32) / 2;
        g.put_str(tx, ay as i32 + ah as i32 / 2, text, tc, ibg);
    }
}

impl Effect for Rain {
    fn colors(&self) -> &'static [ColorSlot] {
        self.st.palette
    }

    fn set_colors(&mut self, colors: &[u32]) {
        copy_colors(&mut self.col, colors);
    }

    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (cols, rows) = (g.cols, g.rows);
        self.cols = cols;
        self.rows = rows;
        let n = cols * rows;
        self.val = vec![0.0; n];
        self.rate = vec![0.0; n];
        self.lvl = vec![0; n];
        self.chars = self.st.chars.chars().collect();
        if self.st.kana {
            self.chars.extend((0xFF66u32..=0xFF9D).filter_map(char::from_u32));
        }
        // Paleta ogona: od końca ogona do koloru tuż za głową (krzywa
        // dobrana tak, by ciemne poziomy szybciej gasły).
        let c = self.col;
        let (end, tail, bg) = (c[R_END], c[R_TAIL], c[R_BG]);
        let stops = [(0.0, end), (0.35, color::lerp(end, tail, 0.2)), (0.7, color::lerp(end, tail, 0.56)), (1.0, tail)];
        let lv = self.st.levels.clamp(2, RAIN_MAX);
        self.lv = lv as f32;
        self.pal[0] = bg;
        for l in 1..=lv {
            self.pal[l] = gradient(&stops, l as f32 / lv as f32);
        }
        let a = c[R_ALERT];
        self.acol = [color::lerp(bg, a, 0.56), color::lerp(bg, a, 0.29), a, color::lerp(bg, a, 0.445), color::lerp(bg, a, 0.047)];
        clear(g, bg);
        let slots = self.st.per_col.max(1);
        self.drops = vec![Drop::default(); cols * slots];
        let rng = &mut cx.rng;
        // Stan ustalony od razu: część strumieni jest już w drodze.
        for i in 0..self.drops.len() {
            let x = i / slots;
            let mut d = self.drops[i];
            Self::launch(&self.st, rows, &mut d, rng, 0.0);
            if rng.chance(self.st.density) {
                d.y = rng.range(0.0, rows as f32 + d.len * 0.7);
                d.last = d.y.floor() as i32;
                let top = (d.y - d.len).ceil().max(0.0) as i32;
                let bot = (d.y.floor() as i32).min(rows as i32 - 1);
                for r in top..=bot {
                    let k = r as usize * cols + x;
                    let v = 1.0 - (d.y - r as f32) / d.len;
                    if v > self.val[k] {
                        self.val[k] = v;
                        self.rate[k] = d.v / d.len;
                    }
                }
                if d.y >= rows as f32 {
                    Self::rest(&self.st, rows, &mut d, rng);
                    d.wait *= rng.f32();
                }
            } else {
                Self::rest(&self.st, rows, &mut d, rng);
                d.wait *= rng.f32();
            }
            self.drops[i] = d;
        }
        let nch = self.chars.len();
        for k in 0..n {
            if self.val[k] > 0.0 {
                let l = rain_level(self.val[k], self.lv);
                self.lvl[k] = l;
                g.cells[k] = Cell::new(self.chars[rng.below(nch)], self.pal[l as usize], bg);
            }
        }
        self.alert_at = cx.t + 7.0;
        self.alert_end = 0.0;
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        if g.cols != self.cols || g.rows != self.rows || g.cells.len() != self.val.len() {
            self.init(g, cx);
            return;
        }
        let (cols, rows) = (self.cols, self.rows);
        let dt = cx.dt;
        let bg = self.col[R_BG];
        let blank = Cell::new(' ', bg, bg);
        let nch = self.chars.len();
        let slots = self.st.per_col.max(1);

        // Koniec alarmu: odtwórz deszcz pod ramką.
        if self.alert_end > 0.0 && cx.t >= self.alert_end {
            self.alert_end = 0.0;
            self.alert_at = cx.t + cx.rng.range(15.0, 25.0);
            if let Some((ax, ay, aw, ah)) = self.alert_rect() {
                for y in ay..ay + ah {
                    for x in ax..ax + aw {
                        let k = y * cols + x;
                        if self.val[k] > 0.0 {
                            g.cells[k].ch = self.chars[cx.rng.below(nch)];
                            self.lvl[k] = DIRTY;
                        } else {
                            g.cells[k] = blank;
                        }
                    }
                }
            }
        }

        // 1. Ruch strumieni – zapalanie nowych komórek pod głową.
        for i in 0..self.drops.len() {
            let x = i / slots;
            let mut d = self.drops[i];
            if !d.on {
                d.wait -= dt;
                if d.wait <= 0.0 {
                    let y0 = if cx.rng.chance(0.25) { cx.rng.range(0.0, rows as f32 * 0.4) } else { -cx.rng.range(0.0, 2.0) };
                    Self::launch(&self.st, rows, &mut d, &mut cx.rng, y0);
                }
                self.drops[i] = d;
                continue;
            }
            d.y += d.v * dt;
            let new = d.y.floor() as i32;
            if new > d.last {
                if d.last >= 0 && (d.last as usize) < rows {
                    self.lvl[d.last as usize * cols + x] = DIRTY;
                }
                for r in (d.last + 1).max(0)..=new.min(rows as i32 - 1) {
                    let v = 1.0 - (d.y - r as f32) / d.len;
                    if v <= 0.0 {
                        continue;
                    }
                    let k = r as usize * cols + x;
                    self.val[k] = v;
                    self.rate[k] = d.v / d.len;
                    self.lvl[k] = DIRTY;
                    g.cells[k].ch = self.chars[cx.rng.below(nch)];
                }
                d.last = new;
            }
            if d.y >= rows as f32 {
                Self::rest(&self.st, rows, &mut d, &mut cx.rng);
            }
            self.drops[i] = d;
        }

        // 2. Wygaszanie ogonów (kolor zmienia się tylko przy zmianie poziomu).
        for k in 0..self.val.len() {
            let v = self.val[k];
            if v <= 0.0 {
                continue;
            }
            let v = v - self.rate[k] * dt;
            if v <= 0.0 {
                self.val[k] = 0.0;
                self.lvl[k] = 0;
                g.cells[k] = blank;
                continue;
            }
            self.val[k] = v;
            let l = rain_level(v, self.lv);
            if l != self.lvl[k] {
                self.lvl[k] = l;
                let c = &mut g.cells[k];
                c.fg = self.pal[l as usize];
                c.bg = bg;
            }
        }
        // Losowe zmiany znaków w ogonach: losujemy tyle komórek, ile wynika
        // z szansy na sekundę (zamiast losowania dla każdej komórki).
        let n = self.val.len();
        self.mut_acc += n as f32 * self.st.mutate * dt;
        while self.mut_acc >= 1.0 {
            self.mut_acc -= 1.0;
            let k = cx.rng.below(n);
            if self.val[k] > 0.0 {
                g.cells[k].ch = self.chars[cx.rng.below(nch)];
            }
        }

        // 3. Jasne głowy.
        for i in 0..self.drops.len() {
            let d = &self.drops[i];
            if !d.on || d.last < 0 || d.last as usize >= rows {
                continue;
            }
            let k = d.last as usize * cols + i / slots;
            let c = &mut g.cells[k];
            c.fg = self.col[R_HEAD];
            c.bg = bg;
            if c.ch == ' ' || cx.rng.chance(dt * 3.0) {
                c.ch = self.chars[cx.rng.below(nch)];
            }
            self.lvl[k] = DIRTY;
        }

        // 4. Alarm.
        if self.st.alert {
            if self.alert_end <= 0.0 && cx.t >= self.alert_at {
                self.alert_end = cx.t + 2.2;
            }
            if self.alert_end > 0.0 {
                self.draw_alert(g, 2.2 - (self.alert_end - cx.t));
            }
        }
    }
}

// ===========================================================================
// Wspólne narzędzia terminali
// ===========================================================================

const LINE_CAP: usize = 160;

/// Linia tekstu z atrybutem (kolorem albo rodzajem) każdego znaku.
/// Stały bufor – formatowanie przez `write!` nie alokuje.
struct Line {
    ch: [char; LINE_CAP],
    at: [u32; LINE_CAP],
    len: usize,
    cur: u32,
}

impl Line {
    fn new() -> Line {
        Line { ch: [' '; LINE_CAP], at: [0; LINE_CAP], len: 0, cur: 0 }
    }
    fn clear(&mut self) {
        self.len = 0;
    }
    fn push(&mut self, c: char) {
        if self.len < LINE_CAP {
            self.ch[self.len] = c;
            self.at[self.len] = self.cur;
            self.len += 1;
        }
    }
    /// Dopisuje tekst z atrybutem `a`.
    fn add(&mut self, a: u32, s: &str) -> &mut Line {
        self.cur = a;
        for c in s.chars() {
            self.push(c);
        }
        self
    }
    /// Ustawia atrybut kolejnych znaków (np. przed `write!`).
    fn attr(&mut self, a: u32) -> &mut Line {
        self.cur = a;
        self
    }
}

impl std::fmt::Write for Line {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        for c in s.chars() {
            self.push(c);
        }
        Ok(())
    }
}

/// Przewija całą siatkę o wiersz w górę; ostatni wiersz wypełnia `blank`.
fn scroll_up(g: &mut Grid, blank: Cell) {
    let c = g.cols;
    let n = g.cells.len();
    if n > c {
        g.cells.copy_within(c.., 0);
    }
    for cell in &mut g.cells[n.saturating_sub(c)..] {
        *cell = blank;
    }
}

/// Wyśrodkowany obszar tekstu o szerokości do `want` kolumn: (x0, szer.).
fn text_area(cols: usize, want: usize) -> (usize, usize) {
    if cols >= want + 4 {
        ((cols - want) / 2, want)
    } else if cols > 4 {
        (1, cols - 2)
    } else {
        (0, cols.max(1))
    }
}

// ===========================================================================
// Bursztynowy CRT
// ===========================================================================

/// Kolory: rodzaje tekstu (znak zachęty, polecenie, wynik, wynik przygaszony),
/// środek linii skanowania i tło.
const AM_COLORS: &[ColorSlot] = &[
    ColorSlot { id: "prompt", name: "Znak zachęty", default: 0x9A6420 },
    ColorSlot { id: "command", name: "Polecenia", default: 0xDDA040 },
    ColorSlot { id: "output", name: "Wyniki", default: 0xB27622 },
    ColorSlot { id: "output_dim", name: "Wyniki przygaszone", default: 0x7A5018 },
    ColorSlot { id: "scanline", name: "Linia skanowania", default: 0x130B02 },
    ColorSlot { id: "bg", name: "Tło", default: 0x0A0600 },
];
const AM_SCAN: usize = 4;
const AM_BG: usize = 5;
const AM_EMPTY: u8 = 255;
/// Poziomy podświetlenia przez linię skanowania.
const AM_LV: usize = 4;

const AM_CMDS: &[&str] = &["ls -l", "uptime", "ping -c 4 gw", "df", "make", "who", "date", "cat notes.txt", "ps", "fortune"];
const AM_FILES: &[&str] =
    &["Makefile", "README", "main.c", "term.c", "term.h", "glyph.c", "font.c", "video.c", "notes.txt", "core", "a.out", "boot.s", "src"];
const AM_SRC: &[&str] = &["main", "term", "glyph", "font", "video", "input", "sched"];
const AM_NOTES: &[&str] = &[
    "TODO:",
    " - fix flicker in video.c (wait for vsync?)",
    " - font: add box drawing characters",
    " - backup tapes on friday",
    " - call field service re: disk 2",
];
const AM_PS: &[&str] = &[
    "  PID TT  STAT      TIME COMMAND",
    "    1 ?   I      0:01.20 init",
    "   57 ?   S      0:12.04 syslogd",
    "   88 ?   I      0:00.51 cron",
    "  142 co  S      0:00.33 -csh (csh)",
    "  301 co  R      0:00.02 ps",
];
const AM_DF: &[&str] = &[
    "Filesystem  1K-blocks     Used    Avail Capacity  Mounted on",
    "/dev/ra0a        7421     5310     1369    80%    /",
    "/dev/ra0g      154741   121008    18258    87%    /usr",
    "/dev/ra1h      289362   203118    57307    78%    /home",
];
const AM_FORTUNE: &[&str] = &[
    "Simplicity is prerequisite for reliability.",
    "Real programmers count from zero.",
    "There is no place like 127.0.0.1",
    "The best way to predict the future is to invent it.",
    "A clean desk is a sign of an empty disk.",
];

#[derive(Clone, Copy, PartialEq)]
enum AmPhase {
    /// Kursor mruga po znaku zachęty.
    Idle,
    /// Pisanie polecenia.
    Type,
    /// Wypisywanie linii wyniku.
    Out,
    /// Przerwa między liniami wyniku.
    Gap,
}

struct Amber {
    col: [u32; 6],
    cols: usize,
    rows: usize,
    x0: usize,
    w: usize,
    kind: Vec<u8>,
    rlvl: Vec<u8>,
    pal: [[u32; AM_LV]; 4],
    bgs: [u32; AM_LV],
    line: Line,
    cy: usize,
    cxp: usize,
    phase: AmPhase,
    timer: f32,
    pos: usize,
    cmd: usize,
    k: usize,
    n: usize,
    seed: u32,
    cursor: Option<(usize, usize)>,
}

impl Amber {
    fn new() -> Amber {
        Amber {
            col: slot_defaults(AM_COLORS),
            cols: 0,
            rows: 0,
            x0: 0,
            w: 0,
            kind: Vec::new(),
            rlvl: Vec::new(),
            pal: [[0; AM_LV]; 4],
            bgs: [0; AM_LV],
            line: Line::new(),
            cy: 0,
            cxp: 0,
            phase: AmPhase::Idle,
            timer: 0.0,
            pos: 0,
            cmd: 0,
            k: 0,
            n: 0,
            seed: 0,
            cursor: None,
        }
    }

    fn blank(&self, row: usize) -> Cell {
        let b = self.bgs[(self.rlvl[row] as usize).min(AM_LV - 1)];
        Cell::new(' ', b, b)
    }

    /// Znak w pozycji kursora.
    fn put(&mut self, g: &mut Grid, c: char, kind: u8) {
        if self.cxp < self.w {
            let k = self.cy * self.cols + self.x0 + self.cxp;
            let l = (self.rlvl[self.cy] as usize).min(AM_LV - 1);
            g.cells[k] = Cell::new(c, self.pal[kind as usize][l], self.bgs[l]);
            self.kind[k] = kind;
        }
        self.cxp += 1;
    }

    fn put_str(&mut self, g: &mut Grid, s: &str, kind: u8) {
        for c in s.chars() {
            self.put(g, c, kind);
        }
    }

    fn newline(&mut self, g: &mut Grid) {
        self.cxp = 0;
        self.cy += 1;
        if self.cy >= self.rows {
            self.cy = self.rows - 1;
            scroll_up(g, Cell::new(' ', self.col[AM_BG], self.col[AM_BG]));
            let c = self.cols;
            let n = self.kind.len();
            if n > c {
                self.kind.copy_within(c.., 0);
            }
            for v in &mut self.kind[n.saturating_sub(c)..] {
                *v = AM_EMPTY;
            }
            // wiersze przesunęły się pod linią skanowania – przekoloruj
            self.rlvl.iter_mut().for_each(|v| *v = DIRTY);
        }
    }

    fn prompt(&mut self, g: &mut Grid, rng: &mut Rng) {
        self.put_str(g, "vax% ", 0);
        self.phase = AmPhase::Idle;
        self.timer = rng.range(0.8, 2.8);
    }

    /// Generuje linię `k` wyniku polecenia; `false` = koniec wyniku.
    fn output(&mut self, ck: Clock) -> bool {
        let (k, n, seed) = (self.k, self.n, self.seed);
        let l = &mut self.line;
        l.clear();
        l.attr(2);
        let h = |i: usize| hash2(seed as i32, i as i32);
        match self.cmd {
            0 => {
                if k == 0 {
                    let _ = write!(l, "total {}", 40 + h(99) % 400);
                } else if k <= n {
                    let name = AM_FILES[(seed as usize + k * 5) % AM_FILES.len()];
                    let hv = h(k);
                    let (perm, size) = if name == "src" { ("drwxr-xr-x", 512) } else { ("-rw-r--r--", 120 + hv % 24000) };
                    let _ = write!(
                        l,
                        "{}  1 op    staff {:>7} Nov {:>2} {:02}:{:02} {}",
                        perm,
                        size,
                        1 + (hv >> 8) % 29,
                        (hv >> 13) % 24,
                        (hv >> 18) % 60,
                        name
                    );
                } else {
                    return false;
                }
            }
            1 => {
                if k > 0 {
                    return false;
                }
                let h12 = (ck.h + 11) % 12 + 1;
                let ap = if ck.h < 12 { "am" } else { "pm" };
                let _ = write!(
                    l,
                    "{:>2}:{:02}{}  up 12 days,  3:07,  {} users,  load average: 0.{:02}, 0.{:02}, 0.{:02}",
                    h12,
                    ck.m,
                    ap,
                    2 + h(1) % 3,
                    h(2) % 40,
                    h(3) % 40,
                    h(4) % 40
                );
            }
            2 => match k {
                0 => {
                    l.add(2, "PING gw (10.0.0.1): 56 data bytes");
                }
                1..=4 => {
                    let _ = write!(l, "64 bytes from 10.0.0.1: icmp_seq={} ttl=255 time={}.{:03} ms", k - 1, 1 + h(k) % 3, h(k + 9) % 1000);
                }
                5 => {}
                6 => {
                    l.add(3, "----gw PING Statistics----");
                }
                7 => {
                    l.add(2, "4 packets transmitted, 4 packets received, 0% packet loss");
                }
                _ => return false,
            },
            3 => {
                let Some(s) = AM_DF.get(k) else { return false };
                l.add(if k == 0 { 3 } else { 2 }, s);
            }
            4 => {
                if k < n {
                    let _ = write!(l, "cc -O -c {}.c", AM_SRC[(seed as usize + k) % AM_SRC.len()]);
                } else if k == n {
                    l.add(2, "ld -o glyphd *.o -lc");
                } else if k == n + 1 {
                    let _ =
                        write!(l.attr(3), "glyphd: text {}  data {}  bss {}", 20480 + h(5) % 8192, 1024 + h(6) % 2048, 4096 + h(7) % 4096);
                } else {
                    return false;
                }
            }
            5 => {
                if k >= n {
                    return false;
                }
                const USERS: [&str; 5] = ["op", "kim", "root", "lee", "ada"];
                const TTYS: [&str; 4] = ["console", "ttyp0", "ttyp1", "ttyp2"];
                let hv = h(k);
                let _ = write!(
                    l,
                    "{:<8} {:<8} Nov {:>2} {:02}:{:02}",
                    USERS[(seed as usize + k) % USERS.len()],
                    TTYS[k % TTYS.len()],
                    28 + hv % 3,
                    hv % 24,
                    (hv >> 7) % 60
                );
            }
            6 => {
                if k > 0 {
                    return false;
                }
                let _ = write!(l, "Mon Nov 30 {:02}:{:02}:{:02} EST 1987", ck.h, ck.m, ck.s);
            }
            7 => {
                let Some(s) = AM_NOTES.get(k) else { return false };
                l.add(2, s);
            }
            8 => {
                let Some(s) = AM_PS.get(k) else { return false };
                l.add(if k == 0 { 3 } else { 2 }, s);
            }
            _ => {
                if k > 0 {
                    return false;
                }
                l.add(2, AM_FORTUNE[seed as usize % AM_FORTUNE.len()]);
            }
        }
        true
    }

    /// Przerwa po linii wyniku (ping czeka sekundę, kompilacja trwa).
    fn out_delay(&self, rng: &mut Rng) -> f32 {
        match self.cmd {
            2 if (1..=4).contains(&self.k) => rng.range(0.95, 1.05),
            4 => rng.range(0.4, 1.1),
            _ => rng.range(0.02, 0.12),
        }
    }

    /// Logika sesji (pisanie, wyniki, przewijanie).
    fn tick(&mut self, g: &mut Grid, rng: &mut Rng, ck: Clock, dt: f32) {
        let mut t = dt;
        let mut guard = 0;
        while t > 0.0 && guard < 64 {
            guard += 1;
            match self.phase {
                AmPhase::Idle => {
                    let u = t.min(self.timer);
                    self.timer -= u;
                    t -= u;
                    if self.timer <= 0.0 {
                        // nowe polecenie (bez powtórzeń pod rząd)
                        let mut c = rng.below(AM_CMDS.len());
                        if c == self.cmd {
                            c = (c + 1 + rng.below(AM_CMDS.len() - 1)) % AM_CMDS.len();
                        }
                        self.cmd = c;
                        self.seed = rng.next_u32() >> 1;
                        self.n = 3 + rng.below(4);
                        self.line.clear();
                        self.line.add(1, AM_CMDS[c]);
                        self.pos = 0;
                        self.phase = AmPhase::Type;
                        self.timer = rng.range(0.15, 0.4);
                    }
                }
                AmPhase::Type => {
                    let u = t.min(self.timer);
                    self.timer -= u;
                    t -= u;
                    if self.timer <= 0.0 {
                        if self.pos < self.line.len {
                            let c = self.line.ch[self.pos];
                            self.put(g, c, 1);
                            self.pos += 1;
                            // nierówne tempo pisania, czasem chwila zastanowienia
                            self.timer = if rng.chance(0.08) { rng.range(0.25, 0.6) } else { rng.range(0.05, 0.16) };
                            if self.pos == self.line.len {
                                self.timer = rng.range(0.3, 0.6);
                            }
                        } else {
                            self.newline(g);
                            self.k = 0;
                            self.phase = AmPhase::Gap;
                            self.timer = rng.range(0.1, 0.3);
                        }
                    }
                }
                AmPhase::Out => {
                    // wynik pojawia się szybko (ok. 600 znaków/s)
                    let left = self.line.len - self.pos;
                    let can = ((t * 600.0) as usize).max(1).min(left);
                    for i in 0..can {
                        let (c, a) = (self.line.ch[self.pos + i], self.line.at[self.pos + i]);
                        self.put(g, c, a as u8);
                    }
                    self.pos += can;
                    t -= can as f32 / 600.0;
                    if self.pos >= self.line.len {
                        self.newline(g);
                        self.timer = self.out_delay(rng);
                        self.k += 1;
                        self.phase = AmPhase::Gap;
                    }
                }
                AmPhase::Gap => {
                    let u = t.min(self.timer);
                    self.timer -= u;
                    t -= u;
                    if self.timer <= 0.0 {
                        if self.output(ck) {
                            self.pos = 0;
                            self.phase = AmPhase::Out;
                        } else {
                            self.prompt(g, rng);
                        }
                    }
                }
            }
        }
    }

    /// Linia skanowania: jaśniejszy pas wierszy wolno przesuwający się w dół.
    fn scan(&mut self, g: &mut Grid, t: f32) {
        let rows = self.rows as f32;
        let band = (rows / 16.0).max(2.0);
        let speed = (rows / 12.0).max(1.0);
        let period = (rows + 2.0 * band) / speed + 2.0;
        let p = (t / period).fract() * period * speed - band;
        for r in 0..self.rows {
            let d = ((r as f32 + 0.5 - p) / band).abs();
            let l = if d < 1.0 { ((1.0 - d) * (AM_LV - 1) as f32).ceil() as u8 } else { 0 };
            if l == self.rlvl[r] {
                continue;
            }
            self.rlvl[r] = l;
            let (l, cols) = (l as usize, self.cols);
            for x in 0..cols {
                let k = r * cols + x;
                let c = &mut g.cells[k];
                c.bg = self.bgs[l];
                c.fg = match self.kind[k] {
                    AM_EMPTY => self.bgs[l],
                    kd => self.pal[kd as usize][l],
                };
            }
        }
    }
}

impl Effect for Amber {
    fn colors(&self) -> &'static [ColorSlot] {
        AM_COLORS
    }

    fn set_colors(&mut self, colors: &[u32]) {
        copy_colors(&mut self.col, colors);
    }

    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        self.cols = g.cols;
        self.rows = g.rows;
        (self.x0, self.w) = text_area(g.cols, 92);
        self.kind = vec![AM_EMPTY; g.cols * g.rows];
        self.rlvl = vec![0; g.rows];
        // tekst w pasie skanowania – coraz jaśniejszy odcień swojego koloru
        for i in 0..4 {
            for l in 0..AM_LV {
                self.pal[i][l] = color::scale(self.col[i], 1.0 + 0.09 * l as f32);
            }
        }
        // tło rozjaśnione tylko w samym środku pasa (mniej przerysowań)
        self.bgs = [self.col[AM_BG]; AM_LV];
        self.bgs[AM_LV - 1] = self.col[AM_SCAN];
        clear(g, self.col[AM_BG]);
        self.cy = 0;
        self.cxp = 0;
        self.cursor = None;
        self.cmd = 0;
        // "Historia" sesji – ekran od razu częściowo zapełniony.
        self.put_str(g, "vax% ", 0);
        self.phase = AmPhase::Idle;
        self.timer = 0.0;
        let target = (g.rows * 2 / 3).max(1);
        for _ in 0..3000 {
            if self.cy >= target && self.phase == AmPhase::Idle {
                break;
            }
            self.tick(g, &mut cx.rng, cx.clock, 0.25);
        }
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        if g.cols != self.cols || g.rows != self.rows {
            self.init(g, cx);
            return;
        }
        // zgaś kursor przed pisaniem
        if let Some((x, y)) = self.cursor.take() {
            if y < self.rows && x < self.cols {
                g.cells[y * self.cols + x] = self.blank(y);
            }
        }
        self.tick(g, &mut cx.rng, cx.clock, cx.dt);
        self.scan(g, cx.t);
        // mrugający kursor blokowy
        let x = self.x0 + self.cxp;
        if (cx.t * 1.8).fract() < 0.55 && self.cxp < self.w && x < self.cols && self.phase != AmPhase::Out {
            let k = self.cy * self.cols + x;
            if self.kind[k] == AM_EMPTY {
                let l = (self.rlvl[self.cy] as usize).min(AM_LV - 1);
                g.cells[k] = Cell::new('█', self.pal[2][l], self.bgs[l]);
                self.cursor = Some((x, self.cy));
            }
        }
    }
}

// ===========================================================================
// Hex dump (styl `hexdump -C`)
// ===========================================================================

const HX_COLORS: &[ColorSlot] = &[
    ColorSlot { id: "offset", name: "Offsety", default: 0x435060 },
    ColorSlot { id: "hex", name: "Bajty (hex)", default: 0x7A8BA4 },
    ColorSlot { id: "ascii", name: "Znaki ASCII", default: 0x74B088 },
    ColorSlot { id: "hl_text", name: "Podświetlenie – tekst", default: 0xD2E0F0 },
    ColorSlot { id: "hl_bg", name: "Podświetlenie – tło", default: 0x1A2A3E },
    ColorSlot { id: "bg", name: "Tło", default: 0x06080B },
];

/// Kolory hex dumpu wyliczone ze slotów.
#[derive(Clone, Copy, Default)]
struct HxPal {
    off: u32,
    hex: u32,
    /// bajty 00 – przygaszone
    zero: u32,
    asc: u32,
    /// kropki zamiast niedrukowalnych znaków
    dot: u32,
    pipe: u32,
    hl_fg: u32,
    hl_bg: u32,
    bg: u32,
}

impl HxPal {
    fn new(c: &[u32; 6]) -> HxPal {
        let bg = c[5];
        HxPal {
            off: c[0],
            hex: c[1],
            zero: color::lerp(bg, c[1], 0.43),
            asc: c[2],
            dot: color::lerp(bg, c[2], 0.42),
            pipe: color::lerp(bg, c[0], 0.8),
            hl_fg: c[3],
            hl_bg: c[4],
            bg,
        }
    }
}
const HEXD: &[u8; 16] = b"0123456789abcdef";

/// Nagłówek ELF (x86-64).
const ELF_HDR: [u8; 64] = [
    0x7f, 0x45, 0x4c, 0x46, 0x02, 0x01, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, //
    0x03, 0x00, 0x3e, 0x00, 0x01, 0x00, 0x00, 0x00, 0x60, 0x10, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, //
    0x40, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xa8, 0x3a, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, //
    0x00, 0x00, 0x00, 0x00, 0x40, 0x00, 0x38, 0x00, 0x0d, 0x00, 0x40, 0x00, 0x1f, 0x00, 0x1e, 0x00,
];
/// Częste bajty kodu x86-64.
const X86: &[u8] = &[
    0x48, 0x89, 0x8b, 0xe8, 0x83, 0xc4, 0xc3, 0x55, 0x5d, 0x0f, 0x85, 0x84, 0x74, 0x75, 0xeb, 0x31, 0xc0, 0xff, 0x00, 0x00, 0x41, 0x24,
    0x45, 0x8d, 0x05, 0xe5, 0x90, 0x4c, 0x01, 0x08, 0x10, 0xf8,
];
/// Tablica napisów (jak w sekcjach .dynstr / .shstrtab).
const STRTAB: &[u8] = b"\0libc.so.6\0printf\0malloc\0free\0__cxa_finalize\0memcpy\0strlen\0GLIBC_2.2.5\0GLIBC_2.14\0\
_ITM_deregisterTMCloneTable\0__gmon_start__\0glyphwall\0render_cells\0atlas_index\0step_effect\0\
.shstrtab\0.interp\0.note.gnu.build-id\0.gnu.hash\0.dynsym\0.dynstr\0.rela.dyn\0.init\0.plt\0.text\0\
.fini\0.rodata\0.eh_frame\0.data\0.bss\0.comment\0GCC: (GNU) 13.2.0\0";

#[derive(Clone, Copy, PartialEq)]
enum Seg {
    Header,
    Code,
    Strings,
    Zeros,
    Table,
    Data,
}

struct HexDump {
    col: [u32; 6],
    p: HxPal,
    cols: usize,
    rows: usize,
    x0: usize,
    /// Bajtów na linię (16, na wąskim ekranie mniej).
    n: usize,
    y: usize,
    off: u32,
    seg: Seg,
    left: u32,
    zero_shown: bool,
    sp: usize,
    ptr: u32,
    acc: f32,
    next: f32,
    buf: [u8; 16],
}

impl HexDump {
    fn new() -> HexDump {
        HexDump {
            col: slot_defaults(HX_COLORS),
            p: HxPal::default(),
            cols: 0,
            rows: 0,
            x0: 0,
            n: 16,
            y: 0,
            off: 0,
            seg: Seg::Header,
            left: 4,
            zero_shown: false,
            sp: 0,
            ptr: 0x401a30,
            acc: 0.0,
            next: 0.25,
            buf: [0; 16],
        }
    }

    fn width(n: usize) -> usize {
        10 + 3 * n + usize::from(n > 8) + 1 + n + 2
    }

    /// Następne 16 bajtów "pliku"; `false` = linia `*` (powtórzone zera).
    fn gen(&mut self, rng: &mut Rng) -> bool {
        if self.left == 0 {
            // kolejna sekcja pliku
            let r = rng.f32();
            self.seg = if r < 0.34 {
                Seg::Code
            } else if r < 0.52 {
                Seg::Strings
            } else if r < 0.66 {
                Seg::Zeros
            } else if r < 0.82 {
                Seg::Table
            } else {
                Seg::Data
            };
            self.left = match self.seg {
                Seg::Zeros => 2 + rng.below(40) as u32,
                Seg::Strings => 3 + rng.below(8) as u32,
                _ => 3 + rng.below(14) as u32,
            };
            self.zero_shown = false;
            if self.seg == Seg::Strings {
                self.sp = rng.below(STRTAB.len());
            }
        }
        self.left -= 1;
        let n = self.n;
        match self.seg {
            Seg::Header => {
                for i in 0..n {
                    self.buf[i] = ELF_HDR[(self.off as usize + i) % 64];
                }
            }
            Seg::Code => {
                for i in 0..n {
                    self.buf[i] = if rng.chance(0.7) { rng.pick(X86) } else { rng.next_u32() as u8 };
                }
            }
            Seg::Strings => {
                for i in 0..n {
                    self.buf[i] = STRTAB[self.sp % STRTAB.len()];
                    self.sp += 1;
                }
            }
            Seg::Zeros => {
                if self.zero_shown {
                    // pozostałe identyczne linie: "*" i przeskok offsetu
                    self.off = self.off.wrapping_add((self.left + 1) * n as u32);
                    self.left = 0;
                    return false;
                }
                self.zero_shown = true;
                self.buf[..n].fill(0);
            }
            Seg::Table => {
                for i in 0..n {
                    if i % 8 == 0 {
                        self.ptr = self.ptr.wrapping_add(8 + 8 * rng.below(12) as u32);
                    }
                    let sh = (i % 8) * 8;
                    self.buf[i] = if sh < 32 { (self.ptr >> sh) as u8 } else { 0 };
                }
            }
            Seg::Data => {
                for i in 0..n {
                    self.buf[i] = rng.next_u32() as u8;
                }
            }
        }
        true
    }

    /// Wypisuje kolejną linię w wierszu `y`.
    fn emit(&mut self, g: &mut Grid, rng: &mut Rng) {
        if self.y >= self.rows {
            scroll_up(g, Cell::new(' ', self.p.bg, self.p.bg));
            self.y = self.rows - 1;
        }
        let y = self.y as i32;
        let x0 = self.x0 as i32;
        let n = self.n;
        if !self.gen(rng) {
            g.set(x0, y, Cell::new('*', self.p.off, self.p.bg));
            self.y += 1;
            return;
        }
        // offset
        for i in 0..8u32 {
            let d = HEXD[((self.off >> (28 - 4 * i)) & 0xF) as usize] as char;
            g.set(x0 + i as i32, y, Cell::new(d, self.p.off, self.p.bg));
        }
        // czasem podświetlony fragment (jak trafienie wyszukiwania)
        let zero = self.buf[..n].iter().all(|&b| b == 0);
        let (hs, he) = if !zero && rng.chance(0.12) {
            let s = rng.below(n);
            (s, (s + 2 + rng.below(4)).min(n))
        } else {
            (n, n)
        };
        let ax = x0 + 10 + 3 * n as i32 + i32::from(n > 8) + 1;
        g.set(ax, y, Cell::new('|', self.p.pipe, self.p.bg));
        g.set(ax + 1 + n as i32, y, Cell::new('|', self.p.pipe, self.p.bg));
        for i in 0..n {
            let b = self.buf[i];
            let hl = i >= hs && i < he;
            let (fg, bg) = if hl {
                (self.p.hl_fg, self.p.hl_bg)
            } else if b == 0 {
                (self.p.zero, self.p.bg)
            } else {
                (self.p.hex, self.p.bg)
            };
            let hx = x0 + 10 + 3 * i as i32 + i32::from(i >= 8);
            g.set(hx, y, Cell::new(HEXD[(b >> 4) as usize] as char, fg, bg));
            g.set(hx + 1, y, Cell::new(HEXD[(b & 15) as usize] as char, fg, bg));
            // spacja wewnątrz podświetlenia też podświetlona
            if hl && i + 1 < he {
                g.set(hx + 2, y, Cell::new(' ', bg, bg));
            }
            let (c, afg) = if (0x20..0x7f).contains(&b) { (b as char, self.p.asc) } else { ('.', self.p.dot) };
            g.set(ax + 1 + i as i32, y, Cell::new(c, if hl { self.p.hl_fg } else { afg }, bg));
        }
        self.off = self.off.wrapping_add(n as u32);
        self.y += 1;
    }
}

impl Effect for HexDump {
    fn colors(&self) -> &'static [ColorSlot] {
        HX_COLORS
    }

    fn set_colors(&mut self, colors: &[u32]) {
        copy_colors(&mut self.col, colors);
    }

    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        self.p = HxPal::new(&self.col);
        let keep_n = |n: usize| Self::width(n) <= g.cols;
        self.n = [16, 8, 4, 2].into_iter().find(|&n| keep_n(n)).unwrap_or(1);
        self.cols = g.cols;
        self.rows = g.rows;
        self.x0 = (g.cols.saturating_sub(Self::width(self.n))) / 2;
        self.y = 0;
        self.off = 0;
        self.seg = Seg::Header;
        self.left = (64 / self.n) as u32;
        self.acc = 0.0;
        clear(g, self.p.bg);
        // ekran od razu zapełniony (bez przewijania)
        for _ in 0..g.rows.saturating_sub(1) {
            self.emit(g, &mut cx.rng);
        }
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        if g.cols != self.cols || g.rows != self.rows {
            self.init(g, cx);
            return;
        }
        self.acc += cx.dt;
        let mut guard = 0;
        while self.acc >= self.next && guard < 4 {
            guard += 1;
            self.acc -= self.next;
            self.next = cx.rng.range(0.18, 0.32);
            self.emit(g, &mut cx.rng);
        }
        if guard == 4 {
            self.acc = 0.0;
        }
    }
}

// ===========================================================================
// Boot log (start systemu w stylu Linux / systemd)
// ===========================================================================

const BL_COLORS: &[ColorSlot] = &[
    ColorSlot { id: "text", name: "Tekst", default: 0xA7AEB5 },
    ColorSlot { id: "ok", name: "Status OK", default: 0x4CB864 },
    ColorSlot { id: "warn", name: "Status WARN", default: 0xCFAE4A },
    ColorSlot { id: "accent", name: "Nazwa systemu", default: 0x6EA4D4 },
    ColorSlot { id: "bg", name: "Tło", default: 0x060708 },
];

/// Kolory logu wyliczone ze slotów.
#[derive(Clone, Copy, Default)]
struct BlPal {
    txt: u32,
    /// komunikaty jądra – trochę ciemniejsze
    ktxt: u32,
    /// znaczniki czasu jądra
    dim: u32,
    ok: u32,
    warn: u32,
    hi: u32,
    bg: u32,
}

impl BlPal {
    fn new(c: &[u32; 5]) -> BlPal {
        let bg = c[4];
        BlPal { txt: c[0], ktxt: color::lerp(bg, c[0], 0.83), dim: color::lerp(bg, c[0], 0.52), ok: c[1], warn: c[2], hi: c[3], bg }
    }
}

const BL_KERNEL: &[&str] = &[
    "Linux version 6.6.15-glyph (gcc 13.2.0, GNU ld 2.41) #1 SMP PREEMPT_DYNAMIC",
    "Command line: BOOT_IMAGE=/boot/vmlinuz-6.6.15 root=/dev/nvme0n1p2 ro quiet",
    "BIOS-provided physical RAM map:",
    "DMI: Glyph Systems GW-240/65, BIOS 1.07 11/30/2026",
    "Memory: 16308452K/16723512K available (16384K kernel code)",
    "smpboot: CPU0: Generic x86-64 Processor (family: 0x19, model: 0x50)",
    "Mount-cache hash table entries: 32768 (order: 6, 262144 bytes)",
    "ACPI: Interpreter enabled",
    "PCI: Using configuration type 1 for base access",
    "nvme nvme0: 8/0/0 default/read/poll queues",
    " nvme0n1: p1 p2 p3",
    "EXT4-fs (nvme0n1p2): mounted filesystem with ordered data mode",
    "Run /sbin/init as init process",
    "systemd[1]: systemd 254 running in system mode (+PAM +AUDIT +SELINUX)",
    "systemd[1]: Detected architecture x86-64.",
    "systemd[1]: Hostname set to <glyphwall>.",
];

const BL_UNITS: &[&str] = &[
    "Created slice system-getty.slice.",
    "Created slice system-modprobe.slice.",
    "Created slice User and Session Slice.",
    "Started Dispatch Password Requests to Console Directory Watch.",
    "Reached target Local Encrypted Volumes.",
    "Reached target Path Units.",
    "Reached target Slice Units.",
    "Reached target Swaps.",
    "Listening on Device-mapper event daemon FIFOs.",
    "Listening on Journal Socket.",
    "Listening on udev Control Socket.",
    "Listening on udev Kernel Socket.",
    "Mounted Huge Pages File System.",
    "Mounted POSIX Message Queue File System.",
    "Mounted Kernel Debug File System.",
    "Finished Create List of Static Device Nodes.",
    "Finished Load Kernel Module configfs.",
    "Finished Load Kernel Module drm.",
    "Finished Remount Root and Kernel File Systems.",
    "Started Journal Service.",
    "Finished Load/Save Random Seed.",
    "Finished Apply Kernel Variables.",
    "Started Rule-based Manager for Device Events and Files.",
    "Reached target Local File Systems (Pre).",
    "Mounted /boot/efi.",
    "Reached target Local File Systems.",
    "Finished Create Volatile Files and Directories.",
    "Started Network Time Synchronization.",
    "Reached target System Time Set.",
    "Finished Record System Boot/Shutdown in UTMP.",
    "Reached target System Initialization.",
    "Started Daily apt download activities.",
    "Started Daily Cleanup of Temporary Directories.",
    "Reached target Timer Units.",
    "Listening on D-Bus System Message Bus Socket.",
    "Reached target Socket Units.",
    "Reached target Basic System.",
    "Started D-Bus System Message Bus.",
    "Started Network Manager.",
    "Started User Login Management.",
    "Started System Logging Service.",
    "Reached target Network.",
    "Started OpenBSD Secure Shell server.",
    "Started Glyphwall Wallpaper Daemon.",
    "Started Permit User Sessions.",
    "Started Getty on tty1.",
    "Reached target Login Prompts.",
    "Reached target Multi-User System.",
    "Reached target Graphical Interface.",
];

const BL_WARNS: &[&str] = &[
    "Failed to load firmware rtl_nic/rtl8168h-2.fw, using built-in.",
    "Clock skew detected, adjusting system time.",
    "Unit lvm2-monitor.service is masked, skipping.",
    "Filesystem on /dev/nvme0n1p3 was not cleanly unmounted.",
];

#[derive(Clone, Copy, PartialEq)]
enum BlStage {
    Kernel,
    Welcome,
    Units,
    Pause,
    /// Ekran logowania z mrugającym kursorem.
    Login,
}

struct BootLog {
    col: [u32; 5],
    p: BlPal,
    cols: usize,
    rows: usize,
    x0: usize,
    w: usize,
    y: usize,
    x: usize,
    line: Line,
    typing: bool,
    pos: usize,
    acc: f32,
    cps: f32,
    timer: f32,
    stage: BlStage,
    k: usize,
    /// "Starting …" już wypisane dla bieżącej jednostki.
    started: bool,
    ktime: f32,
    cursor: Option<(usize, usize)>,
}

impl BootLog {
    fn new() -> BootLog {
        BootLog {
            col: slot_defaults(BL_COLORS),
            p: BlPal::default(),
            cols: 0,
            rows: 0,
            x0: 0,
            w: 0,
            y: 0,
            x: 0,
            line: Line::new(),
            typing: false,
            pos: 0,
            acc: 0.0,
            cps: 800.0,
            timer: 0.0,
            stage: BlStage::Kernel,
            k: 0,
            started: false,
            ktime: 0.0,
            cursor: None,
        }
    }

    fn put(&mut self, g: &mut Grid, c: char, fg: u32) {
        if self.x < self.w {
            g.cells[self.y * self.cols + self.x0 + self.x] = Cell::new(c, fg, self.p.bg);
        }
        self.x += 1;
    }

    fn put_at(&mut self, g: &mut Grid, y: usize, s: &str) {
        self.y = y.min(self.rows - 1);
        self.x = 0;
        for c in s.chars() {
            self.put(g, c, self.p.txt);
        }
    }

    fn newline(&mut self, g: &mut Grid) {
        self.x = 0;
        self.y += 1;
        if self.y >= self.rows {
            self.y = self.rows - 1;
            scroll_up(g, Cell::new(' ', self.p.bg, self.p.bg));
        }
    }

    fn restart(&mut self, g: &mut Grid) {
        clear(g, self.p.bg);
        self.x = 0;
        self.y = 0;
        self.stage = BlStage::Kernel;
        self.k = 0;
        self.ktime = 0.0;
        self.started = false;
        self.typing = false;
        self.timer = 0.4;
    }

    /// Przygotowuje następną linię (albo przechodzi do kolejnego etapu).
    fn next(&mut self, g: &mut Grid, rng: &mut Rng) {
        self.line.clear();
        self.pos = 0;
        self.acc = 0.0;
        self.typing = true;
        match self.stage {
            BlStage::Kernel => {
                let Some(s) = BL_KERNEL.get(self.k) else {
                    self.stage = BlStage::Welcome;
                    self.k = 0;
                    self.typing = false;
                    self.timer = 0.5;
                    return;
                };
                if self.k > 1 {
                    self.ktime += rng.range(0.002, 0.11);
                }
                let us = (self.ktime * 1e6) as u64;
                let _ = write!(self.line.attr(self.p.dim), "[{:5}.{:06}] ", us / 1_000_000, us % 1_000_000);
                self.line.add(self.p.ktxt, s);
                self.k += 1;
                self.cps = 2500.0;
                self.timer = rng.range(0.01, 0.12);
            }
            BlStage::Welcome => {
                // pusty wiersz, powitanie, pusty wiersz
                if self.k == 1 {
                    self.line.add(self.p.txt, "Welcome to ").add(self.p.hi, "GlyphOS 1.0").add(self.p.txt, "!");
                }
                self.k += 1;
                if self.k >= 3 {
                    self.stage = BlStage::Units;
                    self.k = 0;
                }
                self.cps = 2000.0;
                self.timer = 0.15;
            }
            BlStage::Units => {
                let Some(&s) = BL_UNITS.get(self.k) else {
                    self.stage = BlStage::Pause;
                    self.typing = false;
                    self.timer = 2.0;
                    return;
                };
                let l = &mut self.line;
                self.cps = rng.range(500.0, 1100.0);
                self.timer = if rng.chance(0.15) { rng.range(0.3, 0.8) } else { rng.range(0.03, 0.22) };
                if !self.started && rng.chance(0.06) {
                    // ostrzeżenie wtrącone między jednostki
                    l.add(self.p.txt, "[").add(self.p.warn, " WARN ").add(self.p.txt, "] ").add(self.p.txt, rng.pick(BL_WARNS));
                    self.timer = rng.range(0.2, 0.5);
                    return;
                }
                if !self.started && s.starts_with("Started ") && rng.chance(0.3) {
                    // "Starting X..." a chwilę później "[  OK  ] Started X."
                    let name = s.trim_start_matches("Started ").trim_end_matches('.');
                    l.add(self.p.txt, "         Starting ").add(self.p.txt, name).add(self.p.txt, "...");
                    self.started = true;
                    self.timer = rng.range(0.25, 0.9);
                    return;
                }
                l.add(self.p.txt, "[").add(self.p.ok, "  OK  ").add(self.p.txt, "] ").add(self.p.txt, s);
                self.started = false;
                self.k += 1;
            }
            BlStage::Pause => {
                // czysty ekran z zachętą logowania; kursor mruga przez kilka sekund
                clear(g, self.p.bg);
                self.typing = false;
                self.put_at(g, 1, "GlyphOS 1.0 glyphwall tty1");
                self.put_at(g, 3, "glyphwall login: ");
                self.stage = BlStage::Login;
                self.timer = 7.0;
            }
            BlStage::Login => self.restart(g),
        }
    }

    fn tick(&mut self, g: &mut Grid, rng: &mut Rng, dt: f32) {
        let mut t = dt;
        let mut guard = 0;
        while t > 0.0 && guard < 64 {
            guard += 1;
            if self.typing {
                let left = self.line.len - self.pos;
                self.acc += t * self.cps;
                let can = (self.acc as usize).min(left);
                self.acc -= can as f32;
                for i in 0..can {
                    let (c, fg) = (self.line.ch[self.pos + i], self.line.at[self.pos + i]);
                    self.put(g, c, fg);
                }
                self.pos += can;
                if self.pos >= self.line.len {
                    // niewykorzystany czas przechodzi na kolejne linie
                    t = self.acc / self.cps;
                    self.acc = 0.0;
                    self.typing = false;
                    self.newline(g);
                } else {
                    t = 0.0;
                }
            } else if self.timer > 0.0 {
                let u = t.min(self.timer);
                self.timer -= u;
                t -= u;
            } else {
                self.next(g, rng);
            }
        }
    }
}

impl Effect for BootLog {
    fn colors(&self) -> &'static [ColorSlot] {
        BL_COLORS
    }

    fn set_colors(&mut self, colors: &[u32]) {
        copy_colors(&mut self.col, colors);
    }

    fn init(&mut self, g: &mut Grid, _cx: &mut Ctx) {
        self.p = BlPal::new(&self.col);
        self.cols = g.cols;
        self.rows = g.rows;
        (self.x0, self.w) = text_area(g.cols, 100);
        self.cursor = None;
        self.restart(g);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        if g.cols != self.cols || g.rows != self.rows {
            self.init(g, cx);
            return;
        }
        if let Some((x, y)) = self.cursor.take() {
            if x < self.cols && y < self.rows {
                g.cells[y * self.cols + x] = Cell::new(' ', self.p.bg, self.p.bg);
            }
        }
        self.tick(g, &mut cx.rng, cx.dt);
        // migający kursor przy "login:"
        if self.stage == BlStage::Login && self.x < self.w && (cx.t * 1.6).fract() < 0.5 {
            let x = self.x0 + self.x;
            g.cells[self.y * self.cols + x] = Cell::new('█', self.p.ktxt, self.p.bg);
            self.cursor = Some((x, self.y));
        }
    }
}
