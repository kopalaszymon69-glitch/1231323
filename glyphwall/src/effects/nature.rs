//! Tapety: Pogoda i natura.

use super::*;
use crate::color;
use crate::grid::{Cell, Grid};
use std::f32::consts::PI;

// ===========================================================================
// Wspólne narzędzia (używane też w underwater.rs)
// ===========================================================================

/// Warstwa tła + lista komórek zajętych w poprzedniej klatce przez ruchome
/// obiekty. Na początku klatki przywracamy tylko te komórki – reszta siatki
/// zostaje nietknięta, więc renderer nie ma czego przerysowywać.
pub(super) struct Layer {
    pub bg: Vec<Cell>,
    dirty: Vec<u32>,
    pub cols: i32,
    pub rows: i32,
}

impl Layer {
    pub fn new() -> Layer {
        Layer { bg: Vec::new(), dirty: Vec::new(), cols: 0, rows: 0 }
    }

    /// Zapamiętuje bieżącą siatkę jako tło (w `init`, po narysowaniu sceny).
    pub fn capture(&mut self, g: &Grid) {
        self.bg.clear();
        self.bg.extend_from_slice(&g.cells);
        self.dirty.clear();
        self.dirty.reserve(g.cells.len().min(1 << 15));
        self.cols = g.cols as i32;
        self.rows = g.rows as i32;
    }

    /// Przywraca tło w komórkach zajętych w poprzedniej klatce.
    pub fn restore(&mut self, g: &mut Grid) {
        for &i in &self.dirty {
            g.cells[i as usize] = self.bg[i as usize];
        }
        self.dirty.clear();
    }

    /// Kopiuje całe tło do siatki (po dużej zmianie tła, np. błysku).
    pub fn repaint(&mut self, g: &mut Grid) {
        g.cells.copy_from_slice(&self.bg);
        self.dirty.clear();
    }

    #[inline]
    pub fn idx(&self, x: i32, y: i32) -> Option<usize> {
        if x >= 0 && y >= 0 && x < self.cols && y < self.rows {
            Some((y * self.cols + x) as usize)
        } else {
            None
        }
    }

    /// Znak na kolorze tła warstwy.
    #[inline]
    pub fn put(&mut self, g: &mut Grid, x: i32, y: i32, ch: char, fg: u32) {
        if let Some(i) = self.idx(x, y) {
            g.cells[i] = Cell::new(ch, fg, self.bg[i].bg);
            self.dirty.push(i as u32);
        }
    }

    /// Znak na tle narysowanym już w tej klatce (np. na poświacie).
    #[inline]
    pub fn put_over(&mut self, g: &mut Grid, x: i32, y: i32, ch: char, fg: u32) {
        if let Some(i) = self.idx(x, y) {
            g.cells[i] = Cell::new(ch, fg, g.cells[i].bg);
            self.dirty.push(i as u32);
        }
    }

    /// Pełna komórka (znak, kolor i tło).
    #[inline]
    pub fn put_cell(&mut self, g: &mut Grid, x: i32, y: i32, c: Cell) {
        if let Some(i) = self.idx(x, y) {
            g.cells[i] = c;
            self.dirty.push(i as u32);
        }
    }

    /// Trwała zmiana tła. Wołać po `restore`, a przed rysowaniem obiektów.
    #[inline]
    pub fn set_bg(&mut self, g: &mut Grid, i: usize, c: Cell) {
        if self.bg[i] != c {
            self.bg[i] = c;
            g.cells[i] = c;
        }
    }
}

// --- kolory od użytkownika (sloty) ---------------------------------------

/// Domyślne wartości slotów kolorów.
pub(super) fn slot_defaults<const N: usize>(slots: &[ColorSlot]) -> [u32; N] {
    let mut out = [0u32; N];
    for (o, s) in out.iter_mut().zip(slots) {
        *o = s.default;
    }
    out
}

/// Kopiuje kolory użytkownika (brakujące zostają bez zmian).
pub(super) fn set_slots(dst: &mut [u32], src: &[u32]) {
    for (d, s) in dst.iter_mut().zip(src) {
        *d = *s & 0xFFFFFF;
    }
}

/// Interpolacja między kolorami (skrót od `color::lerp`).
#[inline]
pub(super) fn mix(a: u32, b: u32, k: f32) -> u32 {
    color::lerp(a, b, k)
}

/// Szybka interpolacja całkowitoliczbowa (k = 0..256) – do pętli po wielu komórkach.
#[inline]
pub(super) fn mix_fast(a: u32, b: u32, k: u32) -> u32 {
    let k = k.min(256);
    let ch = |s: u32| {
        let (x, y) = ((a >> s) & 255, (b >> s) & 255);
        ((x * (256 - k) + y * k) >> 8) << s
    };
    ch(16) | ch(8) | ch(0)
}

/// Kolor `c` dobrany do domyślnej wartości slotu `def`, przesunięty o zmianę
/// slotu na `cur` – gradient tła zachowuje kształt, a zmienia odcień.
pub(super) fn shift(c: u32, def: u32, cur: u32) -> u32 {
    let ch = |s: u32| ((((c >> s) & 255) as i32 + ((cur >> s) & 255) as i32 - ((def >> s) & 255) as i32).clamp(0, 255)) as u8;
    color::rgb(ch(16), ch(8), ch(0))
}

/// Przystanki gradientu przesunięte jak w `shift`.
pub(super) fn shifted<const N: usize>(mut stops: [(f32, u32); N], def: u32, cur: u32) -> [(f32, u32); N] {
    for s in &mut stops {
        s.1 = shift(s.1, def, cur);
    }
    stops
}

/// Obrót barwy o `deg` stopni (rozpinanie palety z jednego koloru).
pub(super) fn hue_rot(c: u32, deg: f32) -> u32 {
    let (r, g, b) = color::to_f(c);
    let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
    let d = mx - mn;
    let h = if d <= 1e-6 {
        0.0
    } else if mx == r {
        60.0 * ((g - b) / d).rem_euclid(6.0)
    } else if mx == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    let s = if mx <= 1e-6 { 0.0 } else { d / mx };
    color::hsv(h + deg, s, mx)
}

/// Szarość o jasności koloru `c`.
pub(super) fn grey(c: u32) -> u32 {
    let l = color::luminance(c);
    color::rgbf(l, l, l)
}

// --- pozostałe ------------------------------------------------------------

/// Rozkłada odświeżanie wolno zmiennych pól na klatki: `hz` pełnych przejść
/// po wierszach na sekundę – koszt na sekundę nie zależy od liczby FPS.
#[derive(Clone, Copy, Default)]
pub(super) struct RowCursor {
    next: i32,
    acc: f32,
}

impl RowCursor {
    /// Zwraca (pierwszy wiersz, liczba wierszy) do odświeżenia w tej klatce;
    /// wiersze liczyć modulo `rows`.
    pub fn advance(&mut self, dt: f32, hz: f32, rows: i32) -> (i32, i32) {
        if rows <= 0 {
            return (0, 0);
        }
        self.acc += dt * hz * rows as f32;
        let n = (self.acc.floor() as i32).min(rows);
        self.acc = (self.acc - n as f32).min(rows as f32);
        let start = self.next.rem_euclid(rows);
        self.next = (start + n) % rows;
        (start, n)
    }
}

