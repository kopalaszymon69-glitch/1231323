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

/// Próbka tekstury z interpolacją dwuliniową i zawijaniem.
#[inline]
pub(super) fn tex_sample(tex: &[f32], w: usize, h: usize, x: f32, y: f32) -> f32 {
    let (fx, fy) = (x.floor(), y.floor());
    let (tx, ty) = (x - fx, y - fy);
    let x0 = (fx as i64).rem_euclid(w as i64) as usize;
    let y0 = (fy as i64).rem_euclid(h as i64) as usize;
    let x1 = if x0 + 1 == w { 0 } else { x0 + 1 };
    let y1 = if y0 + 1 == h { 0 } else { y0 + 1 };
    let a = tex[y0 * w + x0] + (tex[y0 * w + x1] - tex[y0 * w + x0]) * tx;
    let b = tex[y1 * w + x0] + (tex[y1 * w + x1] - tex[y1 * w + x0]) * tx;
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

/// Rozsiewa `n` gwiazd w wierszach 0..ymax (tylko na pustych komórkach).
pub(super) fn make_stars(g: &Grid, rng: &mut Rng, n: usize, ymax: i32, dim: f32, out: &mut Vec<Star>) {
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
        let (ch, c) = if r < 0.05 {
            ('*', 0x8c94aa)
        } else if r < 0.12 {
            ('+', 0x727a90)
        } else if r < 0.55 {
            ('·', 0x6a7288)
        } else {
            ('.', 0x5a6278)
        };
        out.push(Star { i, ch, c: color::scale(c, dim), w: rng.range(0.3, 1.2), ph: rng.range(0.0, 6.3), lv: 255 });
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
/// Liczba poziomów jasności błysku (0 = brak błysku).
const FLASH_LV: u32 = 2;
/// Czas widoczności pioruna (s).
const BOLT_T: f32 = 0.22;
/// Prędkość spadania kropli w warstwach [daleka, środkowa, bliska] (wiersze/s).
const RAIN_SPEED: [f32; 3] = [12.0, 19.0, 29.0];
/// Kolory kropli: [warstwa][głowa, ogon].
const RAIN_NIGHT: [[u32; 2]; 3] = [[0x1d2739, 0x161d2b], [0x33435f, 0x252f45], [0x5b7398, 0x3c4d6a]];
const RAIN_STORM: [[u32; 2]; 3] = [[0x232a37, 0x1b212b], [0x3c4558, 0x2c3341], [0x6a7790, 0x485266]];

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
    // --- tylko burza ---
    cloud_rows: i32,
    cloud: Vec<f32>,
    /// Komórki chmur: [poziom błysku][gęstość 1..3].
    cloud_cells: [[Cell; 4]; FLASH_LV as usize + 1],
    flash: f32,
    flash_q: u32,
    next_event: f32,
    bolt: Vec<BoltCell>,
    bolt_t: f32,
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
            cloud_rows: 0,
            cloud: Vec::new(),
            cloud_cells: [[Cell::new(' ', 0, 0); 4]; FLASH_LV as usize + 1],
            flash: 0.0,
            flash_q: 0,
            next_event: 0.0,
            bolt: Vec::new(),
            bolt_t: 99.0,
        }
    }

    /// Nachylenie kropli (kolumny na wiersz); ujemne = wiatr w lewo.
    fn slope(&self, t: f32) -> f32 {
        if self.storm {
            -(0.52 + 0.16 * (t * 0.09).sin() + 0.3 * (noise2(t * 0.4, 1.7, 3) - 0.5))
        } else {
            -(0.06 + 0.3 * (0.5 + 0.5 * (t * 0.045 + 2.2).sin()) + 0.14 * (noise2(t * 0.25, 4.2, 5) - 0.5))
        }
    }

    /// Kolor tła w wierszu `y` przy poziomie błysku `q`.
    fn bg_color(&self, y: i32, q: u32) -> u32 {
        let fy = y as f32 / (self.rows - 1).max(1) as f32;
        let base = if self.storm {
            if y >= self.ground {
                0x0b0e14
            } else {
                gradient(&[(0.0, 0x07090e), (0.5, 0x0b0e15), (1.0, 0x0d1118)], fy)
            }
        } else if y >= self.ground {
            gradient(&[(0.0, 0x0b111d), (1.0, 0x0d1422)], (y - self.ground) as f32 / (self.rows - self.ground).max(1) as f32)
        } else {
            gradient(&[(0.0, 0x05080f), (0.7, 0x091020), (1.0, 0x0c1424)], fy)
        };
        if q == 0 || y >= self.ground {
            base
        } else {
            color::lerp(base, 0x384462, q as f32 / FLASH_LV as f32 * 0.6 * (1.0 - fy * 0.6))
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

    /// Rysuje całe tło (niebo + ziemia) przy poziomie błysku `q`.
    fn paint_bg(&mut self, g: &mut Grid, q: u32) {
        let puddle = if self.storm { 0x171c26 } else { 0x172034 };
        for y in 0..self.rows {
            let c = self.bg_color(y, q);
            for x in 0..self.cols {
                let cell = if y >= self.ground && Self::puddle(x, y) { Cell::new('_', puddle, c) } else { Cell::new(' ', c, c) };
                self.layer.bg[(y * self.cols + x) as usize] = cell;
            }
        }
        self.layer.repaint(g);
    }

    /// Przesuwa chmury (próbkowanie tekstury z interpolacją = płynne zmiany).
    fn update_clouds(&mut self, g: &mut Grid, t: f32) {
        let off = t * 0.7;
        let q = self.flash_q as usize;
        for y in 0..self.cloud_rows {
            let row = &self.cloud[y as usize * CLOUD_W..(y as usize + 1) * CLOUD_W];
            let sky = self.bg_color(y, self.flash_q);
            for x in 0..self.cols {
                let u = x as f32 * 0.9 + off;
                let fu = u.floor();
                let i0 = (fu as i64).rem_euclid(CLOUD_W as i64) as usize;
                let i1 = if i0 + 1 == CLOUD_W { 0 } else { i0 + 1 };
                let d = row[i0] + (row[i1] - row[i0]) * (u - fu);
                let lvl = if d < 0.44 {
                    0
                } else if d < 0.56 {
                    1
                } else if d < 0.68 {
                    2
                } else {
                    3
                };
                let cell = if lvl == 0 { Cell::new(' ', sky, sky) } else { self.cloud_cells[q][lvl] };
                self.layer.set_bg(g, (y * self.cols + x) as usize, cell);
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
    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (cols, rows) = (g.cols as i32, g.rows as i32);
        self.cols = cols;
        self.rows = rows;
        self.ground = rows - ((rows as f32 * 0.12).round() as i32).max(1);
        self.layer.capture(g);
        self.flash = 0.0;
        self.flash_q = 0;
        self.paint_bg(g, 0);
        self.slanted = true;

        // chmury burzowe: zawijana tekstura szumu
        self.cloud.clear();
        self.cloud_rows = 0;
        if self.storm {
            self.cloud_rows = ((rows as f32 * 0.22).round() as i32).min(self.ground - 1).max(0);
            let cr = self.cloud_rows.max(1) as f32;
            let seed = (cx.rng.next_u32() & 0xFFFF) as i32;
            for y in 0..self.cloud_rows {
                let yf = (y as f32 + 0.5) / cr;
                for u in 0..CLOUD_W {
                    let k = u as f32 / CLOUD_W as f32;
                    let (fx, fy) = (u as f32 * 0.035, y as f32 * 0.09 * 22.0 / cr.max(4.0));
                    let n = fbm(fx, fy, 4, seed) * (1.0 - k) + fbm(fx - CLOUD_W as f32 * 0.035, fy, 4, seed) * k;
                    let d = (n - 0.5) * 1.6 + 0.5 + 0.34 * (1.0 - yf) - 0.12 - 0.3 * yf * yf;
                    self.cloud.push(d);
                }
            }
            let fgs = [0, 0x1d222c, 0x272d39, 0x313847];
            let bgs = [0, 0x0d1016, 0x10131a, 0x13171f];
            let chs = [' ', '░', '▒', '▓'];
            for q in 0..=FLASH_LV as usize {
                let k = q as f32 / FLASH_LV as f32 * 0.55;
                for l in 1..4 {
                    self.cloud_cells[q][l] = Cell::new(chs[l], color::lerp(fgs[l], 0x6a7896, k), color::lerp(bgs[l], 0x2e3850, k));
                }
            }
            self.update_clouds(g, cx.t);
            self.next_event = cx.t + 3.85;
        }
        self.bolt.clear();
        self.bolt.reserve(rows as usize * 3 + 32);
        self.bolt_t = 99.0;

        // krople: daleka warstwa najliczniejsza
        let n = ((cols * rows) as usize / if self.storm { 42 } else { 75 }).max(4);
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
        if q != self.flash_q {
            self.flash_q = q;
            self.paint_bg(g, q);
        } else {
            self.layer.restore(g);
        }
        if self.storm {
            self.update_clouds(g, t);
        }

        // kierunek wiatru (z histerezą, żeby znak nie migał)
        let slope = self.slope(t);
        if self.slanted && slope.abs() < 0.16 {
            self.slanted = false;
        } else if !self.slanted && slope.abs() > 0.24 {
            self.slanted = true;
        }
        let ch = if !self.slanted {
            '|'
        } else if slope < 0.0 {
            '/'
        } else {
            '\\'
        };
        let colors = if self.storm { &RAIN_STORM } else { &RAIN_NIGHT };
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
        let sc = if storm { [0x6a7890, 0x4c5668, 0x323a48] } else { [0x6a84aa, 0x4b6082, 0x33425c] };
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
            let main = color::lerp(0xe8eeff, 0x8ea2cc, k);
            let side = color::lerp(0x9cb0d8, 0x4e5e80, k);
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
    Box::new(Blizzard { layer: Layer::new(), flakes: Vec::new() })
}

#[derive(Clone, Copy)]
struct Flake {
    x: f32,
    y: f32,
    z: u8,
    ch: char,
    ph: f32,
    sp: f32,
}

const BLIZ_COL: [u32; 3] = [0x394352, 0x6a788d, 0xa6b2c4];
const BLIZ_FALL: [f32; 3] = [2.4, 4.2, 6.6];
const BLIZ_WIND: [f32; 3] = [0.45, 0.72, 1.0];

struct Blizzard {
    layer: Layer,
    flakes: Vec<Flake>,
}

fn bliz_char(z: u8, rng: &mut Rng) -> char {
    match z {
        0 => rng.pick(&['·', '·', '.']),
        1 => rng.pick(&['+', '*', '·', '•']),
        _ => rng.pick(&['*', '*', '•', '+']),
    }
}

impl Effect for Blizzard {
    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (cols, rows) = (g.cols as i32, g.rows as i32);
        paint_vgrad(g, &[(0.0, 0x0a0e15), (0.6, 0x10141c), (1.0, 0x171c25)]);
        // zaspy na dole
        let seed = (cx.rng.next_u32() & 0xFFFF) as i32;
        let (top, deep) = (0x5a667a, 0x343d4d);
        for x in 0..cols {
            let n = fbm(x as f32 * 0.035, 0.5, 3, seed);
            let h = (rows as f32 * (0.025 + 0.07 * smoothstep(0.3, 0.7, n))).max(0.6);
            let full = h.floor() as i32;
            for k in 0..full {
                let c = color::lerp(top, deep, (full - 1 - k) as f32 / 4.0);
                g.set(x, rows - 1 - k, Cell::new(' ', c, c));
            }
            let part = h - full as f32;
            if part > 0.3 {
                let bg = g.get(x as usize, (rows - 1 - full).max(0) as usize).bg;
                g.set(x, rows - 1 - full, Cell::new(if part > 0.65 { '▄' } else { '▂' }, top, bg));
            }
        }
        self.layer.capture(g);
        let n = ((cols * rows) as usize / 48).max(6);
        self.flakes.clear();
        for i in 0..n {
            let r = i as f32 / n as f32;
            let z = if r < 0.45 {
                0
            } else if r < 0.8 {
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
        let gust = (15.0 + 8.0 * (t * 0.11).sin() + 30.0 * (noise2(t * 0.22, 7.1, 11) - 0.5)).clamp(3.0, 38.0);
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
            self.layer.put(g, f.x.floor() as i32, f.y.floor() as i32, f.ch, BLIZ_COL[z]);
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
    })
}

const WC_COL: [u32; 3] = [0x4c5a70, 0x8494ac, 0xc2cede];
const WC_FALL: [f32; 3] = [1.0, 1.6, 2.4];
const WC_ADD: [f32; 3] = [0.04, 0.08, 0.14];
const SNOW_TOP: u32 = 0xa6b5ca;
const SNOW_DEEP: u32 = 0x5a687f;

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
}

/// Sylwetka świerka (kolorem tła) z czapami śniegu na piętrach.
fn spruce(g: &mut Grid, cx: i32, base_y: i32, h: i32, col: u32, snow: u32) {
    let trunk = (h / 9).max(1);
    for y in base_y - trunk + 1..=base_y {
        g.set(cx, y, Cell::new(' ', col, col));
    }
    let crown = h - trunk;
    if crown <= 0 {
        return;
    }
    let tiers = (crown / 4).clamp(2, 6) as f32;
    let mut prev_w = -1i32;
    for r in 0..crown {
        let y = base_y - trunk - (crown - 1 - r);
        let p = (r as f32 + 0.5) / crown as f32;
        let tf = (p * tiers).fract();
        let w = (0.3 + p * crown as f32 * 0.42 * (0.5 + 0.5 * tf)).round() as i32;
        for x in cx - w..=cx + w {
            // brzegi piętra odsłonięte od góry – leży na nich śnieg
            let exposed = (x - cx).abs() > prev_w && r > 0;
            let c = if exposed && (x - cx).abs() > 0 { Cell::new('▀', snow, col) } else { Cell::new(' ', col, col) };
            g.set(x, y, c);
        }
        prev_w = w;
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
                let tex = 0.93 + 0.07 * (hash2(x, y) & 255) as f32 / 255.0;
                let c = color::scale(color::lerp(SNOW_TOP, SNOW_DEEP, (depth / 5.0).min(1.0)), tex);
                Cell::new(' ', c, c)
            } else if k == full && part > 0 {
                let ch = match part {
                    1 => '▁',
                    2 => '▂',
                    3 => '▃',
                    _ => '▄',
                };
                Cell::new(ch, SNOW_TOP, self.base[i].bg)
            } else {
                self.base[i]
            };
            self.layer.set_bg(g, i, c);
        }
    }
}

impl Effect for WinterCalm {
    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (cols, rows) = (g.cols as i32, g.rows as i32);
        paint_vgrad(g, &[(0.0, 0x04070e), (0.6, 0x0a1120), (1.0, 0x0e1828)]);
        let mut stars = std::mem::take(&mut self.stars);
        make_stars(g, &mut cx.rng, (cols * rows / 150) as usize, rows * 3 / 5, 0.75, &mut stars);
        // świerki: dalsze (jaśniejsze, niższe), potem bliższe
        let nt = (cols / 24).clamp(1, 16);
        for pass in 0..2 {
            for i in 0..nt {
                if cx.rng.chance(0.35) {
                    continue;
                }
                let x = ((i as f32 + cx.rng.range(0.1, 0.9)) * cols as f32 / nt as f32) as i32;
                let (h, col, snow) = if pass == 0 {
                    (rows as f32 * cx.rng.range(0.16, 0.3), 0x0a1220, 0x34405a)
                } else {
                    (rows as f32 * cx.rng.range(0.25, 0.45), 0x050a12, 0x46536c)
                };
                spruce(g, x, rows - 1, h as i32, col, snow);
            }
        }
        self.base.clear();
        self.base.extend_from_slice(&g.cells);
        self.layer.capture(g);
        // gwiazdy dopiero na warstwie (mrugają)
        self.stars = stars;
        // zaspy: nierówny limit wysokości z szumu
        let seed = (cx.rng.next_u32() & 0xFFFF) as i32;
        self.h.clear();
        self.hmax.clear();
        self.lvl.clear();
        for x in 0..cols {
            let n = smoothstep(0.3, 0.7, fbm(x as f32 * 0.03, 0.5, 3, seed));
            let m = rows as f32 * (0.06 + 0.12 * n) + 0.5;
            self.hmax.push(m);
            self.h.push(m * 0.45);
            self.lvl.push(-1);
        }
        for x in 0..cols {
            self.draw_col(g, x);
        }
        let n = ((cols * rows) as usize / 200).max(5);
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
                self.layer.put(g, f.x.floor() as i32, f.y.floor() as i32, f.ch, WC_COL[z]);
            }
            self.flakes[fi] = f;
        }
    }
}