#[inline]
pub(super) fn smoothstep(a: f32, b: f32, v: f32) -> f32 {
    let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Wypełnia siatkę pionowym gradientem (spacje w kolorze tła).
pub(super) fn paint_vgrad(g: &mut Grid, stops: &[(f32, u32)]) {
    let den = (g.rows.max(2) - 1) as f32;
    for y in 0..g.rows {
        let c = gradient(stops, y as f32 / den);
        for cell in &mut g.cells[y * g.cols..(y + 1) * g.cols] {
            *cell = Cell::new(' ', c, c);
        }
    }
}

/// Okresowa (zawijana) tekstura szumu fraktalnego `w`×`h`, wartości ~0..1.
pub(super) fn noise_tex(w: usize, h: usize, cells_x: usize, cells_y: usize, octaves: u32, rng: &mut Rng) -> Vec<f32> {
    let mut out = vec![0.0f32; w * h];
    let mut lat: Vec<f32> = Vec::new();
    let (mut amp, mut norm) = (1.0f32, 0.0f32);
    let s = |v: f32| v * v * (3.0 - 2.0 * v);
    for o in 0..octaves {
        let (nx, ny) = ((cells_x << o).max(1), (cells_y << o).max(1));
        lat.clear();
        lat.extend((0..nx * ny).map(|_| rng.f32()));
        for y in 0..h {
            let fy = y as f32 * ny as f32 / h as f32;
            let y0 = fy.floor() as usize;
            let ty = s(fy - y0 as f32);
            let (y0, y1) = (y0 % ny, (y0 + 1) % ny);
            for x in 0..w {
                let fx = x as f32 * nx as f32 / w as f32;
                let x0 = fx.floor() as usize;
                let tx = s(fx - x0 as f32);
                let (x0, x1) = (x0 % nx, (x0 + 1) % nx);
                let a = lat[y0 * nx + x0] + (lat[y0 * nx + x1] - lat[y0 * nx + x0]) * tx;
                let b = lat[y1 * nx + x0] + (lat[y1 * nx + x1] - lat[y1 * nx + x0]) * tx;
                out[y * w + x] += (a + (b - a) * ty) * amp;
            }
        }
        norm += amp;
        amp *= 0.5;
    }
    for v in &mut out {
        *v /= norm;
    }
    out
}

/// Próbka tekstury `w`×`h` (potęgi dwójki) z interpolacją dwuliniową i zawijaniem.
#[inline]
pub(super) fn tex_sample(tex: &[f32], w: usize, h: usize, x: f32, y: f32) -> f32 {
    let (fx, fy) = (x.floor(), y.floor());
    let (tx, ty) = (x - fx, y - fy);
    let x0 = (fx as i32 as usize) & (w - 1);
    let y0 = (fy as i32 as usize) & (h - 1);
    let x1 = (x0 + 1) & (w - 1);
    let (r0, r1) = (y0 * w, ((y0 + 1) & (h - 1)) * w);
    let a = tex[r0 + x0] + (tex[r0 + x1] - tex[r0 + x0]) * tx;
    let b = tex[r1 + x0] + (tex[r1 + x1] - tex[r1 + x0]) * tx;
    a + (b - a) * ty
}

/// Gwiazda tła z powolnym mruganiem.
#[derive(Clone, Copy)]
pub(super) struct Star {
    i: usize,
    ch: char,
    c: u32,
    w: f32,
    ph: f32,
    lv: u8,
}

/// Rozsiewa `n` gwiazd w wierszach 0..ymax (tylko na pustych komórkach);
/// `c` – kolor najjaśniejszych gwiazd.
pub(super) fn make_stars(g: &Grid, rng: &mut Rng, n: usize, ymax: i32, c: u32, out: &mut Vec<Star>) {
    out.clear();
    let (cols, ymax) = (g.cols as i32, ymax.min(g.rows as i32));
    if ymax <= 0 || cols <= 0 {
        return;
    }
    for _ in 0..n {
        let x = rng.below(cols as usize) as i32;
        let y = ((rng.f32() * rng.f32()).sqrt() * ymax as f32) as i32;
        let i = (y.min(ymax - 1) * cols + x) as usize;
        if g.cells[i].ch != ' ' {
            continue;
        }
        let r = rng.f32();
        let (ch, k) = if r < 0.05 {
            ('*', 1.0)
        } else if r < 0.12 {
            ('+', 0.83)
        } else if r < 0.55 {
            ('·', 0.77)
        } else {
            ('.', 0.66)
        };
        out.push(Star { i, ch, c: color::scale(c, k), w: rng.range(0.3, 1.2), ph: rng.range(0.0, 6.3), lv: 255 });
    }
}

/// Mruganie: komórka zmienia się tylko przy zmianie poziomu jasności.
pub(super) fn twinkle(stars: &mut [Star], layer: &mut Layer, g: &mut Grid, t: f32) {
    for s in stars {
        let b = 0.5 + 0.5 * (t * s.w + s.ph).sin();
        let lv = (b * 2.99) as u8;
        if lv != s.lv {
            s.lv = lv;
            let bg = layer.bg[s.i].bg;
            layer.set_bg(g, s.i, Cell::new(s.ch, color::scale(s.c, 0.6 + 0.2 * lv as f32), bg));
        }
    }
}

// ===========================================================================
// Deszcz nocą i burza
// ===========================================================================

pub fn night_rain() -> Box<dyn Effect> {
    Box::new(Rain::new(false))
}

pub fn storm() -> Box<dyn Effect> {
    Box::new(Rain::new(true))
}

/// Szerokość (zawijanej) tekstury chmur.
const CLOUD_W: usize = 512;
/// Liczba poziomów gęstości chmur.
const CL_LV: usize = 8;
/// Liczba poziomów jasności błysku (0 = brak błysku).
const FLASH_LV: u32 = 2;
/// Czas widoczności pioruna (s).
const BOLT_T: f32 = 0.22;
/// Prędkość spadania kropli w warstwach [daleka, środkowa, bliska] (wiersze/s).
const RAIN_SPEED: [f32; 3] = [12.0, 19.0, 29.0];
/// Jasność kropli w warstwach względem tła: [warstwa][głowa, ogon].
const RAIN_K: [[f32; 2]; 3] = [[0.28, 0.18], [0.53, 0.35], [1.0, 0.64]];

const NIGHT_SLOTS: &[ColorSlot] = &[
    ColorSlot { id: "bg", name: "Background", default: 0x091020 },
    ColorSlot { id: "rain", name: "Raindrops", default: 0x6683ad },
    ColorSlot { id: "splash", name: "Splashes", default: 0x6a86ae },
    ColorSlot { id: "ground", name: "Ground", default: 0x0f1828 },
    ColorSlot { id: "city", name: "Buildings", default: 0x070b14 },
    ColorSlot { id: "windows", name: "Windows", default: 0x2a2620 },
];
const STORM_SLOTS: &[ColorSlot] = &[
    ColorSlot { id: "bg", name: "Background", default: 0x0a0d13 },
    ColorSlot { id: "rain", name: "Raindrops", default: 0x7280a0 },
    ColorSlot { id: "clouds", name: "Clouds", default: 0x30374a },
    ColorSlot { id: "bolt", name: "Lightning", default: 0xe8eeff },
    ColorSlot { id: "flash", name: "Sky flash", default: 0x384462 },
];

/// Kolory deszczu/burzy wyliczone ze slotów (w `init`).
#[derive(Clone, Copy, Default)]
struct RainCols {
    sky: [(f32, u32); 3],
    ground: [(f32, u32); 2],
    flash: u32,
    drops: [[u32; 2]; 3],
    splash: [u32; 3],
    puddle: u32,
    puddle_lit: u32,
    city: u32,
    /// Okna: [ciepłe, chłodne].
    win: [u32; 2],
    /// Chmury: wnętrze i prześwit, normalnie i w błysku.
    cloud: [u32; 4],
    /// Piorun: [główny start, główny koniec, gałąź start, gałąź koniec].
    bolt: [u32; 4],
}

#[derive(Clone, Copy, Default)]
struct Drop {
    x: f32,
    y: f32,
    land: f32,
    z: u8,
    len: u8,
}

#[derive(Clone, Copy, Default)]
struct Splash {
    x: i32,
    y: i32,
    age: f32,
    big: bool,
    on: bool,
}

#[derive(Clone, Copy)]
struct BoltCell {
    x: i32,
    y: i32,
    ch: char,
    main: bool,
}

struct Rain {
    storm: bool,
    layer: Layer,
    drops: Vec<Drop>,
    splashes: Vec<Splash>,
    next_splash: usize,
    cols: i32,
    rows: i32,
    /// Pierwszy wiersz "ziemi" (tu lądują krople).
    ground: i32,
    slanted: bool,
    /// Nocny deszcz: górny wiersz dalekich budynków w każdej kolumnie.
    skyline: Vec<i32>,
    // --- tylko burza ---
    cloud_rows: i32,
    cloud: Vec<f32>,
    /// Gotowe komórki chmur: [błysk][wiersz][gęstość].
    cloud_cells: Vec<Cell>,
    flash: f32,
    flash_q: u32,
    next_event: f32,
    bolt: Vec<BoltCell>,
    bolt_t: f32,
    cloud_cur: RowCursor,
    /// Kolory slotów i wyliczona z nich paleta.
    pal: [u32; 6],
    cc: RainCols,
}

/// Losuje nowe położenie kropli (nad ekranem albo – na starcie – gdziekolwiek).
fn respawn_drop(d: &mut Drop, rng: &mut Rng, cols: i32, rows: i32, ground: i32, slope: f32, fresh: bool) {
    let (lo, hi) = match d.z {
        0 => (0.0, 0.35),
        1 => (0.3, 0.7),
        _ => (0.65, 1.0),
    };
    let gh = (rows - ground) as f32;
    d.land = (ground as f32 + gh * rng.range(lo, hi)).min(rows as f32 - 0.01);
    // podczas spadania kropla przesuwa się o slope*land kolumn
    let drift = slope * d.land;
    let (a, b) = ((-drift).min(0.0), cols as f32 + (-drift).max(0.0));
    d.x = rng.range(a, b);
    d.y = if fresh { rng.range(-(rows as f32) * 0.3, d.land) } else { -rng.range(0.0, rows as f32 * 0.3 + 1.0) };
    d.len = match d.z {
        0 => 1,
        1 => 1 + rng.below(2) as u8,
        _ => 2 + rng.below(2) as u8,
    };
}

impl Rain {
    fn new(storm: bool) -> Rain {
        Rain {
            storm,
            layer: Layer::new(),
            drops: Vec::new(),
            splashes: Vec::new(),
            next_splash: 0,
            cols: 0,
            rows: 0,
            ground: 0,
            slanted: true,
            skyline: Vec::new(),
            cloud_rows: 0,
            cloud: Vec::new(),
            cloud_cells: Vec::new(),
            flash: 0.0,
            flash_q: 0,
            next_event: 0.0,
            bolt: Vec::new(),
            bolt_t: 99.0,
            cloud_cur: RowCursor::default(),
            pal: slot_defaults(if storm { STORM_SLOTS } else { NIGHT_SLOTS }),
            cc: RainCols::default(),
        }
    }

    /// Wylicza wszystkie kolory ze slotów.
    fn compute_colors(&mut self) {
        let p = self.pal;
        let (bg, rain) = (p[0], p[1]);
        let mut c = RainCols::default();
        for (z, k) in RAIN_K.iter().enumerate() {
            c.drops[z] = [mix(bg, rain, k[0]), mix(bg, rain, k[1])];
        }
        if self.storm {
            let (clouds, bolt, flash) = (p[2], p[3], p[4]);
            c.sky = shifted([(0.0, 0x0d1017), (0.5, 0x0a0d13), (1.0, 0x0c1017)], 0x0a0d13, bg);
            c.ground = shifted([(0.0, 0x0c1016), (1.0, 0x0e1219)], 0x0a0d13, bg);
            c.flash = flash;
            c.splash = [mix(bg, rain, 0.9), mix(bg, rain, 0.63), mix(bg, rain, 0.38)];
            c.puddle = mix(c.ground[1].1, rain, 0.16);
            c.cloud = [mix(bg, clouds, 0.4), clouds, mix(flash, bolt, 0.1), mix(flash, bolt, 0.4)];
            c.bolt = [bolt, mix(flash, bolt, 0.55), mix(flash, bolt, 0.6), mix(flash, bolt, 0.12)];
            c.puddle_lit = mix(flash, bolt, 0.15);
        } else {
            let (splash, ground, city, win) = (p[2], p[3], p[4], p[5]);
            c.sky = shifted([(0.0, 0x05080f), (0.7, 0x091020), (1.0, 0x0b1323)], 0x091020, bg);
            c.ground = shifted([(0.0, 0x0c1321), (1.0, 0x0f1828)], 0x0f1828, ground);
            c.flash = bg;
            c.splash = [splash, mix(bg, splash, 0.7), mix(bg, splash, 0.44)];
            c.puddle = mix(ground, rain, 0.25);
            c.puddle_lit = c.puddle;
            c.city = city;
            c.win = [win, mix(city, rain, 0.18)];
        }
        self.cc = c;
    }

    /// Nachylenie kropli (kolumny na wiersz); ujemne = wiatr w lewo.
    /// Przy ~0,7 znak '/' pasuje do kierunku ruchu, przy ~0 – '|'.
    fn slope(&self, t: f32) -> f32 {
        if self.storm {
            -(0.72 + 0.12 * (t * 0.09).sin() + 0.25 * (noise2(t * 0.4, 1.7, 3) - 0.5))
        } else {
            let w = 0.5 + 0.5 * (t * 0.045 + 2.2).sin() + 0.3 * (noise2(t * 0.2, 4.2, 5) - 0.5);
            -(0.05 + 0.65 * smoothstep(0.3, 0.7, w))
        }
    }

    /// Kolor tła w wierszu `y` przy poziomie błysku `q`.
    fn bg_color(&self, y: i32, q: u32) -> u32 {
        let fy = y as f32 / (self.rows - 1).max(1) as f32;
        let gy = (y - self.ground) as f32 / (self.rows - self.ground).max(1) as f32;
        let base = if y >= self.ground { gradient(&self.cc.ground, gy) } else { gradient(&self.cc.sky, fy) };
        if q == 0 {
            base
        } else {
            let k = q as f32 / FLASH_LV as f32 * if y >= self.ground { 0.25 } else { 0.55 * (1.0 - fy * 0.5) };
            mix(base, self.cc.flash, k)
        }
    }

    /// Czy w komórce ziemi leży kałuża (deterministycznie, z hasha).
    fn puddle(x: i32, y: i32) -> bool {
        let seg = x.div_euclid(11);
        let h = hash2(seg, y * 31 + 7);
        if h % 4 != 0 {
            return false;
        }
        let a = ((h >> 4) % 6) as i32;
        let len = 2 + ((h >> 9) % 6) as i32;
        let lx = x - seg * 11;
        lx >= a && lx < a + len
    }

    /// Rysuje całe tło (niebo, budynki, ziemia) przy poziomie błysku `q`.
    fn paint_bg(&mut self, g: &mut Grid, q: u32) {
        let puddle = mix(self.cc.puddle, self.cc.puddle_lit, q as f32 / FLASH_LV as f32 * 0.4);
        for y in 0..self.rows {
            let c = self.bg_color(y, q);
            for x in 0..self.cols {
                let top = self.skyline.get(x as usize).copied().unwrap_or(i32::MAX);
                let cell = if y >= self.ground && Self::puddle(x, y) {
                    Cell::new('_', puddle, c)
                } else if y >= top && y < self.ground {
                    // daleki budynek z kilkoma przygaszonymi oknami
                    let h = hash2(x, y * 3 + 1);
                    let win = x % 2 == 1 && (y - top) % 2 == 1 && h % 7 == 0;
                    let wc = if h % 5 == 0 { self.cc.win[0] } else { self.cc.win[1] };
                    let bc = if win { wc } else { self.cc.city };
                    Cell::new(' ', bc, bc)
                } else {
                    Cell::new(' ', c, c)
                };
                self.layer.bg[(y * self.cols + x) as usize] = cell;
            }
        }
        self.layer.repaint(g);
    }

    /// Przesuwa chmury (próbkowanie tekstury z interpolacją = płynne zmiany);
    /// odświeża `n` wierszy od `start` (modulo liczba wierszy chmur).
    fn update_clouds(&mut self, g: &mut Grid, t: f32, start: i32, n: i32) {
        let off = t * 0.7;
        let cr = self.cloud_rows as usize;
        let q = self.flash_q as usize;
        for k in 0..n.min(self.cloud_rows) {
            let y = ((start + k) % self.cloud_rows.max(1)) as usize;
            let row = &self.cloud[y * CLOUD_W..(y + 1) * CLOUD_W];
            let cells = &self.cloud_cells[(q * cr + y) * CL_LV..(q * cr + y + 1) * CL_LV];
            for x in 0..self.cols {
                let u = x as f32 * 0.9 + off;
                let fu = u.floor();
                let i0 = (fu as i64).rem_euclid(CLOUD_W as i64) as usize;
                let i1 = if i0 + 1 == CLOUD_W { 0 } else { i0 + 1 };
                let d = row[i0] + (row[i1] - row[i0]) * (u - fu);
                let l = ((d - 0.3) * (CL_LV as f32 / 0.55)).clamp(0.0, (CL_LV - 1) as f32) as usize;
                self.layer.set_bg(g, y * self.cols as usize + x as usize, cells[l]);
            }
        }
    }

    /// Przygotowuje komórki chmur dla każdego wiersza, gęstości i błysku.
    fn build_cloud_cells(&mut self) {
        self.cloud_cells.clear();
        let cr = self.cloud_rows;
        let cl = self.cc.cloud;
        for q in 0..=FLASH_LV {
            let k = q as f32 / FLASH_LV as f32 * 0.6;
            let (body, hi) = (mix(cl[0], cl[2], k), mix(cl[1], cl[3], k));
            for y in 0..cr {
                let sky = self.bg_color(y, q);
                for l in 0..CL_LV {
                    let v = l as f32 / (CL_LV - 1) as f32;
                    let cell = if l == 0 {
                        Cell::new(' ', sky, sky)
                    } else {
                        let bg = color::lerp(sky, body, v);
                        let fg = color::lerp(bg, hi, 0.35 + 0.4 * v);
                        let ch = match l {
                            1 => ' ',
                            2 | 3 => '░',
                            4 | 5 => '▒',
                            _ => '▓',
                        };
                        Cell::new(ch, fg, bg)
                    };
                    self.cloud_cells.push(cell);
                }
            }
        }
    }

    /// Generuje poszarpaną błyskawicę z odgałęzieniami.
    fn make_bolt(&mut self, rng: &mut Rng) {
        self.bolt.clear();
        let cap = self.bolt.capacity();
        let (cols, rows) = (self.cols, self.rows);
        let y0 = (self.cloud_rows - 2).max(0);
        let y1 = (self.ground + ((rows - self.ground) as f32 * rng.range(0.1, 0.7)) as i32).min(rows - 1);
        let mut x = rng.range(cols as f32 * 0.12, cols as f32 * 0.88) as i32;
        let drift = if rng.chance(0.5) { -1 } else { 1 };
        let dir_ch = |dx: i32| match dx {
            -1 => '/',
            1 => '\\',
            _ => '|',
        };
        let mut branches = 0;
        let mut y = y0;
        while y <= y1 && self.bolt.len() < cap {
            let dx = rng.pick(&[-1, 0, 1, drift, drift, drift]);
            self.bolt.push(BoltCell { x, y, ch: dir_ch(dx), main: true });
            if branches < 4 && y > y0 + 1 && y < y1 - 3 && rng.chance(0.13) {
                branches += 1;
                let dir = if dx != 0 { -dx } else { -drift };
                let len = 3 + rng.below((rows / 6).max(1) as usize) as i32;
                let (mut bx, mut by) = (x + dir, y + 1);
                for _ in 0..len {
                    if self.bolt.len() >= cap || by >= rows {
                        break;
                    }
                    let bdx = if rng.chance(0.7) { dir } else { 0 };
                    self.bolt.push(BoltCell { x: bx, y: by, ch: dir_ch(bdx), main: false });
                    bx += bdx;
                    by += 1;
                }
            }
            x += dx;
            y += 1;
        }
    }

    /// Zegar burzy: wygaszanie błysku i losowanie kolejnych wyładowań.
    fn events(&mut self, cx: &mut Ctx) {
        self.flash = (self.flash - cx.dt / 0.25).max(0.0);
        self.bolt_t += cx.dt;
        if cx.t >= self.next_event {
            self.next_event = cx.t + cx.rng.range(7.0, 16.0);
            if cx.rng.chance(0.7) {
                self.make_bolt(&mut cx.rng);
                self.bolt_t = 0.0;
                self.flash = 1.0;
            } else {
                // daleki błysk w chmurach, bez pioruna
                self.flash = 0.5;
            }
        }
    }
}

impl Effect for Rain {
    fn colors(&self) -> &'static [ColorSlot] {
        if self.storm {
            STORM_SLOTS
        } else {
            NIGHT_SLOTS
        }
    }

    fn set_colors(&mut self, colors: &[u32]) {
        set_slots(&mut self.pal, colors);
    }

    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (cols, rows) = (g.cols as i32, g.rows as i32);
        self.cols = cols;
        self.rows = rows;
        self.compute_colors();
        self.ground = rows - ((rows as f32 * 0.12).round() as i32).max(1);
        // nocny deszcz: sylwetki dalekich budynków nad ziemią
        self.skyline.clear();
        if !self.storm {
            while (self.skyline.len() as i32) < cols {
                let w = 3 + cx.rng.below(9);
                let r = cx.rng.f32();
                let h = (rows as f32 * (0.04 + 0.26 * r * r)).round() as i32;
                let top = if cx.rng.chance(0.15) { i32::MAX } else { self.ground - h.max(1) };
                for _ in 0..w {
                    self.skyline.push(top);
                }
                for _ in 0..cx.rng.below(3) {
                    self.skyline.push(i32::MAX);
                }
            }
        }
        self.layer.capture(g);
        self.flash = 0.0;
        self.flash_q = 0;
        self.paint_bg(g, 0);
        self.slanted = true;

        // chmury burzowe: zawijana tekstura szumu, gęstsza u góry
        self.cloud.clear();
        self.cloud_rows = 0;
        if self.storm {
            self.cloud_rows = ((rows as f32 * 0.3).round() as i32).min(self.ground - 1).max(0);
            let cr = self.cloud_rows.max(1) as f32;
            let seed = (cx.rng.next_u32() & 0xFFFF) as i32;
            let ys = 0.075 * 20.0 / cr.max(5.0);
            for y in 0..self.cloud_rows {
                let yf = (y as f32 + 0.5) / cr;
                for u in 0..CLOUD_W {
                    let k = u as f32 / CLOUD_W as f32;
                    let (fx, fy) = (u as f32 * 0.03, y as f32 * ys * 2.0);
                    let n = fbm(fx, fy, 4, seed) * (1.0 - k) + fbm(fx - CLOUD_W as f32 * 0.03, fy, 4, seed) * k;
                    let d = (n - 0.5) * 2.2 + 0.62 - 0.65 * yf * yf;
                    self.cloud.push(d);
                }
            }
            self.build_cloud_cells();
            self.update_clouds(g, cx.t, 0, self.cloud_rows);
            self.next_event = cx.t + 3.85;
        }
        self.bolt.clear();
        self.bolt.reserve(rows as usize * 3 + 32);
        self.bolt_t = 99.0;

        // krople: daleka warstwa najliczniejsza
        let n = ((cols * rows) as usize / if self.storm { 40 } else { 62 }).max(4);
        self.drops.clear();
        let slope = self.slope(cx.t);
        for i in 0..n {
            let r = i as f32 / n as f32;
            let z = if r < 0.45 {
                0
            } else if r < 0.8 {
                1
            } else {
                2
            };
            let mut d = Drop { z, ..Default::default() };
            respawn_drop(&mut d, &mut cx.rng, cols, rows, self.ground, slope, true);
            self.drops.push(d);
        }
        self.splashes.clear();
        self.splashes.resize(128, Splash::default());
        self.next_splash = 0;
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (dt, t) = (cx.dt, cx.t);
        if self.storm {
            self.events(cx);
        }
        let q = ((self.flash * FLASH_LV as f32).ceil() as u32).min(FLASH_LV);
        let full = q != self.flash_q;
        if full {
            self.flash_q = q;
            self.paint_bg(g, q);
        } else {
            self.layer.restore(g);
        }
        if self.storm {
            // chmury płyną wolno: ~10 przejść/s wystarczy (całość po błysku)
            let (start, n) = self.cloud_cur.advance(dt, 10.0, self.cloud_rows);
            if full {
                self.update_clouds(g, t, 0, self.cloud_rows);
            } else {
                self.update_clouds(g, t, start, n);
            }
        }

        // kierunek wiatru (z histerezą, żeby znak nie migał)
        let slope = self.slope(t);
        if self.slanted && slope.abs() < 0.3 {
            self.slanted = false;
        } else if !self.slanted && slope.abs() > 0.4 {
            self.slanted = true;
        }
        let ch = if !self.slanted {
            '|'
        } else if slope < 0.0 {
            '/'
        } else {
            '\\'
        };
        let (colors, sc, bc) = (self.cc.drops, self.cc.splash, self.cc.bolt);
        let speed = if self.storm { 1.3 } else { 1.0 };
        let (cols, rows, ground) = (self.cols, self.rows, self.ground);
        let (storm, bolt_t) = (self.storm, self.bolt_t);
        let Rain { layer, drops, splashes, next_splash, bolt, .. } = self;

        for d in drops.iter_mut() {
            let vy = RAIN_SPEED[d.z as usize] * speed;
            d.y += vy * dt;
            d.x += slope * vy * dt;
            if d.y >= d.land {
                let p = [0.0, 0.3, 0.6][d.z as usize];
                if cx.rng.chance(p) {
                    let sx = (d.x - slope * (d.y - d.land)).floor() as i32;
                    splashes[*next_splash] = Splash { x: sx, y: d.land as i32, age: 0.0, big: d.z == 2, on: true };
                    *next_splash = (*next_splash + 1) % splashes.len();
                }
                respawn_drop(d, &mut cx.rng, cols, rows, ground, slope, false);
                continue;
            }
            let [head, tail] = colors[d.z as usize];
            for k in 0..d.len as i32 {
                let x = (d.x - slope * k as f32).floor() as i32;
                let y = d.y.floor() as i32 - k;
                if let Some(i) = layer.idx(x, y) {
                    // krople chowają się za chmurami
                    if matches!(layer.bg[i].ch, '░' | '▒' | '▓') {
                        continue;
                    }
                    layer.put(g, x, y, ch, if k == 0 { head } else { tail });
                }
            }
        }

        // rozbryzgi: 'o' → '.' + '°' po bokach → rozchodzące się kropki
        for s in splashes.iter_mut().filter(|s| s.on) {
            s.age += dt;
            let dur = if s.big { 0.5 } else { 0.3 };
            let a = s.age / dur;
            if a >= 1.0 {
                s.on = false;
                continue;
            }
            if !s.big {
                layer.put(g, s.x, s.y, if a < 0.5 { 'o' } else { '.' }, if a < 0.5 { sc[1] } else { sc[2] });
            } else if a < 0.25 {
                layer.put(g, s.x, s.y, 'o', sc[0]);
            } else if a < 0.6 {
                layer.put(g, s.x, s.y, '.', sc[1]);
                layer.put(g, s.x - 1, s.y - 1, '°', sc[1]);
                layer.put(g, s.x + 1, s.y - 1, '°', sc[1]);
            } else {
                layer.put(g, s.x - 2, s.y, '.', sc[2]);
                layer.put(g, s.x + 2, s.y, '.', sc[2]);
            }
        }

        // piorun
        if storm && bolt_t < BOLT_T {
            let k = bolt_t / BOLT_T;
            let main = mix(bc[0], bc[1], k);
            let side = mix(bc[2], bc[3], k);
            for b in bolt.iter() {
                layer.put(g, b.x, b.y, b.ch, if b.main { main } else { side });
            }
        }
    }
}

// ===========================================================================
// Śnieżyca
// ===========================================================================

pub fn blizzard() -> Box<dyn Effect> {
    Box::new(Blizzard {
        layer: Layer::new(),
        flakes: Vec::new(),
        haze: Vec::new(),
        sky: Vec::new(),
        lv: Vec::new(),
        off: 0.0,
        cursor: 0,
        acc: 0.0,
        pal: slot_defaults(BLIZ_SLOTS),
        col: [0; 3],
        trail: [0; 3],
    })
}

const BLIZ_SLOTS: &[ColorSlot] = &[
    ColorSlot { id: "bg", name: "Background", default: 0x181d25 },
    ColorSlot { id: "flakes", name: "Flakes", default: 0xbcc6d4 },
    ColorSlot { id: "drifts", name: "Snowdrifts", default: 0x4e596c },
    ColorSlot { id: "haze", name: "Snow haze", default: 0x3a4250 },
];

const HAZE_W: usize = 128;
const HAZE_H: usize = 64;
/// Odświeżanie mgiełki (pełne przejścia na sekundę).
const HAZE_HZ: f32 = 6.0;

#[derive(Clone, Copy)]
struct Flake {
    x: f32,
    y: f32,
    z: u8,
    ch: char,
    ph: f32,
    sp: f32,
}

/// Jasność płatków (i smug) w warstwach względem tła.
const BLIZ_K: [f32; 3] = [0.33, 0.65, 1.0];
const BLIZ_TRAIL_K: [f32; 3] = [0.14, 0.3, 0.52];
const BLIZ_FALL: [f32; 3] = [2.4, 4.2, 6.6];
const BLIZ_WIND: [f32; 3] = [0.45, 0.72, 1.0];

struct Blizzard {
    layer: Layer,
    flakes: Vec<Flake>,
    /// Tekstura mgiełki unoszonego śniegu.
    haze: Vec<f32>,
    /// Kolor nieba w komórce (u32::MAX = zaspa, bez mgiełki).
    sky: Vec<u32>,
    lv: Vec<u8>,
    /// Przesunięcie mgiełki z wiatrem.
    off: f32,
    cursor: i32,
    acc: f32,
    pal: [u32; 4],
    /// Kolory płatków i smug w warstwach.
    col: [u32; 3],
    trail: [u32; 3],
}

impl Blizzard {
    /// Odświeża mgiełkę w wierszu y (zmienia tylko komórki, którym zmienił się poziom).
    fn haze_row(&mut self, g: &mut Grid, y: i32, t: f32) {
        let (cols, rows) = (self.layer.cols, self.layer.rows);
        let yf = y as f32 / rows.max(1) as f32;
        let k = 0.3 + 0.7 * yf;
        for x in 0..cols {
            let i = (y * cols + x) as usize;
            if self.sky[i] == u32::MAX {
                continue;
            }
            // smugi rozciągnięte w poziomie (wiatr)
            let v = tex_sample(&self.haze, HAZE_W, HAZE_H, (x as f32 - self.off) * 0.11, y as f32 * 0.55 + t * 0.15);
            let l = (smoothstep(0.45, 0.7, v) * k * 3.0).round() as u8;
            if self.lv[i] != l {
                self.lv[i] = l;
                let c = mix(self.sky[i], self.pal[3], l as f32 / 3.0 * 0.4);
                self.layer.set_bg(g, i, Cell::new(' ', c, c));
            }
        }
    }
}

fn bliz_char(z: u8, rng: &mut Rng) -> char {
    match z {
        0 => rng.pick(&['·', '·', '.']),
        1 => rng.pick(&['*', '·', '•', '+']),
        _ => rng.pick(&['*', '*', '•']),
    }
}

/// Znak częściowo wypełnionej komórki (1..7 ósmych od dołu).
fn part_block(eighths: i32) -> char {
    match eighths {
        1 => '▁',
        2 => '▂',
        3 => '▃',
        _ => '▄',
    }
}