// ===========================================================================
// Ocean
// ===========================================================================

pub fn ocean() -> Box<dyn Effect> {
    Box::new(Ocean { layer: Layer::new(), hz: 0, wave: Vec::new(), rowp: Vec::new(), stars: Vec::new() })
}

/// Parametry wiersza wody.
#[derive(Clone, Copy)]
struct WaterRow {
    w1: f32,
    w2: f32,
    ph: f32,
    bg: u32,
    gbg: u32,
    /// Zakres kolumn z odbiciem księżyca.
    gx0: i32,
    gx1: i32,
    fg: [u32; 4],
    gfg: [u32; 4],
}

struct Ocean {
    layer: Layer,
    /// Pierwszy wiersz wody (horyzont).
    hz: i32,
    /// sin/cos fazy przestrzennej dwóch fal dla każdej komórki wody.
    wave: Vec<[f32; 4]>,
    rowp: Vec<WaterRow>,
    stars: Vec<Star>,
}

const WAVE_CH: [char; 4] = [' ', '-', '~', '≈'];

impl Effect for Ocean {
    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (cols, rows) = (g.cols as i32, g.rows as i32);
        let hz = ((rows as f32 * 0.42).round() as i32).min(rows - 1).max(0);
        self.hz = hz;
        // niebo
        let den = (hz.max(2) - 1) as f32;
        for y in 0..hz {
            let c = gradient(&[(0.0, 0x03050b), (0.7, 0x080d1a), (1.0, 0x0d1424)], y as f32 / den);
            for x in 0..cols {
                g.set(x, y, Cell::new(' ', c, c));
            }
        }
        // księżyc z poświatą (wygładzone brzegi przez podpróbkowanie)
        let mx = cols as f32 * 0.7;
        let my = (hz as f32 * 0.36).max(1.0);
        let r = (rows as f32 * 0.085).max(1.2); // promień w "szerokościach komórki"
        let seed = (cx.rng.next_u32() & 0xFFFF) as i32;
        let moon = 0xd4d0bc;
        for y in 0..hz {
            for x in 0..cols {
                let dx = x as f32 + 0.5 - mx;
                let dy = (y as f32 + 0.5 - my) * ASPECT;
                let d = (dx * dx + dy * dy).sqrt();
                let i = (y * cols + x) as usize;
                if d < r * 3.5 {
                    let k = (1.0 - d / (r * 3.5)).powi(2) * 0.55;
                    let bg = color::lerp(g.cells[i].bg, 0x1e2434, k);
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
                        let shade = 0.84 + 0.16 * smoothstep(0.35, 0.65, fbm(x as f32 * 0.5, y as f32, 2, seed));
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
            let k1 = 0.26 / (0.08 + 0.92 * d);
            let k2 = k1 * 1.73;
            let p1 = cx.rng.range(0.0, 6.3);
            let p2 = cx.rng.range(0.0, 6.3);
            let bg = color::lerp(0x0b1324, 0x040910, d.powf(0.7));
            let near = d.powf(0.8);
            let fg = [
                bg,
                color::lerp(0x17233a, 0x223856, near),
                color::lerp(0x1d2d48, 0x33507a, near),
                color::lerp(0x26385a, 0x7c90ac, near),
            ];
            let gfg = [
                bg,
                color::lerp(0x3a3a3a, 0x6c6650, near),
                color::lerp(0x5a584e, 0xa49c7c, near),
                color::lerp(0x8a8670, 0xe0d8b4, near),
            ];
            let hw = 0.6 + d * r * 1.1 + cx.rng.range(0.0, 1.0 + d * 2.0);
            self.rowp.push(WaterRow {
                w1: 0.6 + 0.2 * d,
                w2: -0.45,
                ph: cx.rng.range(0.0, 6.3),
                bg,
                gbg: color::lerp(bg, 0x161a24, 0.6),
                gx0: (mx - hw).floor() as i32,
                gx1: (mx + hw).ceil() as i32,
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
        make_stars(g, &mut cx.rng, (cols * hz / 90).max(0) as usize, hz - 1, 0.85, &mut stars);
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
        for (ry, rp) in self.rowp.iter().enumerate() {
            let (s1t, c1t) = (rp.w1 * t).sin_cos();
            let (s2t, c2t) = (rp.w2 * t).sin_cos();
            // pasy fali przesuwające się ku patrzącemu
            let amp = 0.78 + 0.22 * (t * 0.35 - ry as f32 * 0.45 + rp.ph).sin();
            let y = self.hz + ry as i32;
            let row0 = ry * cols as usize;
            for x in 0..cols {
                let w = self.wave[row0 + x as usize];
                let h = 0.5 + amp * (0.31 * (w[0] * c1t + w[1] * s1t) + 0.19 * (w[2] * c2t + w[3] * s2t));
                let glint = x >= rp.gx0 && x <= rp.gx1;
                let th = if glint { [0.48, 0.6, 0.75] } else { [0.6, 0.73, 0.86] };
                let l = if h < th[0] {
                    0
                } else if h < th[1] {
                    1
                } else if h < th[2] {
                    2
                } else {
                    3
                };
                let (fg, bg) = if glint { (rp.gfg[l], rp.gbg) } else { (rp.fg[l], rp.bg) };
                let i = (y * cols + x) as usize;
                self.layer.set_bg(g, i, Cell::new(WAVE_CH[l], fg, bg));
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
        decay: 1,
        acc: 0.0,
        sparks: Vec::new(),
        spark_acc: 0.0,
        embers: Vec::new(),
        pal: [Cell::new(' ', 0, 0); FIRE_LV],
    })
}

/// Liczba poziomów palety ognia.
const FIRE_LV: usize = 25;
/// Maksymalna intensywność (stałoprzecinkowo: poziom × 16).
const FIRE_MAX: u16 = ((FIRE_LV - 1) * 16) as u16;
/// Częstotliwość kroków symulacji ognia (Hz) – niezależna od FPS.
const FIRE_HZ: f32 = 14.0;
const FIRE_CH: [char; FIRE_LV] = [
    ' ', ' ', '.', '.', ',', ':', ':', ';', '^', '^', '*', '*', '*', 'x', 'x', 's', 's', 'S', 'S', '#', '#', '$', '$', '@', '@',
];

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
    /// Intensywności ognia fw×fh (ostatni wiersz = źródło, niewidoczne).
    fire: Vec<u16>,
    /// Kolor tła sceny (poświata) pod obszarem ognia.
    glow: Vec<u32>,
    fw: i32,
    fh: i32,
    fx0: i32,
    fy0: i32,
    center: f32,
    half: f32,
    decay: u32,
    acc: f32,
    sparks: Vec<Spark>,
    spark_acc: f32,
    /// Żarzące się punkty na polanach (indeksy komórek).
    embers: Vec<(i32, i32, f32)>,
    pal: [Cell; FIRE_LV],
}

impl Campfire {
    /// Jeden krok algorytmu "doom fire".
    fn tick(&mut self, rng: &mut Rng, t: f32) {
        let (fw, fh) = (self.fw, self.fh);
        if fw <= 0 || fh < 2 {
            return;
        }
        let src = ((fh - 1) * fw) as usize;
        for x in 0..fw {
            let dx = (x as f32 + self.fx0 as f32 + 0.5 - self.center) / self.half;
            let base = (1.0 - dx * dx).max(0.0).sqrt();
            let flick = 0.45 + 0.55 * noise2(x as f32 * 0.35, t * 2.5, 17);
            let v = FIRE_MAX as f32 * base * flick * rng.range(0.75, 1.0);
            self.fire[src + x as usize] = v as u16;
        }
        let dmax = self.decay * 2 + 1;
        for y in 1..fh {
            for x in 0..fw {
                let s = (y * fw + x) as usize;
                let v = self.fire[s];
                let r = rng.next_u32();
                let nx = (x + [-1, 0, 0, 1][(r & 3) as usize]).clamp(0, fw - 1);
                let dec = ((r >> 2) % dmax) as u16;
                self.fire[((y - 1) * fw + nx) as usize] = v.saturating_sub(dec);
            }
        }
    }
}

impl Effect for Campfire {
    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (cols, rows) = (g.cols as i32, g.rows as i32);
        let log_rows = if rows >= 8 { 2 } else { 1 };
        let fh = ((rows as f32 * 0.42).round() as i32).min(rows - log_rows).max(1) + 1;
        let base_w = (fh as f32 * 1.6).max(3.0).min(cols as f32 * 0.8);
        let fw = (base_w as i32 + 2 * fh + 4).min(cols).max(1);
        self.fh = fh;
        self.fw = fw;
        self.center = cols as f32 * 0.5;
        self.half = base_w * 0.5;
        self.fx0 = ((cols - fw) / 2).max(0);
        // wiersz ekranu odpowiadający wierszowi 0 bufora (źródło chowa się za polanami)
        self.fy0 = rows - log_rows - (fh - 1);
        self.decay = ((FIRE_MAX as f32 / (0.62 * (fh - 1).max(1) as f32)) as u32).max(1);
        self.acc = 0.0;
        self.fire.clear();
        self.fire.resize((fw * fh) as usize, 0);

        // tło: ciemność z ciepłą poświatą wokół ogniska
        let (gx, gy) = (self.center, (rows - log_rows) as f32 - fh as f32 * 0.35);
        let rad = fh as f32 * 2.6 + 4.0;
        for y in 0..rows {
            for x in 0..cols {
                let dx = x as f32 + 0.5 - gx;
                let dy = (y as f32 + 0.5 - gy) * ASPECT;
                let k = (1.0 - (dx * dx + dy * dy).sqrt() / rad).max(0.0);
                let c = color::lerp(0x050304, 0x1e0c05, quant(k * k, 12));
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

        // polana: dwa kłody + kamienie
        let cxi = self.center as i32;
        let wlog = (base_w * 0.5) as i32;
        let bark = 0x4e2e18;
        let end = 0x6e4426;
        self.embers.clear();
        for (row, w) in [(rows - 1, wlog + 2), (rows - 2, wlog)].into_iter().take(log_rows as usize) {
            for x in cxi - w..=cxi + w {
                let ch = if x == cxi - w {
                    '('
                } else if x == cxi + w {
                    ')'
                } else if (x + row) % 3 == 0 {
                    '-'
                } else {
                    '='
                };
                let bg = g.get(x.clamp(0, cols - 1) as usize, row as usize).bg;
                g.set(x, row, Cell::new(ch, if ch == '(' || ch == ')' { end } else { bark }, bg));
                if ch != '(' && ch != ')' && cx.rng.chance(0.18) {
                    self.embers.push((x, row, cx.rng.range(0.0, 6.3)));
                }
            }
        }
        // kamienie wokół
        for side in [-1i32, 1] {
            let x0 = cxi + side * (wlog + 4);
            for k in 0..3 {
                let x = x0 + side * k * 2;
                let ch = if k == 1 { 'O' } else { 'o' };
                let bg = g.get(x.clamp(0, cols - 1) as usize, (rows - 1) as usize).bg;
                g.set(x, rows - 1, Cell::new(ch, 0x3c3632, bg));
            }
        }
        self.layer.capture(g);

        // paleta: czerń → czerwień → pomarańcz → żółć → biel (stonowana)
        let stops = [(0.0, 0x000000), (0.2, 0x3c0c04), (0.42, 0x8c2206), (0.62, 0xc8500c), (0.8, 0xe69a2c), (0.93, 0xf2cf70), (1.0, 0xf8ecc0)];
        for (l, p) in self.pal.iter_mut().enumerate() {
            let v = l as f32 / (FIRE_LV - 1) as f32;
            let fg = gradient(&stops, v);
            *p = Cell::new(FIRE_CH[l], fg, color::scale(fg, 0.28));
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

        // ogień (bez wiersza źródła)
        let (cols, rows) = (self.layer.cols, self.layer.rows);
        for y in 0..self.fh - 1 {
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
                    Cell::new(p.ch, p.fg, if l >= 9 { p.bg } else { glow })
                };
                self.layer.set_bg(g, (sy * cols + sx) as usize, c);
            }
        }

        // żar na polanach
        for &(x, y, ph) in &self.embers {
            let b = quant(0.5 + 0.5 * (t * 1.7 + ph).sin() * noise2(t * 0.8, ph * 3.0, 5), 3);
            if b > 0.4 {
                self.layer.put(g, x, y, if b > 0.8 { '*' } else { '·' }, color::lerp(0x6a1a06, 0xe8782a, b));
            }
        }

        // iskry
        self.spark_acc += dt * 2.6;
        while self.spark_acc >= 1.0 {
            self.spark_acc -= 1.0;
            if let Some(s) = self.sparks.iter_mut().find(|s| !s.on) {
                *s = Spark {
                    x: self.center + cx.rng.range(-self.half * 0.6, self.half * 0.6),
                    y: (self.fy0 as f32 + self.fh as f32 * 0.55).max(0.0),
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
            let c = color::lerp(0xffd27a, 0x5a1404, quant(a, 6));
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
    Box::new(Meadow { layer: Layer::new(), top: Vec::new(), flowers: Vec::new(), stars: Vec::new() })
}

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
}

/// Wychylenie trawy: fala wiatru przesuwająca się po łące + porywy.
#[inline]
fn grass_lean(x: f32, t: f32) -> f32 {
    let env = 0.25 + 0.75 * noise2(x * 0.014 - t * 0.2, t * 0.03, 31);
    0.16 + 0.62 * env * (x * 0.05 - t * 1.0).sin() + 0.18 * (x * 0.15 - t * 1.9 + 0.7).sin()
}

impl Effect for Meadow {
    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (cols, rows) = (g.cols as i32, g.rows as i32);
        let zone = (rows / 3).max(2).min(rows);
        let gz = rows - zone;
        paint_vgrad(g, &[(0.0, 0x04050c), (0.45, 0x090b18), (0.68, 0x141224), (1.0, 0x1a1420)]);
        let mut stars = std::mem::take(&mut self.stars);
        make_stars(g, &mut cx.rng, (cols * gz / 120).max(0) as usize, gz * 2 / 3, 0.8, &mut stars);
        self.stars = stars;
        // daleki pagórek na horyzoncie
        let seed = (cx.rng.next_u32() & 0xFFFF) as i32;
        for x in 0..cols {
            let hh = (fbm(x as f32 * 0.02, 0.3, 3, seed) * rows as f32 * 0.12) as i32;
            for y in (gz - hh).max(0)..gz.min(rows) {
                g.set(x, y, Cell::new(' ', 0x0a0c14, 0x0a0c14));
            }
        }
        // trawa: wysokość źdźbła per kolumna (kępy z szumu + losowość)
        let body = ['|', '|', '|', '\'', ',', ';', '/', '\\', ' ', '|', '!'];
        self.top.clear();
        for x in 0..cols {
            let n = noise2(x as f32 * 0.08, 1.5, seed + 1);
            let bh = (zone as f32 * (0.3 + 0.45 * n + 0.25 * cx.rng.f32())).round() as i32;
            let top = (rows - bh.max(1)).max(gz).min(rows - 1);
            self.top.push(top);
            for y in top..rows {
                let k = y - top;
                let depth = (y - gz) as f32 / zone as f32;
                let bright = (1.0 - depth * 0.75 - (k as f32 * 0.06).min(0.3)).max(0.08);
                let fg = color::lerp(0x0b1a0d, 0x3d6a34, bright);
                let bg = color::lerp(0x060b07, 0x0a120a, 1.0 - depth);
                let ch = if k < 3 { '|' } else { cx.rng.pick(&body) };
                g.set(x, y, Cell::new(ch, fg, bg));
            }
        }
        self.layer.capture(g);
        // kwiaty na wyższych źdźbłach
        let pal = [0xc06878, 0xd0b048, 0x9474c4, 0xc8c8d2, 0xc87a44, 0xd890b0];
        self.flowers.clear();
        let nf = (cols / 7).max(1);
        for _ in 0..nf {
            let x = cx.rng.below(cols as usize) as i32;
            let top = self.top[x as usize];
            if top - 1 < gz - 1 || rows - top < zone / 2 {
                continue;
            }
            let ch = cx.rng.pick(&['*', 'o', '•', '@', '°', '*']);
            self.flowers.push(Flower { x, y: top - 1, ch, c: color::scale(cx.rng.pick(&pal), cx.rng.range(0.7, 0.95)) });
        }
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let t = cx.t;
        self.layer.restore(g);
        twinkle(&mut self.stars, &mut self.layer, g, t);
        let (cols, rows) = (self.layer.cols, self.layer.rows);
        for x in 0..cols {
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
    Box::new(Fireflies { layer: Layer::new(), flies: Vec::new(), stars: Vec::new(), ymin: 0.0, ymax: 0.0 })
}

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
    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (cols, rows) = (g.cols as i32, g.rows as i32);
        paint_vgrad(g, &[(0.0, 0x04060b), (0.6, 0x080d12), (1.0, 0x0c1614)]);
        let mut stars = std::mem::take(&mut self.stars);
        make_stars(g, &mut cx.rng, (cols * rows / 400) as usize, rows / 2, 0.55, &mut stars);
        self.stars = stars;
        // dwie warstwy lasu: dalsza (jaśniejsza) i bliższa (prawie czarna)
        let mut trees: Vec<(f32, f32, f32, bool)> = Vec::new();
        for (layer_i, (base, hmin, hmax, col)) in [(0.74f32, 0.1f32, 0.22f32, 0x08100f), (0.86, 0.12, 0.3, 0x030605)].into_iter().enumerate() {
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
            if b > 0.55 {
                let (x, y) = (f.x.floor() as i32, f.y.floor() as i32);
                for (dx, k) in [(-1, 0.35f32), (1, 0.35), (0, 0.6)] {
                    if let Some(i) = self.layer.idx(x + dx, y) {
                        let bg = color::lerp(self.layer.bg[i].bg, 0x2a3a12, (b - 0.45) * k);
                        let c = g.cells[i];
                        self.layer.put_cell(g, x + dx, y, Cell::new(c.ch, c.fg, bg));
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
            self.layer.put_over(g, f.x.floor() as i32, f.y.floor() as i32, ch, color::lerp(0x2c3a12, 0xd4ee6c, b));
        }
    }
}

// ===========================================================================
// Mgła
// ===========================================================================

pub fn fog() -> Box<dyn Effect> {
    Box::new(Fog { tex: Vec::new(), scene: Vec::new(), lv: Vec::new(), cols: 0, rows: 0, cursor: 0.0, acc: 0.0 })
}

const FOG_TW: usize = 256;
const FOG_TH: usize = 128;
const FOG_LV: usize = 8;
const FOG_CH: [char; FOG_LV] = [' ', ' ', '.', '.', ':', '░', '░', '▒'];
/// Ile razy na sekundę odświeżana jest cała mgła (rozłożone na klatki).
const FOG_HZ: f32 = 6.0;

struct Fog {
    tex: Vec<f32>,
    /// Kolor tła sceny (niebo, sylwetki).
    scene: Vec<u32>,
    /// Bieżący poziom mgły w komórce.
    lv: Vec<u8>,
    cols: i32,
    rows: i32,
    cursor: f32,
    acc: f32,
}

impl Fog {
    fn update_row(&mut self, g: &mut Grid, y: i32, t: f32) {
        let yf = y as f32 / self.rows.max(1) as f32;
        let low = 0.3 + 0.7 * yf.powf(0.8);
        for x in 0..self.cols {
            let a = tex_sample(&self.tex, FOG_TW, FOG_TH, x as f32 * 0.42 + t * 0.45, y as f32 * 0.84 + t * 0.06);
            let b = tex_sample(&self.tex, FOG_TW, FOG_TH, x as f32 * 0.9 - t * 0.3 + 97.0, y as f32 * 1.8 + 41.0 - t * 0.04);
            let v = smoothstep(0.36, 0.66, a * 0.65 + b * 0.35) * low;
            let l = ((v * (FOG_LV - 1) as f32).round() as usize).min(FOG_LV - 1);
            let i = (y * self.cols + x) as usize;
            if self.lv[i] as usize != l {
                self.lv[i] = l as u8;
                let k = l as f32 / (FOG_LV - 1) as f32;
                let bg = color::lerp(self.scene[i], 0x262a30, k * 0.45);
                let fg = color::lerp(0x23272c, 0x666c74, k);
                g.cells[i] = Cell::new(FOG_CH[l], fg, bg);
            }
        }
    }
}

impl Effect for Fog {
    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (cols, rows) = (g.cols as i32, g.rows as i32);
        self.cols = cols;
        self.rows = rows;
        paint_vgrad(g, &[(0.0, 0x07090c), (0.7, 0x0e1115), (1.0, 0x111418)]);
        // sylwetki drzew we mgle: dwie warstwy
        let mut trees: Vec<(f32, f32, f32, bool)> = Vec::new();
        for (base, hmax, col) in [(0.8f32, 0.3f32, 0x0c0f12), (0.93, 0.4, 0x07090b)] {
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
        self.cursor = 0.0;
        self.acc = 0.0;
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        // odświeżamy kolejne wiersze po trochu – mgła i tak płynie bardzo wolno
        self.acc += cx.dt * FOG_HZ * self.rows as f32;
        let n = (self.acc.floor() as i32).min(self.rows);
        self.acc -= n as f32;
        for _ in 0..n {
            let y = self.cursor as i32 % self.rows.max(1);
            self.update_row(g, y, cx.t);
            self.cursor = ((y + 1) % self.rows.max(1)) as f32;
        }
    }
}

// ===========================================================================
// Jesienne liście
// ===========================================================================

pub fn autumn_leaves() -> Box<dyn Effect> {
    Box::new(Autumn { layer: Layer::new(), leaves: Vec::new(), pile: Vec::new(), pmax: Vec::new() })
}

const LEAF_PAL: [u32; 7] = [0xb85a1c, 0xa03820, 0xc89028, 0x80542a, 0xb07020, 0x8c2c1a, 0xc0a038];
const LEAF_FACE: [char; 4] = ['&', '@', '%', '*'];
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
}

fn new_leaf(rng: &mut Rng, cols: f32, y: f32) -> Leaf {
    Leaf {
        x0: rng.range(-4.0, cols + 4.0),
        y,
        vy: rng.range(1.5, 3.2),
        amp: rng.range(1.2, 4.5),
        w: rng.range(0.8, 1.6),
        ph: rng.range(0.0, 6.3),
        face: rng.pick(&LEAF_FACE),
        c: rng.pick(&LEAF_PAL),
        tumble: rng.chance(0.25),
    }
}

impl Autumn {
    /// Dokłada liść na kupkę w kolumnie x.
    fn add_to_pile(&mut self, g: &mut Grid, x: i32, ch: char, c: u32, shade: f32) {
        let xi = x as usize;
        let y = self.layer.rows - 1 - self.pile[xi];
        if let Some(i) = self.layer.idx(x, y) {
            let bg = self.layer.bg[i].bg;
            self.layer.set_bg(g, i, Cell::new(ch, color::scale(c, shade), bg));
            self.pile[xi] += 1;
        }
    }
}

impl Effect for Autumn {
    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (cols, rows) = (g.cols as i32, g.rows as i32);
        paint_vgrad(g, &[(0.0, 0x0b080e), (0.6, 0x120c10), (1.0, 0x181010)]);
        self.layer.capture(g);
        // kupka liści: nierówny limit z szumu, na start do połowy
        let seed = (cx.rng.next_u32() & 0xFFFF) as i32;
        self.pile.clear();
        self.pmax.clear();
        let pile_ch = ['&', '@', '%', '*', '~', ',', '&', '%'];
        for x in 0..cols {
            let n = smoothstep(0.3, 0.7, fbm(x as f32 * 0.04, 2.5, 3, seed));
            let m = ((rows as f32 * (0.03 + 0.08 * n)).round() as i32).max(1).min(rows - 1);
            self.pmax.push(m);
            self.pile.push(0);
            let start = (m as f32 * cx.rng.range(0.4, 0.7)).round() as i32;
            for k in 0..start {
                let ch = cx.rng.pick(&pile_ch);
                let c = cx.rng.pick(&LEAF_PAL);
                let shade = 0.35 + 0.35 * (k + 1) as f32 / start as f32;
                self.add_to_pile(g, x, ch, c, shade);
            }
        }
        let n = ((cols * rows) as usize / 320).max(3);
        self.leaves.clear();
        for _ in 0..n {
            let y = cx.rng.range(-(rows as f32), rows as f32 * 0.9);
            self.leaves.push(new_leaf(&mut cx.rng, cols as f32, y));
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
                    self.add_to_pile(g, xi, l.face, l.c, 0.72);
                }
                let y = -cx.rng.range(1.0, 6.0);
                l = new_leaf(&mut cx.rng, cols as f32, y);
            } else {
                self.layer.put(g, xi, yi, ch, l.c);
            }
            self.leaves[li] = l;
        }
    }
}