impl Effect for Blizzard {
    fn colors(&self) -> &'static [ColorSlot] {
        BLIZ_SLOTS
    }

    fn set_colors(&mut self, colors: &[u32]) {
        set_slots(&mut self.pal, colors);
    }

    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (cols, rows) = (g.cols as i32, g.rows as i32);
        let [bg, flakes, drifts, _] = self.pal;
        for z in 0..3 {
            self.col[z] = mix(bg, flakes, BLIZ_K[z]);
            self.trail[z] = mix(bg, flakes, BLIZ_TRAIL_K[z]);
        }
        // szare, "zasypane" niebo – jaśniej przy ziemi, gdzie wiatr unosi śnieg
        paint_vgrad(g, &shifted([(0.0, 0x10141b), (0.6, 0x181d25), (1.0, 0x222831)], 0x181d25, bg));
        self.sky.clear();
        self.sky.extend(g.cells.iter().map(|c| c.bg));
        // zaspy na dole (pełne komórki + ułamkowe bloki na wierzchu)
        let seed = (cx.rng.next_u32() & 0xFFFF) as i32;
        let (top, deep) = (drifts, mix(bg, drifts, 0.4));
        for x in 0..cols {
            let n = smoothstep(0.25, 0.75, fbm(x as f32 * 0.04, 0.5, 3, seed));
            let h = rows as f32 * (0.025 + 0.06 * n) + 0.4;
            let l = (h * 8.0).round() as i32;
            let (full, part) = (l / 8, l % 8);
            for k in 0..full.min(rows) {
                let c = color::lerp(top, deep, (full - 1 - k) as f32 / 4.0);
                g.set(x, rows - 1 - k, Cell::new(' ', c, c));
                self.sky[((rows - 1 - k) * cols + x) as usize] = u32::MAX;
            }
            if part > 0 && full < rows {
                let bg = g.get(x as usize, (rows - 1 - full) as usize).bg;
                g.set(x, rows - 1 - full, Cell::new(part_block(part), top, bg));
                self.sky[((rows - 1 - full) * cols + x) as usize] = u32::MAX;
            }
        }
        self.layer.capture(g);
        self.lv.clear();
        self.lv.resize(g.cells.len(), 0);
        self.haze = noise_tex(HAZE_W, HAZE_H, 8, 4, 4, &mut cx.rng);
        self.off = 0.0;
        self.cursor = 0;
        self.acc = 0.0;
        let n = ((cols * rows) as usize / 36).max(6);
        self.flakes.clear();
        for i in 0..n {
            let r = i as f32 / n as f32;
            let z = if r < 0.55 {
                0
            } else if r < 0.84 {
                1
            } else {
                2
            };
            let ch = bliz_char(z, &mut cx.rng);
            self.flakes.push(Flake {
                x: cx.rng.range(0.0, cols as f32),
                y: cx.rng.range(0.0, rows as f32),
                z,
                ch,
                ph: cx.rng.range(0.0, 6.3),
                sp: cx.rng.range(0.8, 1.2),
            });
        }
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (dt, t) = (cx.dt, cx.t);
        self.layer.restore(g);
        let (cols, rows) = (self.layer.cols as f32, self.layer.rows as f32);
        // porywy: wolna zmiana siły wiatru + szum
        let gust = (19.0 + 8.0 * (t * 0.11).sin() + 30.0 * (noise2(t * 0.22, 7.1, 11) - 0.5)).clamp(8.0, 40.0);
        // mgiełka śniegu płynie z wiatrem, odświeżana po kilka wierszy na klatkę
        self.off += gust * 0.12 * dt;
        let rws = self.layer.rows;
        self.acc += dt * HAZE_HZ * rws as f32;
        let n = (self.acc.floor() as i32).min(rws);
        self.acc -= n as f32;
        for _ in 0..n {
            let y = self.cursor % rws.max(1);
            self.haze_row(g, y, t);
            self.cursor = (y + 1) % rws.max(1);
        }
        for f in self.flakes.iter_mut() {
            let z = f.z as usize;
            let local = 0.7 + 0.6 * noise2(f.x * 0.025 - t * 0.6, f.y * 0.07, 13);
            let vx = gust * local * BLIZ_WIND[z] * f.sp + 1.6 * (t * 1.3 + f.ph).sin();
            let vy = BLIZ_FALL[z] * f.sp + 1.2 * (t * 2.1 + f.ph * 1.7).sin();
            f.x = (f.x + vx * dt).rem_euclid(cols.max(1.0));
            f.y += vy * dt;
            if f.y >= rows {
                f.y -= rows + cx.rng.range(0.0, 3.0);
                f.x = cx.rng.range(0.0, cols);
            }
            let (x, y) = (f.x.floor() as i32, f.y.floor() as i32);
            // smuga za płatkiem przy silnym porywie
            let ax = vx.abs();
            let trail = if z == 2 && ax > 11.0 {
                1 + (ax > 26.0) as i32
            } else if z == 1 && ax > 22.0 {
                1
            } else {
                0
            };
            if trail > 0 {
                let (sx, k) = (vx.signum() as i32, vy / ax.max(0.1));
                let ch = if k * ASPECT < 0.8 {
                    '-'
                } else if vx > 0.0 {
                    '\\'
                } else {
                    '/'
                };
                for j in 1..=trail {
                    let ty = (f.y - k * j as f32).floor() as i32;
                    self.layer.put(g, x - sx * j, ty, ch, self.trail[z]);
                }
            }
            self.layer.put(g, x, y, f.ch, self.col[z]);
        }
    }
}

// ===========================================================================
// Zimowa cisza
// ===========================================================================

pub fn winter_calm() -> Box<dyn Effect> {
    Box::new(WinterCalm {
        layer: Layer::new(),
        base: Vec::new(),
        flakes: Vec::new(),
        h: Vec::new(),
        hmax: Vec::new(),
        lvl: Vec::new(),
        stars: Vec::new(),
        pal: slot_defaults(WC_SLOTS),
        col: [0; 3],
        snow: [0; 2],
    })
}

const WC_SLOTS: &[ColorSlot] = &[
    ColorSlot { id: "bg", name: "Background", default: 0x0a1120 },
    ColorSlot { id: "snow", name: "Snow", default: 0x8c9bb2 },
    ColorSlot { id: "flakes", name: "Flakes", default: 0xc2cede },
    ColorSlot { id: "trees", name: "Spruces", default: 0x050a12 },
    ColorSlot { id: "stars", name: "Stars", default: 0x696f80 },
];
/// Jasność płatków w warstwach względem tła.
const WC_K: [f32; 3] = [0.39, 0.7, 1.0];
const WC_FALL: [f32; 3] = [1.0, 1.6, 2.4];
const WC_ADD: [f32; 3] = [0.04, 0.08, 0.14];

struct WinterCalm {
    layer: Layer,
    /// Scena bez śniegu (do odtwarzania tła pod zaspą).
    base: Vec<Cell>,
    flakes: Vec<Flake>,
    /// Wysokość śniegu w kolumnie (w wierszach) i jej limit.
    h: Vec<f32>,
    hmax: Vec<f32>,
    /// Narysowany poziom śniegu (1/8 wiersza).
    lvl: Vec<i32>,
    stars: Vec<Star>,
    pal: [u32; 5],
    /// Płatki w warstwach; śnieg: [wierzch, głębia].
    col: [u32; 3],
    snow: [u32; 2],
}

/// Sylwetka świerka kolorem tła; brzegi wygładzone półblokami ▐ ▌.
pub(super) fn spruce(g: &mut Grid, cx: f32, base_y: i32, h: i32, col: u32) {
    let trunk = (h / 9).max(1);
    for y in base_y - trunk + 1..=base_y {
        g.set(cx.floor() as i32, y, Cell::new(' ', col, col));
    }
    let crown = h - trunk;
    if crown <= 0 {
        return;
    }
    let tiers = (crown / 4).clamp(2, 6) as f32;
    for r in 0..crown {
        let y = base_y - trunk - (crown - 1 - r);
        let p = (r as f32 + 0.5) / crown as f32;
        let tf = (p * tiers).fract();
        let w = 0.35 + p * crown as f32 * 0.5 * (0.5 + 0.5 * tf);
        let (l, rr) = (cx - w, cx + w);
        for x in l.floor() as i32..=rr.floor() as i32 {
            let cov = (rr.min(x as f32 + 1.0) - l.max(x as f32)).clamp(0.0, 1.0);
            if cov >= 0.75 {
                g.set(x, y, Cell::new(' ', col, col));
            } else if cov >= 0.3 && x >= 0 && y >= 0 && (x as usize) < g.cols && (y as usize) < g.rows {
                let bg = g.get(x as usize, y as usize).bg;
                let ch = if (x as f32) < cx { '▐' } else { '▌' };
                g.set(x, y, Cell::new(ch, col, bg));
            }
        }
    }
}

impl WinterCalm {
    /// Rysuje śnieg w kolumnie `x`, jeśli zmienił się jego poziom.
    fn draw_col(&mut self, g: &mut Grid, x: i32) {
        let rows = self.layer.rows;
        let xi = x as usize;
        let l = (self.h[xi] * 8.0).round() as i32;
        let old = self.lvl[xi];
        if l == old {
            return;
        }
        self.lvl[xi] = l;
        let (full, part) = (l / 8, l % 8);
        let top = full.max(if old < 0 { rows } else { old / 8 }) + 1;
        for k in 0..=top.min(rows - 1) {
            let y = rows - 1 - k;
            let i = (y * self.layer.cols + x) as usize;
            let c = if k < full {
                let depth = (full - 1 - k) as f32;
                let c = mix(self.snow[0], self.snow[1], (depth / 6.0).min(1.0));
                Cell::new(' ', c, c)
            } else if k == full && part > 0 {
                Cell::new(part_block(part), self.snow[0], self.base[i].bg)
            } else {
                self.base[i]
            };
            self.layer.set_bg(g, i, c);
        }
    }
}

impl Effect for WinterCalm {
    fn colors(&self) -> &'static [ColorSlot] {
        WC_SLOTS
    }

    fn set_colors(&mut self, colors: &[u32]) {
        set_slots(&mut self.pal, colors);
    }

    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (cols, rows) = (g.cols as i32, g.rows as i32);
        let [bg, snow, flakes, trees, star_c] = self.pal;
        for z in 0..3 {
            self.col[z] = mix(bg, flakes, WC_K[z]);
        }
        self.snow = [snow, mix(bg, snow, 0.48)];
        paint_vgrad(g, &shifted([(0.0, 0x04070e), (0.6, 0x0a1120), (1.0, 0x0f192a)], 0x0a1120, bg));
        let mut stars = std::mem::take(&mut self.stars);
        make_stars(g, &mut cx.rng, (cols * rows / 150) as usize, rows * 3 / 5, star_c, &mut stars);
        // świerki: dalsze (jaśniejsze, niższe), potem bliższe
        for pass in 0..2 {
            let nt = if pass == 0 { (cols / 10).clamp(1, 40) } else { (cols / 15).clamp(1, 30) };
            for i in 0..nt {
                if cx.rng.chance(0.3) {
                    continue;
                }
                let x = (i as f32 + cx.rng.range(0.1, 0.9)) * cols as f32 / nt as f32;
                let (h, col) =
                    if pass == 0 { (rows as f32 * cx.rng.range(0.12, 0.26), mix(trees, bg, 0.75)) } else { (rows as f32 * cx.rng.range(0.22, 0.42), trees) };
                spruce(g, x.floor() + 0.5, rows - 1, h as i32, col);
            }
        }
        self.base.clear();
        self.base.extend_from_slice(&g.cells);
        self.layer.capture(g);
        self.stars = stars;
        // zaspy: nierówny limit wysokości z szumu
        let seed = (cx.rng.next_u32() & 0xFFFF) as i32;
        self.h.clear();
        self.hmax.clear();
        self.lvl.clear();
        for x in 0..cols {
            let n = smoothstep(0.15, 0.85, fbm(x as f32 * 0.05, 0.5, 4, seed));
            let m = rows as f32 * (0.04 + 0.12 * n) + 0.5;
            self.hmax.push(m);
            self.h.push(m * 0.6);
            self.lvl.push(-1);
        }
        for x in 0..cols {
            self.draw_col(g, x);
        }
        let n = ((cols * rows) as usize / 160).max(5);
        self.flakes.clear();
        for i in 0..n {
            let r = i as f32 / n as f32;
            let z = if r < 0.4 {
                0
            } else if r < 0.75 {
                1
            } else {
                2
            };
            let ch = match z {
                0 => '·',
                1 => cx.rng.pick(&['•', '+', '·']),
                _ => cx.rng.pick(&['*', '*', '+']),
            };
            self.flakes.push(Flake {
                x: cx.rng.range(0.0, cols as f32),
                y: cx.rng.range(-2.0, rows as f32),
                z,
                ch,
                ph: cx.rng.range(0.0, 6.3),
                sp: cx.rng.range(0.8, 1.2),
            });
        }
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (dt, t) = (cx.dt, cx.t);
        self.layer.restore(g);
        twinkle(&mut self.stars, &mut self.layer, g, t);
        let (cols, rows) = (self.layer.cols, self.layer.rows);
        let breeze = 0.25 + 0.35 * (t * 0.031).sin();
        for fi in 0..self.flakes.len() {
            let mut f = self.flakes[fi];
            let z = f.z as usize;
            f.y += WC_FALL[z] * f.sp * dt;
            f.x += (breeze + 0.55 * (t * 0.6 * f.sp + f.ph).sin()) * [0.5, 0.8, 1.0][z] * dt;
            f.x = f.x.rem_euclid(cols.max(1) as f32);
            let col = (f.x.floor() as i32).clamp(0, cols - 1);
            let surface = rows as f32 - self.h[col as usize];
            if f.y >= surface - 0.4 {
                // płatek ląduje: zaspa rośnie powoli, do limitu
                let c = col as usize;
                if self.h[c] < self.hmax[c] {
                    self.h[c] += WC_ADD[z];
                    // osypywanie się na sąsiednie kolumny
                    for n in [col - 1, col + 1] {
                        if n >= 0 && n < cols && self.h[c] - self.h[n as usize] > 1.3 {
                            let m = (self.h[c] - self.h[n as usize] - 1.3) * 0.5;
                            self.h[c] -= m;
                            self.h[n as usize] += m;
                            self.draw_col(g, n);
                        }
                    }
                    self.draw_col(g, col);
                }
                f.y = -cx.rng.range(0.0, 3.0);
                f.x = cx.rng.range(0.0, cols as f32);
            } else {
                self.layer.put(g, f.x.floor() as i32, f.y.floor() as i32, f.ch, self.col[z]);
            }
            self.flakes[fi] = f;
        }
    }
}

// ===========================================================================
// Ocean
// ===========================================================================

pub fn ocean() -> Box<dyn Effect> {
    Box::new(Ocean {
        layer: Layer::new(),
        hz: 0,
        mx: 0.0,
        wave: Vec::new(),
        rowp: Vec::new(),
        stars: Vec::new(),
        pal: slot_defaults(OCEAN_SLOTS),
        glint_bg: 0,
        cur: RowCursor::default(),
    })
}

const OCEAN_SLOTS: &[ColorSlot] = &[
    ColorSlot { id: "bg", name: "Background", default: 0x080d1a },
    ColorSlot { id: "water", name: "Water", default: 0x0c1426 },
    ColorSlot { id: "waves", name: "Waves", default: 0x37588a },
    ColorSlot { id: "foam", name: "Foam", default: 0x8094b2 },
    ColorSlot { id: "moon", name: "Moon", default: 0xd8d4c2 },
    ColorSlot { id: "stars", name: "Stars", default: 0xa1aac3 },
];

/// Parametry wiersza wody.
#[derive(Clone, Copy)]
struct WaterRow {
    w1: f32,
    w2: f32,
    ph: f32,
    /// Tło wiersza dla kolejnych poziomów fali (grzbiety nieco jaśniejsze).
    bg: [u32; 4],
    /// Półszerokość pasa odbicia księżyca (kolumny).
    hw: f32,
    fg: [u32; 4],
    gfg: [u32; 4],
}

struct Ocean {
    layer: Layer,
    /// Pierwszy wiersz wody (horyzont).
    hz: i32,
    /// Kolumna środka księżyca (i jego odbicia).
    mx: f32,
    /// sin/cos fazy przestrzennej dwóch fal dla każdej komórki wody.
    wave: Vec<[f32; 4]>,
    rowp: Vec<WaterRow>,
    stars: Vec<Star>,
    pal: [u32; 6],
    /// Tło pasa odbicia księżyca.
    glint_bg: u32,
    cur: RowCursor,
}

/// Odświeżanie fal (pełne przejścia na sekundę).
const WAVE_HZ: f32 = 15.0;

const WAVE_CH: [char; 4] = [' ', '-', '~', '≈'];

impl Effect for Ocean {
    fn colors(&self) -> &'static [ColorSlot] {
        OCEAN_SLOTS
    }

    fn set_colors(&mut self, colors: &[u32]) {
        set_slots(&mut self.pal, colors);
    }

    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (cols, rows) = (g.cols as i32, g.rows as i32);
        let [sky, water, waves, foam, moon, star_c] = self.pal;
        let front = color::scale(water, 0.4);
        self.glint_bg = mix(water, moon, 0.06);
        let hz = ((rows as f32 * 0.42).round() as i32).min(rows - 1).max(0);
        self.hz = hz;
        // niebo
        let den = (hz.max(2) - 1) as f32;
        for y in 0..hz {
            let c = gradient(&shifted([(0.0, 0x03050b), (0.7, 0x080d1a), (1.0, 0x0e1526)], 0x080d1a, sky), y as f32 / den);
            for x in 0..cols {
                g.set(x, y, Cell::new(' ', c, c));
            }
        }
        // księżyc z poświatą; brzegi wygładzone przez podpróbkowanie
        let mx = cols as f32 * 0.7;
        let my = (hz as f32 * 0.4).max(1.0);
        let r = (rows as f32 * 0.12).max(1.5); // promień w szerokościach komórki
        self.mx = mx;
        let seed = (cx.rng.next_u32() & 0xFFFF) as i32;
        for y in 0..hz {
            for x in 0..cols {
                let dx = x as f32 + 0.5 - mx;
                let dy = (y as f32 + 0.5 - my) * ASPECT;
                let d = (dx * dx + dy * dy).sqrt();
                let i = (y * cols + x) as usize;
                if d < r * 4.0 {
                    let k = (1.0 - d / (r * 4.0)).powi(2) * 0.6;
                    let bg = mix(g.cells[i].bg, mix(sky, moon, 0.1), k);
                    g.cells[i] = Cell::new(' ', bg, bg);
                }
                if d < r + 1.5 {
                    let mut cov = 0;
                    for sy in 0..4 {
                        for sx in 0..4 {
                            let px = x as f32 + (sx as f32 + 0.5) / 4.0 - mx;
                            let py = (y as f32 + (sy as f32 + 0.5) / 4.0 - my) * ASPECT;
                            if px * px + py * py < r * r {
                                cov += 1;
                            }
                        }
                    }
                    if cov > 1 {
                        let ch = match cov {
                            2..=5 => '░',
                            6..=9 => '▒',
                            10..=13 => '▓',
                            _ => '█',
                        };
                        // pociemnienie brzegu + łagodne "morza" na tarczy
                        let limb = (1.0 - (d / r).min(1.0).powi(2)).sqrt();
                        let maria = smoothstep(0.4, 0.65, fbm(x as f32 * 0.22, y as f32 * 0.44, 3, seed));
                        let shade = (0.8 + 0.2 * limb) * (1.0 - 0.13 * maria);
                        let bg = g.cells[i].bg;
                        g.cells[i] = Cell::new(ch, color::scale(moon, shade), bg);
                    }
                }
            }
        }
        // woda: parametry wierszy (perspektywa: dalej = drobniejsze i wolniejsze fale)
        let wr = (rows - hz).max(0);
        self.rowp.clear();
        self.wave.clear();
        for ry in 0..wr {
            let d = (ry as f32 + 0.5) / wr.max(1) as f32;
            let k1 = 0.2 / (0.08 + 0.92 * d);
            let k2 = k1 * 1.6;
            let p1 = cx.rng.range(0.0, 6.3);
            let p2 = cx.rng.range(0.0, 6.3);
            let bg = mix(water, front, d.powf(0.7));
            let near = d.powf(0.8);
            let far_wave = mix(water, waves, 0.4);
            let fg = [bg, mix(mix(water, waves, 0.28), mix(front, waves, 0.65), near), mix(far_wave, waves, near), mix(mix(far_wave, foam, 0.15), foam, near)];
            let gfg = [
                bg,
                mix(mix(water, moon, 0.22), mix(front, moon, 0.5), near),
                mix(mix(water, moon, 0.38), mix(front, moon, 0.77), near),
                mix(mix(water, moon, 0.6), moon, near),
            ];
            self.rowp.push(WaterRow {
                w1: 0.55 + 0.2 * d,
                w2: -0.42,
                ph: cx.rng.range(0.0, 6.3),
                bg: [
                    bg,
                    mix(bg, mix(water, waves, 0.2), 0.25 * near),
                    mix(bg, mix(water, waves, 0.2), 0.45 * near),
                    mix(bg, mix(water, waves, 0.33), 0.6 * near),
                ],
                hw: 1.0 + d * r * 1.8 + cx.rng.range(0.0, 1.0 + d * 2.5),
                fg,
                gfg,
            });
            for x in 0..cols {
                let (s1, c1) = (k1 * x as f32 + p1).sin_cos();
                let (s2, c2) = (k2 * x as f32 + p2).sin_cos();
                self.wave.push([s1, c1, s2, c2]);
            }
            for x in 0..cols {
                g.set(x, hz + ry, Cell::new(' ', bg, bg));
            }
        }
        self.layer.capture(g);
        let mut stars = std::mem::take(&mut self.stars);
        make_stars(g, &mut cx.rng, (cols * hz / 70).max(0) as usize, hz - 1, star_c, &mut stars);
        // bez gwiazd w poświacie księżyca
        stars.retain(|s| {
            let (x, y) = ((s.i as i32 % cols) as f32 + 0.5 - mx, ((s.i as i32 / cols) as f32 + 0.5 - my) * ASPECT);
            (x * x + y * y).sqrt() > r * 2.5
        });
        self.stars = stars;
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let t = cx.t;
        twinkle(&mut self.stars, &mut self.layer, g, t);
        let cols = self.layer.cols;
        let wr = self.rowp.len() as i32;
        let (start, n) = self.cur.advance(cx.dt, WAVE_HZ, wr);
        for k in 0..n {
            let ry = ((start + k) % wr) as usize;
            let rp = &self.rowp[ry];
            let (s1t, c1t) = (rp.w1 * t).sin_cos();
            let (s2t, c2t) = (rp.w2 * t).sin_cos();
            // pasy fali przesuwające się ku patrzącemu
            let amp = 0.78 + 0.22 * (t * 0.35 - ry as f32 * 0.45 + rp.ph).sin();
            let y = self.hz + ry as i32;
            let row0 = ry * cols as usize;
            let (gx0, gx1) = ((self.mx - rp.hw).floor() as i32, (self.mx + rp.hw).ceil() as i32);
            for x in 0..cols {
                let w = self.wave[row0 + x as usize];
                let h = 0.5 + amp * (0.31 * (w[0] * c1t + w[1] * s1t) + 0.19 * (w[2] * c2t + w[3] * s2t));
                // odbicie księżyca: niższe progi i złote kolory bliżej środka pasa
                let gk = if x >= gx0 && x <= gx1 { (1.0 - (x as f32 + 0.5 - self.mx).abs() / rp.hw).max(0.0) } else { 0.0 };
                let s = 0.26 * gk;
                let l = if h < 0.6 - s {
                    0
                } else if h < 0.73 - s {
                    1
                } else if h < 0.86 - s {
                    2
                } else {
                    3
                };
                let cell = if gk > 0.12 {
                    let bg = mix(rp.bg[l], self.glint_bg, quant(gk, 3) * 0.35);
                    Cell::new(WAVE_CH[l], if l == 0 { bg } else { rp.gfg[l] }, bg)
                } else {
                    Cell::new(WAVE_CH[l], rp.fg[l], rp.bg[l])
                };
                self.layer.set_bg(g, (y * cols + x) as usize, cell);
            }
        }
    }
}

// ===========================================================================
// Ognisko
// ===========================================================================

pub fn campfire() -> Box<dyn Effect> {
    Box::new(Campfire {
        layer: Layer::new(),
        fire: Vec::new(),
        glow: Vec::new(),
        fw: 0,
        fh: 0,
        fx0: 0,
        fy0: 0,
        center: 0.0,
        half: 1.0,
        cool: Vec::new(),
        acc: 0.0,
        sparks: Vec::new(),
        spark_acc: 0.0,
        embers: Vec::new(),
        pal: [Cell::new(' ', 0, 0); FIRE_LV],
        slots: slot_defaults(FIRE_SLOTS),
        ember: [0; 2],
        spark: [0; 2],
    })
}

const FIRE_SLOTS: &[ColorSlot] = &[
    ColorSlot { id: "bg", name: "Background", default: 0x040303 },
    ColorSlot { id: "flame", name: "Flame", default: 0xe68a20 },
    ColorSlot { id: "core", name: "Fire core", default: 0xfcecb4 },
    ColorSlot { id: "embers", name: "Embers", default: 0xc4460a },
    ColorSlot { id: "sparks", name: "Sparks", default: 0xffd27a },
    ColorSlot { id: "logs", name: "Logs", default: 0x4c2e18 },
];

/// Liczba poziomów palety ognia.
const FIRE_LV: usize = 25;
/// Maksymalna intensywność (stałoprzecinkowo: poziom × 16).
const FIRE_MAX: u16 = ((FIRE_LV - 1) * 16) as u16;
/// Częstotliwość kroków symulacji ognia (Hz) – niezależna od FPS.
const FIRE_HZ: f32 = 14.0;
/// Znaki według intensywności (od chłodnych czubków do żaru).
const FIRE_CH: [char; FIRE_LV] = [' ', ' ', '.', '.', ':', ':', '^', '^', '*', '*', '*', '%', '%', '#', '#', '#', '▒', '▒', '▒', '▓', '▓', '▓', '█', '█', '█'];

#[derive(Clone, Copy, Default)]
struct Spark {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    age: f32,
    life: f32,
    ph: f32,
    on: bool,
}

struct Campfire {
    layer: Layer,
    /// Intensywności ognia fw×fh (ostatni wiersz = źródło, ukryte za polanami).
    fire: Vec<u16>,
    /// Kolor tła sceny (poświata) pod obszarem ognia.
    glow: Vec<u32>,
    fw: i32,
    fh: i32,
    fx0: i32,
    fy0: i32,
    center: f32,
    half: f32,
    /// Zakres losowego wygaszania na wiersz, per kolumna (boki stygną szybciej).
    cool: Vec<u32>,
    acc: f32,
    sparks: Vec<Spark>,
    spark_acc: f32,
    /// Żarzące się miejsca na polanach (x, y, faza).
    embers: Vec<(i32, i32, f32)>,
    pal: [Cell; FIRE_LV],
    /// Kolory slotów; żar na polanach i iskry: [od, do].
    slots: [u32; 6],
    ember: [u32; 2],
    spark: [u32; 2],
}

impl Campfire {
    /// Jeden krok algorytmu "doom fire" (symetryczny rozrzut na boki).
    fn tick(&mut self, rng: &mut Rng, t: f32) {
        let (fw, fh) = (self.fw, self.fh);
        if fw <= 0 || fh < 2 {
            return;
        }
        let src = ((fh - 1) * fw) as usize;
        for x in 0..fw {
            let dx = (x as f32 + self.fx0 as f32 + 0.5 - self.center) / self.half;
            let base = (1.0 - dx * dx).max(0.0).sqrt();
            // płomienie w "językach": szum wzdłuż podstawy zmienny w czasie
            let flick = 0.5 + 0.5 * noise2(x as f32 * 0.2, t * 1.6, 17);
            let v = FIRE_MAX as f32 * base.powf(0.6) * flick * rng.range(0.85, 1.0);
            self.fire[src + x as usize] = v as u16;
        }
        for y in 1..fh {
            for x in 0..fw {
                let s = (y * fw + x) as usize;
                let v = self.fire[s];
                let r = rng.next_u32();
                let nx = (x + [-1, 0, 0, 1][(r & 3) as usize]).clamp(0, fw - 1);
                let dec = ((r >> 2) % self.cool[x as usize]) as u16;
                self.fire[((y - 1) * fw + nx) as usize] = v.saturating_sub(dec);
            }
        }
    }
}

impl Effect for Campfire {
    fn colors(&self) -> &'static [ColorSlot] {
        FIRE_SLOTS
    }

    fn set_colors(&mut self, colors: &[u32]) {
        set_slots(&mut self.slots, colors);
    }

    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (cols, rows) = (g.cols as i32, g.rows as i32);
        let [bg, flame, core, embers, sparks, logs] = self.slots;
        let glow_c = mix(bg, embers, 0.1);
        self.ember = [mix(bg, embers, 0.55), mix(embers, flame, 0.6)];
        self.spark = [sparks, mix(bg, embers, 0.43)];
        let log_rows = if rows >= 8 { 2 } else { 1 };
        let fh = ((rows as f32 * 0.45).round() as i32).min(rows - log_rows).max(1) + 1;
        let base_w = (fh as f32 * 1.7).max(3.0).min(cols as f32 * 0.8);
        let fw = (base_w as i32 + 2 * fh + 4).min(cols).max(1);
        self.fh = fh;
        self.fw = fw;
        self.center = cols as f32 * 0.5;
        self.half = base_w * 0.5;
        self.fx0 = ((cols - fw) / 2).max(0);
        // wiersz ekranu odpowiadający wierszowi 0 bufora (źródło chowa się za polanami)
        self.fy0 = rows - log_rows - (fh - 1);
        // wygaszanie: w środku płomień sięga ~90% wysokości, na bokach dużo niżej
        let decay = FIRE_MAX as f32 * 0.8 / (0.9 * (fh - 1).max(1) as f32);
        self.cool.clear();
        for x in 0..fw {
            let dx = ((x + self.fx0) as f32 + 0.5 - self.center) / self.half;
            self.cool.push(((decay * (1.0 + 1.6 * dx * dx)) as u32).max(1) * 2 + 1);
        }
        // pierwsza klatka od razu robi krok i rysuje ogień
        self.acc = 1.0 / FIRE_HZ;
        self.fire.clear();
        self.fire.resize((fw * fh) as usize, 0);

        // tło: ciemność z ciepłą poświatą wokół ogniska
        let (gx, gy) = (self.center, (rows - log_rows) as f32 - fh as f32 * 0.3);
        let rad = fh as f32 * 2.2 + 4.0;
        for y in 0..rows {
            for x in 0..cols {
                let dx = x as f32 + 0.5 - gx;
                let dy = (y as f32 + 0.5 - gy) * ASPECT;
                let k = (1.0 - (dx * dx + dy * dy).sqrt() / rad).max(0.0);
                let c = mix(bg, glow_c, k * k);
                g.set(x, y, Cell::new(' ', c, c));
            }
        }
        self.glow.clear();
        for y in 0..fh {
            for x in 0..fw {
                let (sx, sy) = (self.fx0 + x, self.fy0 + y);
                let c = if sx < cols && sy >= 0 && sy < rows { g.get(sx as usize, sy as usize).bg } else { 0 };
                self.glow.push(c);
            }
        }

        // polana: dwie kłody (kora ▓, jaśniejsze ścięte końce) + kamienie
        let cxi = self.center as i32;
        let wlog = (base_w * 0.5) as i32;
        self.embers.clear();
        for (row, w) in [(rows - 1, wlog + 2), (rows - 2, wlog)].into_iter().take(log_rows as usize) {
            for x in cxi - w..=cxi + w {
                let end = x == cxi - w || x == cxi + w;
                let h = hash2(x, row);
                let c = if end {
                    Cell::new('█', color::scale(logs, 1.4), color::scale(logs, 0.76))
                } else {
                    // kora: podwójne linie (słoje) na brązowym drewnie
                    Cell::new('═', if h % 3 == 0 { color::scale(logs, 1.25) } else { logs }, color::scale(logs, 0.6))
                };
                g.set(x, row, c);
                if !end && row == rows - log_rows && cx.rng.chance(0.3) {
                    self.embers.push((x, row, cx.rng.range(0.0, 6.3)));
                }
            }
        }
        for side in [-1i32, 1] {
            let x0 = cxi + side * (wlog + 4);
            for k in 0..3 {
                let x = x0 + side * k * 2;
                let bg = g.get(x.clamp(0, cols - 1) as usize, (rows - 1) as usize).bg;
                g.set(x, rows - 1, Cell::new(if k == 1 { 'O' } else { 'o' }, mix(grey(logs), logs, 0.3), bg));
            }
        }
        // kilka przygaszonych gwiazd nad ogniskiem
        for _ in 0..(cols * rows / 260) {
            let (x, y) = (cx.rng.below(cols as usize) as i32, cx.rng.below((rows / 2).max(1) as usize) as i32);
            let cbg = g.get(x as usize, y as usize).bg;
            if cbg == bg {
                let star = mix(bg, grey(core), cx.rng.pick(&[0.2, 0.26, 0.16]));
                g.set(x, y, Cell::new(cx.rng.pick(&['.', '·', '·', '+']), star, bg));
            }
        }
        self.layer.capture(g);

        // paleta: czerń → czerwień → pomarańcz → żółć → biel (stonowana)
        let stops =
            [(0.0, bg), (0.12, mix(bg, embers, 0.2)), (0.3, mix(bg, embers, 0.6)), (0.48, embers), (0.64, flame), (0.8, mix(flame, core, 0.45)), (1.0, core)];
        for (l, p) in self.pal.iter_mut().enumerate() {
            let v = l as f32 / (FIRE_LV - 1) as f32;
            let fg = gradient(&stops, v);
            *p = Cell::new(FIRE_CH[l], fg, color::scale(fg, 0.34));
        }
        self.sparks.clear();
        self.sparks.resize(32, Spark::default());
        self.spark_acc = 0.0;
        // rozgrzanie ognia, żeby od razu płonął
        for i in 0..(fh as usize * 2) {
            self.tick(&mut cx.rng, i as f32 / FIRE_HZ);
        }
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (dt, t) = (cx.dt, cx.t);
        self.layer.restore(g);
        self.acc += dt;
        let mut n = 0;
        while self.acc >= 1.0 / FIRE_HZ && n < 8 {
            self.acc -= 1.0 / FIRE_HZ;
            self.tick(&mut cx.rng, t);
            n += 1;
        }
        self.acc = self.acc.min(1.0 / FIRE_HZ);

        // ogień (bez wiersza źródła) – tylko gdy symulacja zrobiła krok
        let (cols, rows) = (self.layer.cols, self.layer.rows);
        let fire_rows = if n > 0 { self.fh - 1 } else { 0 };
        for y in 0..fire_rows {
            let sy = self.fy0 + y;
            if sy < 0 || sy >= rows {
                continue;
            }
            for x in 0..self.fw {
                let sx = self.fx0 + x;
                if sx >= cols {
                    break;
                }
                let fi = (y * self.fw + x) as usize;
                let l = (self.fire[fi] / 16) as usize;
                let glow = self.glow[fi];
                let c = if l < 2 {
                    Cell::new(' ', glow, glow)
                } else {
                    let p = self.pal[l];
                    Cell::new(p.ch, p.fg, if l >= 8 { p.bg } else { glow })
                };
                self.layer.set_bg(g, (sy * cols + sx) as usize, c);
            }
        }

        // żar w szczelinach kory
        for &(x, y, ph) in &self.embers {
            let b = quant(0.5 + 0.5 * (t * 1.3 + ph).sin() * (0.4 + noise2(t * 0.7, ph * 3.0, 5)), 4);
            if b > 0.3 {
                self.layer.put(g, x, y, '═', mix(self.ember[0], self.ember[1], b));
            }
        }

        // iskry
        self.spark_acc += dt * 2.6;
        while self.spark_acc >= 1.0 {
            self.spark_acc -= 1.0;
            if let Some(s) = self.sparks.iter_mut().find(|s| !s.on) {
                *s = Spark {
                    x: self.center + cx.rng.range(-self.half * 0.6, self.half * 0.6),
                    y: (self.fy0 as f32 + self.fh as f32 * 0.45).max(0.0),
                    vx: cx.rng.range(-1.2, 1.2),
                    vy: -cx.rng.range(4.0, 8.0),
                    age: 0.0,
                    life: cx.rng.range(1.2, 2.8),
                    ph: cx.rng.range(0.0, 6.3),
                    on: true,
                };
            }
        }
        for s in self.sparks.iter_mut().filter(|s| s.on) {
            s.age += dt;
            let a = s.age / s.life;
            if a >= 1.0 {
                s.on = false;
                continue;
            }
            s.x += (s.vx + 1.4 * (s.age * 3.0 + s.ph).sin()) * dt;
            s.y += s.vy * dt;
            s.vy *= 1.0 - 0.35 * dt;
            let c = mix(self.spark[0], self.spark[1], quant(a, 6));
            let ch = if a < 0.25 {
                '*'
            } else if a < 0.65 {
                '·'
            } else {
                '.'
            };
            self.layer.put(g, s.x.floor() as i32, s.y.floor() as i32, ch, c);
        }
    }
}

// ===========================================================================
// Łąka na wietrze
// ===========================================================================

pub fn meadow() -> Box<dyn Effect> {
    Box::new(Meadow {
        layer: Layer::new(),
        top: Vec::new(),
        flowers: Vec::new(),
        stars: Vec::new(),
        pal: slot_defaults(MEADOW_SLOTS),
        cur: RowCursor::default(),
    })
}

const MEADOW_SLOTS: &[ColorSlot] = &[
    ColorSlot { id: "bg", name: "Background", default: 0x090b18 },
    ColorSlot { id: "dusk", name: "Dusk", default: 0x1e1626 },
    ColorSlot { id: "stars", name: "Stars", default: 0x707688 },
    ColorSlot { id: "grass", name: "Grass", default: 0x47783a },
    ColorSlot { id: "flowers", name: "Flowers", default: 0xc06878 },
    ColorSlot { id: "flowers2", name: "Flowers 2", default: 0xd0b048 },
];

#[derive(Clone, Copy)]
struct Flower {
    x: i32,
    y: i32,
    ch: char,
    c: u32,
}

struct Meadow {
    layer: Layer,
    /// Wiersz czubka źdźbła w każdej kolumnie.
    top: Vec<i32>,
    flowers: Vec<Flower>,
    stars: Vec<Star>,
    pal: [u32; 6],
    /// Kursor kolumn do odświeżenia wychylenia trawy.
    cur: RowCursor,
}

/// Wychylenie trawy: fala wiatru przesuwająca się po łące + porywy.
#[inline]
fn grass_lean(x: f32, t: f32) -> f32 {
    let env = 0.25 + 0.75 * noise2(x * 0.014 - t * 0.2, t * 0.03, 31);
    0.16 + 0.62 * env * (x * 0.05 - t * 1.0).sin() + 0.18 * (x * 0.15 - t * 1.9 + 0.7).sin()
}

impl Effect for Meadow {
    fn colors(&self) -> &'static [ColorSlot] {
        MEADOW_SLOTS
    }

    fn set_colors(&mut self, colors: &[u32]) {
        set_slots(&mut self.pal, colors);
    }

    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (cols, rows) = (g.cols as i32, g.rows as i32);
        let zone = (rows / 3).max(2).min(rows);
        let gz = rows - zone;
        let [bg, dusk, star_c, grass, f1, f2] = self.pal;
        paint_vgrad(g, &[(0.0, shift(0x04050c, 0x090b18, bg)), (0.4, bg), (0.62, mix(bg, dusk, 0.6)), (0.75, dusk), (1.0, dusk)]);
        let mut stars = std::mem::take(&mut self.stars);
        make_stars(g, &mut cx.rng, (cols * gz / 120).max(0) as usize, gz * 2 / 3, star_c, &mut stars);
        self.stars = stars;
        // dalekie, łagodne wzgórza za łąką (wierzch wygładzony blokami ▁▂▃▄)
        let seed = (cx.rng.next_u32() & 0xFFFF) as i32;
        let hill = color::scale(mix(bg, dusk, 0.25), 0.85);
        for x in 0..cols {
            let hh = 1.0 + rows as f32 * (0.03 + 0.13 * fbm(x as f32 * 0.012, 0.3, 3, seed));
            let l = (hh * 8.0).round() as i32;
            let top = gz - l / 8;
            for y in top.max(0)..rows {
                g.set(x, y, Cell::new(' ', hill, hill));
            }
            if l % 8 > 0 && top > 0 {
                let bg = g.get(x as usize, (top - 1) as usize).bg;
                g.set(x, top - 1, Cell::new(part_block(l % 8), hill, bg));
            }
        }
        // trawa: czubki źdźbeł nad ciemną masą łąki
        let tex = ['|', '\'', ',', '/', '\\', '"', '|', ';'];
        self.top.clear();
        for x in 0..cols {
            let n = noise2(x as f32 * 0.09, 1.5, seed + 1);
            let mut bh = zone as f32 * (0.3 + 0.4 * n + 0.2 * cx.rng.f32());
            if cx.rng.chance(0.12) {
                bh += zone as f32 * 0.22;
            }
            let top = (rows - (bh.round() as i32).max(1)).max(gz - 1).max(0).min(rows - 1);
            self.top.push(top);
            // każde źdźbło ma trochę inny odcień (głębia, mniej "grzebienia")
            let tone = cx.rng.range(0.6, 1.1);
            for y in top..rows {
                let k = y - top;
                let depth = ((y - gz) as f32 / zone as f32).clamp(0.0, 1.0);
                let mass = mix(color::scale(grass, 0.18), color::scale(grass, 0.075), depth);
                let i = (y * cols + x) as usize;
                let cell = if k < 3 {
                    let fg = color::scale(mix(grass, color::scale(grass, 0.58), depth * 0.8 + k as f32 * 0.1), tone);
                    Cell::new('|', fg, if k < 2 { g.cells[i].bg } else { mass })
                } else if cx.rng.chance(0.2) {
                    Cell::new(cx.rng.pick(&tex), mix(mass, color::scale(grass, 0.62), 0.4 - depth * 0.2), mass)
                } else {
                    Cell::new(' ', mass, mass)
                };
                g.cells[i] = cell;
            }
        }
        self.layer.capture(g);
        // kwiaty na wyższych źdźbłach
        // paleta kwiatów rozpięta z dwóch kolorów
        let white = color::scale(grey(mix(f1, f2, 0.5)), 1.35);
        let pal = [f1, f2, hue_rot(f1, -85.0), white, hue_rot(f2, -25.0), mix(f1, white, 0.3)];
        self.flowers.clear();
        let nf = (cols / 6).max(1);
        for _ in 0..nf {
            let x = cx.rng.below(cols as usize) as i32;
            let top = self.top[x as usize];
            if top < 1 || rows - top < zone / 2 {
                continue;
            }
            let ch = cx.rng.pick(&['*', 'o', '•', '*', '°', '•']);
            self.flowers.push(Flower { x, y: top - 1, ch, c: color::scale(cx.rng.pick(&pal), cx.rng.range(0.7, 0.95)) });
        }
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let t = cx.t;
        self.layer.restore(g);
        twinkle(&mut self.stars, &mut self.layer, g, t);
        let (cols, rows) = (self.layer.cols, self.layer.rows);
        let (start, n) = self.cur.advance(cx.dt, 20.0, cols);
        for k in 0..n {
            let x = (start + k) % cols;
            let lean = grass_lean(x as f32, t);
            let top = self.top[x as usize];
            for (k, th) in [0.22f32, 0.5, 0.8].iter().enumerate() {
                let y = top + k as i32;
                if y >= rows {
                    break;
                }
                let ch = if lean > *th {
                    '/'
                } else if lean < -*th {
                    '\\'
                } else {
                    '|'
                };
                let i = (y * cols + x) as usize;
                if self.layer.bg[i].ch != ch {
                    let mut c = self.layer.bg[i];
                    c.ch = ch;
                    self.layer.set_bg(g, i, c);
                }
            }
        }
        for f in &self.flowers {
            let lean = grass_lean(f.x as f32, t);
            let shift = if lean > 0.55 {
                1
            } else if lean < -0.55 {
                -1
            } else {
                0
            };
            self.layer.put(g, f.x + shift, f.y, f.ch, f.c);
        }
    }
}

// ===========================================================================
// Świetliki
// ===========================================================================

pub fn fireflies() -> Box<dyn Effect> {
    Box::new(Fireflies { layer: Layer::new(), flies: Vec::new(), stars: Vec::new(), ymin: 0.0, ymax: 0.0, pal: slot_defaults(FLY_SLOTS) })
}

const FLY_SLOTS: &[ColorSlot] = &[
    ColorSlot { id: "bg", name: "Background", default: 0x080d12 },
    ColorSlot { id: "flies", name: "Fireflies", default: 0xd4ee6c },
    ColorSlot { id: "glow", name: "Glow", default: 0x2e4212 },
    ColorSlot { id: "forest", name: "Forest", default: 0x030605 },
    ColorSlot { id: "stars", name: "Stars", default: 0x4d515e },
];

#[derive(Clone, Copy)]
struct Fly {
    x: f32,
    y: f32,
    seed: f32,
    per: f32,
    ph: f32,
}

struct Fireflies {
    layer: Layer,
    flies: Vec<Fly>,
    stars: Vec<Star>,
    ymin: f32,
    ymax: f32,
    pal: [u32; 5],
}

/// Jasność świetlika 0..1: krótki błysk, potem przerwa.
#[inline]
fn fly_glow(f: &Fly, t: f32) -> f32 {
    let u = (t / f.per + f.ph).fract();
    if u < 0.42 {
        (u / 0.42 * PI).sin().powf(1.5)
    } else {
        0.0
    }
}

/// Profil sylwetki drzew: wysokość (w wierszach) nad podstawą w kolumnie x.
fn tree_profile(x: i32, trees: &[(f32, f32, f32, bool)]) -> f32 {
    let mut h = 0.0f32;
    for &(cx, th, hw, conifer) in trees {
        let d = (x as f32 + 0.5 - cx).abs() / hw;
        if d < 1.0 {
            let v = if conifer { th * (1.0 - d) } else { th * (1.0 - d * d).sqrt() };
            h = h.max(v);
        }
    }
    h
}

impl Effect for Fireflies {
    fn colors(&self) -> &'static [ColorSlot] {
        FLY_SLOTS
    }

    fn set_colors(&mut self, colors: &[u32]) {
        set_slots(&mut self.pal, colors);
    }

    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (cols, rows) = (g.cols as i32, g.rows as i32);
        let [bg, _, glow, forest, star_c] = self.pal;
        paint_vgrad(g, &shifted([(0.0, 0x04060b), (0.6, 0x080d12), (1.0, 0x0c1614)], 0x080d12, bg));
        let mut stars = std::mem::take(&mut self.stars);
        make_stars(g, &mut cx.rng, (cols * rows / 400) as usize, rows / 2, star_c, &mut stars);
        let far = mix(mix(forest, bg, 0.7), glow, 0.12);
        self.stars = stars;
        // dwie warstwy lasu: dalsza (jaśniejsza) i bliższa (prawie czarna)
        let mut trees: Vec<(f32, f32, f32, bool)> = Vec::new();
        for (layer_i, (base, hmin, hmax, col)) in [(0.74f32, 0.1f32, 0.22f32, far), (0.86, 0.12, 0.3, forest)].into_iter().enumerate() {
            trees.clear();
            let mut x = -cx.rng.range(0.0, 4.0);
            while x < cols as f32 + 6.0 {
                let conifer = cx.rng.chance(if layer_i == 0 { 0.7 } else { 0.55 });
                let th = rows as f32 * cx.rng.range(hmin, hmax);
                let hw = if conifer { th * cx.rng.range(0.55, 0.8) } else { th * cx.rng.range(0.9, 1.4) };
                trees.push((x, th, hw.max(1.5), conifer));
                x += cx.rng.range(2.0, 7.0) + hw * 0.6;
            }
            let base_y = rows as f32 * base;
            for xx in 0..cols {
                let top = (base_y - tree_profile(xx, &trees)).round() as i32;
                for y in top.max(0)..rows {
                    g.set(xx, y, Cell::new(' ', col, col));
                }
            }
        }
        self.layer.capture(g);
        self.ymin = rows as f32 * 0.28;
        self.ymax = rows as f32 * 0.97;
        let n = (30 + cols * rows / 400).clamp(30, 80) as usize;
        let n = if cols * rows < 400 { 3 } else { n };
        self.flies.clear();
        for _ in 0..n {
            self.flies.push(Fly {
                x: cx.rng.range(0.0, cols as f32),
                y: cx.rng.range(self.ymin, self.ymax),
                seed: cx.rng.range(0.0, 500.0),
                per: cx.rng.range(2.5, 6.0),
                ph: cx.rng.f32(),
            });
        }
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (dt, t) = (cx.dt, cx.t);
        self.layer.restore(g);
        twinkle(&mut self.stars, &mut self.layer, g, t);
        let cols = self.layer.cols as f32;
        // ruch: prędkość z gładkiego szumu + miękkie granice
        for f in self.flies.iter_mut() {
            let mut vx = (noise2(t * 0.2 + f.seed, 0.5, 21) - 0.5) * 9.0;
            let mut vy = (noise2(t * 0.2 + f.seed, 7.5, 22) - 0.5) * 3.6;
            if f.y < self.ymin {
                vy += (self.ymin - f.y) * 0.8;
            } else if f.y > self.ymax {
                vy -= (f.y - self.ymax) * 0.8;
            }
            if f.x < 1.0 {
                vx += (1.0 - f.x) * 0.8;
            } else if f.x > cols - 2.0 {
                vx -= (f.x - cols + 2.0) * 0.8;
            }
            f.x += vx * dt;
            f.y += vy * dt;
        }
        // poświata (najpierw wszystkie, potem same świetliki – bez nadpisywania)
        for f in &self.flies {
            let b = quant(fly_glow(f, t), 8);
            if b > 0.4 {
                let (x, y) = (f.x.floor() as i32, f.y.floor() as i32);
                for (dx, dy, k) in [(-1, 0, 0.45f32), (1, 0, 0.45), (0, -1, 0.15), (0, 1, 0.15), (0, 0, 0.8)] {
                    if let Some(i) = self.layer.idx(x + dx, y + dy) {
                        let bg = mix(self.layer.bg[i].bg, self.pal[2], (b - 0.3) * k);
                        let c = g.cells[i];
                        self.layer.put_cell(g, x + dx, y + dy, Cell::new(c.ch, c.fg, bg));
                    }
                }
            }
        }
        for f in &self.flies {
            let b = quant(fly_glow(f, t), 8);
            if b < 0.12 {
                continue;
            }
            let ch = if b < 0.4 {
                '·'
            } else if b < 0.75 {
                '•'
            } else {
                '●'
            };
            self.layer.put_over(g, f.x.floor() as i32, f.y.floor() as i32, ch, mix(self.pal[2], self.pal[1], b));
        }
    }
}

// ===========================================================================
// Mgła
// ===========================================================================

pub fn fog() -> Box<dyn Effect> {
    Box::new(Fog { tex: Vec::new(), scene: Vec::new(), lv: Vec::new(), cols: 0, rows: 0, cursor: 0, acc: 0.0, pal: slot_defaults(FOG_SLOTS) })
}

const FOG_SLOTS: &[ColorSlot] = &[
    ColorSlot { id: "bg", name: "Background", default: 0x0e1115 },
    ColorSlot { id: "fog", name: "Fog", default: 0x383d44 },
    ColorSlot { id: "mist", name: "Mist particles", default: 0x6c7279 },
    ColorSlot { id: "trees", name: "Trees", default: 0x07090b },
    ColorSlot { id: "moon", name: "Moon glow", default: 0x23272d },
];

/// Wymiary tekstury szumu (potęgi dwójki – szybkie zawijanie maską).
const FOG_TW: usize = 256;
const FOG_TH: usize = 128;
const FOG_LV: usize = 10;
/// Ile razy na sekundę odświeżana jest cała mgła (rozłożone na klatki).
const FOG_HZ: f32 = 4.0;

struct Fog {
    tex: Vec<f32>,
    /// Kolor tła sceny (niebo, sylwetki).
    scene: Vec<u32>,
    /// Bieżący poziom mgły w komórce.
    lv: Vec<u8>,
    cols: i32,
    rows: i32,
    cursor: i32,
    acc: f32,
    pal: [u32; 5],
}

/// Znak mgły: rzadkie kropki przy cienkiej mgle, bloki przy gęstej
/// (stały wzór z hasha – bez migotania, łagodne przejścia między poziomami).
fn fog_char(l: usize, h: u32) -> char {
    match l {
        0..=4 => ' ',
        5 => {
            if h % 5 == 0 {
                '·'
            } else {
                ' '
            }
        }
        6 => {
            if h % 3 == 0 {
                '·'
            } else {
                ' '
            }
        }
        7 => match h % 3 {
            0 => '░',
            1 => '·',
            _ => ' ',
        },
        8 => {
            if h % 4 == 0 {
                '·'
            } else {
                '░'
            }
        }
        _ => {
            if h % 4 == 0 {
                '▒'
            } else {
                '░'
            }
        }
    }
}

impl Fog {
    fn update_row(&mut self, g: &mut Grid, y: i32, t: f32) {
        let yf = y as f32 / self.rows.max(1) as f32;
        // mgła gęstsza nisko, przy ziemi
        let low = 0.15 + 0.85 * yf.powf(1.3);
        let (ya, yb) = (y as f32 * 0.6 + t * 0.04, y as f32 * 1.2 + 41.0 - t * 0.03);
        for x in 0..self.cols {
            // pasma rozciągnięte w poziomie, dwie warstwy płynące w przeciwne strony
            let a = tex_sample(&self.tex, FOG_TW, FOG_TH, x as f32 * 0.18 + t * 0.22, ya);
            let b = tex_sample(&self.tex, FOG_TW, FOG_TH, x as f32 * 0.5 - t * 0.2 + 97.0, yb);
            let v = smoothstep(0.4, 0.63, a * 0.6 + b * 0.4) * low;
            let l = ((v * (FOG_LV - 1) as f32).round() as usize).min(FOG_LV - 1);
            let i = (y * self.cols + x) as usize;
            if self.lv[i] as usize != l {
                self.lv[i] = l as u8;
                let k = l as f32 / (FOG_LV - 1) as f32;
                let bg = mix(self.scene[i], self.pal[1], k * 0.75);
                let fg = mix(mix(self.pal[0], self.pal[1], 0.8), self.pal[2], k);
                g.cells[i] = Cell::new(fog_char(l, hash2(x, y)), fg, bg);
            }
        }
    }
}

impl Effect for Fog {
    fn colors(&self) -> &'static [ColorSlot] {
        FOG_SLOTS
    }

    fn set_colors(&mut self, colors: &[u32]) {
        set_slots(&mut self.pal, colors);
    }

    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (cols, rows) = (g.cols as i32, g.rows as i32);
        self.cols = cols;
        self.rows = rows;
        let [bg, _, _, tree_c, moon] = self.pal;
        paint_vgrad(g, &shifted([(0.0, 0x07090c), (0.7, 0x0e1115), (1.0, 0x111418)], 0x0e1115, bg));
        // księżyc ukryty za mgłą: tylko łagodna poświata
        let (mx, my, rad) = (cols as f32 * 0.76, rows as f32 * 0.22, rows as f32 * 1.1 + 4.0);
        for y in 0..rows {
            for x in 0..cols {
                let (dx, dy) = (x as f32 + 0.5 - mx, (y as f32 + 0.5 - my) * ASPECT);
                let k = (1.0 - (dx * dx + dy * dy).sqrt() / rad).max(0.0);
                if k > 0.0 {
                    let i = (y * cols + x) as usize;
                    let c = mix(g.cells[i].bg, moon, k * k);
                    g.cells[i] = Cell::new(' ', c, c);
                }
            }
        }
        // sylwetki drzew we mgle: dwie warstwy
        let mut trees: Vec<(f32, f32, f32, bool)> = Vec::new();
        for (base, hmax, col) in [(0.8f32, 0.3f32, mix(tree_c, bg, 0.7)), (0.93, 0.4, tree_c)] {
            trees.clear();
            let mut x = -cx.rng.range(0.0, 6.0);
            while x < cols as f32 + 6.0 {
                let th = rows as f32 * cx.rng.range(0.08, hmax);
                let hw = th * cx.rng.range(0.4, 0.6);
                trees.push((x, th, hw.max(1.5), true));
                x += cx.rng.range(3.0, 14.0) + hw * 0.5;
            }
            for xx in 0..cols {
                let top = (rows as f32 * base - tree_profile(xx, &trees)).round() as i32;
                for y in top.max(0)..rows {
                    g.set(xx, y, Cell::new(' ', col, col));
                }
            }
        }
        self.scene.clear();
        self.scene.extend(g.cells.iter().map(|c| c.bg));
        self.lv.clear();
        self.lv.resize(g.cells.len(), 255);
        self.tex = noise_tex(FOG_TW, FOG_TH, 8, 4, 5, &mut cx.rng);
        for y in 0..rows {
            self.update_row(g, y, cx.t);
        }
        self.cursor = 0;
        self.acc = 0.0;
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        // odświeżamy kolejne wiersze po trochu – mgła i tak płynie bardzo wolno
        self.acc += cx.dt * FOG_HZ * self.rows as f32;
        let n = (self.acc.floor() as i32).min(self.rows);
        self.acc -= n as f32;
        for _ in 0..n {
            let y = self.cursor % self.rows.max(1);
            self.update_row(g, y, cx.t);
            self.cursor = (y + 1) % self.rows.max(1);
        }
    }
}

// ===========================================================================
// Jesienne liście
// ===========================================================================

pub fn autumn_leaves() -> Box<dyn Effect> {
    Box::new(Autumn {
        layer: Layer::new(),
        leaves: Vec::new(),
        pile: Vec::new(),
        pmax: Vec::new(),
        crown: Vec::new(),
        pal: slot_defaults(AUTUMN_SLOTS),
        leaf_pal: [0; 7],
    })
}

const AUTUMN_SLOTS: &[ColorSlot] = &[
    ColorSlot { id: "bg", name: "Background", default: 0x110c10 },
    ColorSlot { id: "leaves", name: "Leaves", default: 0xc8641e },
    ColorSlot { id: "leaves2", name: "Leaves 2", default: 0xb03c20 },
    ColorSlot { id: "leaves3", name: "Leaves 3", default: 0xd49a2a },
    ColorSlot { id: "crown", name: "Tree canopy", default: 0x0e0807 },
];

/// Liść widziany "z przodu" (gwiazdka przypomina liść klonu).
const LEAF_FACE: [char; 6] = ['*', '*', '*', '•', '&', '*'];
/// Pusta komórka w kupce liści (bez znaku, samo przyciemnione tło).
const NO_LEAF: char = ' ';
const TUMBLE: [char; 4] = ['/', '-', '\\', '|'];

#[derive(Clone, Copy)]
struct Leaf {
    x0: f32,
    y: f32,
    vy: f32,
    amp: f32,
    w: f32,
    ph: f32,
    face: char,
    c: u32,
    tumble: bool,
}

struct Autumn {
    layer: Layer,
    leaves: Vec<Leaf>,
    /// Wysokość kupki liści w kolumnie (w komórkach) i jej limit.
    pile: Vec<i32>,
    pmax: Vec<i32>,
    /// Dolna krawędź korony drzew u góry (wiersz) – stąd odrywają się liście.
    crown: Vec<f32>,
    pal: [u32; 5],
    /// Paleta liści rozpięta z trzech kolorów.
    leaf_pal: [u32; 7],
}

impl Autumn {
    fn new_leaf(&self, rng: &mut Rng, y: Option<f32>) -> Leaf {
        let cols = self.layer.cols as f32;
        let x0 = rng.range(-4.0, cols + 4.0);
        let cy = self.crown.get(x0.clamp(0.0, (cols - 1.0).max(0.0)) as usize).copied().unwrap_or(0.0);
        Leaf {
            x0,
            y: y.unwrap_or(cy - rng.range(0.0, 1.5)),
            vy: rng.range(1.5, 3.2),
            amp: rng.range(1.2, 4.5),
            w: rng.range(0.8, 1.6),
            ph: rng.range(0.0, 6.3),
            face: rng.pick(&LEAF_FACE),
            c: rng.pick(&self.leaf_pal),
            tumble: rng.chance(0.12),
        }
    }

    /// Dokłada liść na kupkę w kolumnie x (tło przyciemnione kolorem liścia).
    fn add_to_pile(&mut self, g: &mut Grid, x: i32, ch: char, c: u32, shade: f32) {
        let xi = x as usize;
        let y = self.layer.rows - 1 - self.pile[xi];
        if let Some(i) = self.layer.idx(x, y) {
            let bg = mix(mix(self.pal[4], self.pal[0], 0.3), c, shade * 0.3);
            self.layer.set_bg(g, i, Cell::new(ch, color::scale(c, shade), bg));
            self.pile[xi] += 1;
        }
    }
}

impl Effect for Autumn {
    fn colors(&self) -> &'static [ColorSlot] {
        AUTUMN_SLOTS
    }

    fn set_colors(&mut self, colors: &[u32]) {
        set_slots(&mut self.pal, colors);
    }

    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (cols, rows) = (g.cols as i32, g.rows as i32);
        let [bg, l1, l2, l3, crown] = self.pal;
        self.leaf_pal = [l1, l2, l3, color::scale(mix(l1, l3, 0.5), 0.68), mix(l1, l3, 0.3), color::scale(l2, 0.88), hue_rot(l3, 10.0)];
        paint_vgrad(g, &shifted([(0.0, 0x0c080c), (0.5, 0x110c10), (1.0, 0x171010)], 0x110c10, bg));
        // korona drzew u góry: ciemne listowie z przygaszonymi liśćmi
        let seed = (cx.rng.next_u32() & 0xFFFF) as i32;
        let ch_h = rows as f32 * 0.13;
        self.crown.clear();
        for x in 0..cols {
            let n = fbm(x as f32 * 0.05, 0.5, 3, seed);
            let bottom = ch_h * (0.3 + 1.3 * smoothstep(0.25, 0.75, n));
            self.crown.push(bottom);
            for y in 0..(bottom.round() as i32).min(rows - 1) {
                // listowie: ciemne, cętkowane kolorami liści, jaśniejsze przy dolnej krawędzi
                let depth = 1.0 - y as f32 / bottom.max(1.0);
                let leaf = cx.rng.pick(&self.leaf_pal);
                let bg = mix(crown, leaf, 0.1 + 0.12 * (1.0 - depth));
                let c = if cx.rng.chance(0.35 + 0.3 * (1.0 - depth)) {
                    Cell::new(cx.rng.pick(&['*', '•', '*', '&', '*']), color::scale(leaf, 0.3 + 0.35 * (1.0 - depth)), bg)
                } else {
                    Cell::new(' ', bg, bg)
                };
                g.set(x, y, c);
            }
        }
        self.layer.capture(g);
        // kupka liści: nierówny limit z szumu, na start do ~połowy
        self.pile.clear();
        self.pmax.clear();
        let pile_ch = ['*', '•', '~', NO_LEAF, '*', '&', NO_LEAF, '*'];
        for x in 0..cols {
            let n = ((fbm(x as f32 * 0.03, 2.5, 3, seed + 7) - 0.3) / 0.4).clamp(0.0, 1.0);
            let m = ((rows as f32 * (0.06 + 0.1 * n)).round() as i32).max(1).min(rows - 1);
            self.pmax.push(m);
            self.pile.push(0);
            let start = ((rows as f32 * (0.04 + 0.07 * n)).round() as i32).min(m);
            for k in 0..start {
                let ch = cx.rng.pick(&pile_ch);
                let c = cx.rng.pick(&self.leaf_pal);
                let shade = 0.35 + 0.35 * (k + 1) as f32 / start as f32;
                self.add_to_pile(g, x, ch, c, shade);
            }
        }
        let n = ((cols * rows) as usize / 120).max(3);
        self.leaves.clear();
        for _ in 0..n {
            let y = cx.rng.range(0.0, rows as f32 * 0.95);
            let l = self.new_leaf(&mut cx.rng, Some(y));
            self.leaves.push(l);
        }
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (dt, t) = (cx.dt, cx.t);
        self.layer.restore(g);
        let (cols, rows) = (self.layer.cols, self.layer.rows);
        let wind = 0.3 + 0.6 * (t * 0.07).sin();
        for li in 0..self.leaves.len() {
            let mut l = self.leaves[li];
            l.y += l.vy * dt;
            l.x0 += wind * dt;
            if l.x0 > cols as f32 + 8.0 {
                l.x0 -= cols as f32 + 16.0;
            } else if l.x0 < -8.0 {
                l.x0 += cols as f32 + 16.0;
            }
            let p = l.w * t + l.ph;
            let x = l.x0 + l.amp * p.sin();
            let (xi, yi) = (x.floor() as i32, l.y.floor() as i32);
            // liść "obraca się": w szybkim ślizgu widać go z boku (~)
            let ch = if l.tumble {
                TUMBLE[((t * 3.0 + l.ph) as i32).rem_euclid(4) as usize]
            } else if p.cos().abs() > 0.8 {
                '~'
            } else {
                l.face
            };
            let landed = xi >= 0 && xi < cols && yi >= rows - 1 - self.pile[xi as usize];
            if landed || l.y >= rows as f32 {
                if landed && self.pile[xi as usize] < self.pmax[xi as usize] && cx.rng.chance(0.7) {
                    self.add_to_pile(g, xi, l.face, l.c, 0.65);
                }
                l = self.new_leaf(&mut cx.rng, None);
            } else {
                self.layer.put(g, xi, yi, ch, l.c);
            }
            self.leaves[li] = l;
        }
    }
}
