//! Tapety: Kosmos.

#![allow(unused_imports)]

use super::*;
use crate::color;
use crate::grid::{Cell, Grid};
use std::f32::consts::{PI, TAU};

// ===========================================================================
// Wspólne narzędzia
// ===========================================================================

/// Płynny próg (smoothstep).
#[inline]
fn smooth(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// `fbm` bez szwu w osi x (okres `p`) – do tekstur owiniętych wokół kuli/dysku.
fn fbm_wrap(x: f32, y: f32, p: f32, oct: u32, seed: i32) -> f32 {
    let x = x.rem_euclid(p);
    let a = fbm(x, y, oct, seed);
    let b = fbm(x - p, y, oct, seed);
    let n = a + (b - a) * (x / p);
    // mieszanie dwóch próbek spłaszcza kontrast – przywróć go
    (0.5 + (n - 0.5) * 1.4).clamp(0.0, 1.0)
}

/// Znak kreski dla kierunku ruchu (dx, dy w komórkach).
fn dir_char(dx: f32, dy: f32) -> char {
    let a = (dy * ASPECT).atan2(dx).to_degrees().rem_euclid(180.0);
    // '\\' i '/' w komórce 1×2 leżą pod kątem ok. 63°
    if !(30.0..150.0).contains(&a) {
        '-'
    } else if a < 78.0 {
        '\\'
    } else if a < 102.0 {
        '|'
    } else {
        '/'
    }
}

// ---------------------------------------------------------------------------
// Niebo: statyczne tło + migoczące gwiazdy
// ---------------------------------------------------------------------------

const STAR_LV: f32 = 10.0;

#[derive(Clone, Copy)]
struct Star {
    idx: u32,
    b: f32,
    amp: f32,
    sp: f32,
    ph: f32,
    tint: u32,
    ch: char,
    lvl: u8,
}

impl Star {
    /// Skwantowany poziom jasności w chwili `t`.
    #[inline]
    fn level(&self, t: f32) -> u8 {
        // dwie sinusoidy o niewspółmiernych częstotliwościach – mniej regularne migotanie
        let w = 0.5 + 0.3 * (t * self.sp + self.ph).sin() + 0.2 * (t * self.sp * 2.71 + self.ph * 1.7).sin();
        (self.b * (1.0 - self.amp * w) * (STAR_LV - 1.0)).round().max(0.0) as u8
    }
}

/// `bg` – tło bez gwiazd, `cur` – tło z gwiazdami (stąd przywracamy komórki
/// po przelocie ruchomych obiektów).
#[derive(Default)]
struct Sky {
    cols: usize,
    rows: usize,
    bg: Vec<Cell>,
    cur: Vec<Cell>,
    stars: Vec<Star>,
}

impl Sky {
    /// Tło z pionowym gradientem, bez gwiazd.
    fn reset(&mut self, g: &Grid, top: u32, bottom: u32) {
        self.cols = g.cols;
        self.rows = g.rows;
        self.bg.clear();
        self.stars.clear();
        let h = g.rows.saturating_sub(1).max(1) as f32;
        for y in 0..g.rows {
            let c = color::lerp(top, bottom, y as f32 / h);
            self.bg.extend(std::iter::repeat(Cell::new(' ', c, c)).take(g.cols));
        }
        self.cur.clear();
        self.cur.extend_from_slice(&self.bg);
    }

    /// Rozsiewa ok. `n` gwiazd tam, gdzie `ok(x, y)` (najjaśniejsze mają `max_b`).
    fn scatter(&mut self, rng: &mut Rng, n: usize, max_b: f32, ok: impl Fn(usize, usize) -> bool) {
        if self.cols == 0 || self.rows == 0 {
            return;
        }
        let mut taken = vec![false; self.cols * self.rows];
        for s in &self.stars {
            taken[s.idx as usize] = true;
        }
        for _ in 0..n {
            let (x, y) = (rng.below(self.cols), rng.below(self.rows));
            let i = y * self.cols + x;
            if taken[i] || !ok(x, y) {
                continue;
            }
            taken[i] = true;
            let r = rng.f32();
            let (ch, b) = if r < 0.42 {
                ('.', rng.range(0.4, 0.62))
            } else if r < 0.74 {
                ('·', rng.range(0.45, 0.72))
            } else if r < 0.88 {
                ('+', rng.range(0.5, 0.75))
            } else if r < 0.965 {
                ('*', rng.range(0.62, 0.88))
            } else {
                ('✦', rng.range(0.75, 1.0))
            };
            let tint = rng.pick(&[0xffffff, 0xf4f6ff, 0xd4e0ff, 0xbcd0ff, 0xffefd4, 0xffdcb8]);
            self.stars.push(Star {
                idx: i as u32,
                b: b * max_b,
                amp: rng.range(0.12, 0.5),
                sp: rng.range(0.5, 2.4),
                ph: rng.range(0.0, TAU),
                tint,
                ch,
                lvl: 0,
            });
        }
    }

    #[inline]
    fn star_cell(&self, s: &Star) -> Cell {
        let bgc = self.bg[s.idx as usize].bg;
        Cell::new(s.ch, color::lerp(bgc, s.tint, s.lvl as f32 / (STAR_LV - 1.0)), bgc)
    }

    /// Składa tło z gwiazdami i rysuje całość.
    fn draw(&mut self, g: &mut Grid, t: f32) {
        self.cur.clear();
        self.cur.extend_from_slice(&self.bg);
        for i in 0..self.stars.len() {
            self.stars[i].lvl = self.stars[i].level(t);
            let c = self.star_cell(&self.stars[i]);
            self.cur[self.stars[i].idx as usize] = c;
        }
        if g.cells.len() == self.cur.len() {
            g.cells.copy_from_slice(&self.cur);
        }
    }

    /// Migotanie: przerysowuje tylko gwiazdy, których poziom jasności się zmienił.
    fn twinkle(&mut self, g: &mut Grid, t: f32) {
        for i in 0..self.stars.len() {
            let l = self.stars[i].level(t);
            if l != self.stars[i].lvl {
                self.stars[i].lvl = l;
                let c = self.star_cell(&self.stars[i]);
                let idx = self.stars[i].idx as usize;
                self.cur[idx] = c;
                g.cells[idx] = c;
            }
        }
    }

    #[inline]
    fn restore(&self, g: &mut Grid, idx: usize) {
        g.cells[idx] = self.cur[idx];
    }
}

// ---------------------------------------------------------------------------
// Meteory: głowa + gasnący ślad iskier (bufor cykliczny)
// ---------------------------------------------------------------------------

const MET_COOL: [(f32, u32); 5] = [(0.0, 0x1a1c4a), (0.3, 0x34548e), (0.55, 0x7ca2e0), (0.8, 0xd6e6ff), (1.0, 0xffffff)];
const MET_WARM: [(f32, u32); 5] = [(0.0, 0x34120a), (0.3, 0x7e3c18), (0.55, 0xd88c40), (0.8, 0xffdc9c), (1.0, 0xfffcf0)];

#[derive(Clone, Copy, Default)]
struct Spark {
    idx: u32,
    t0: f32,
    heat: f32,
    ch: char,
    warm: bool,
    live: bool,
}

/// Ślady meteorów: komórki zapalone przez przelatującą głowę, gasnące wykładniczo.
#[derive(Default)]
struct Trails {
    buf: Vec<Spark>,
    head: usize,
    tau: f32,
}

impl Trails {
    fn reset(&mut self, cap: usize, tau: f32) {
        self.buf.clear();
        self.buf.resize(cap.max(1), Spark::default());
        self.head = 0;
        self.tau = tau;
    }

    fn push(&mut self, g: &mut Grid, sky: &Sky, s: Spark) {
        let old = self.buf[self.head];
        if old.live {
            sky.restore(g, old.idx as usize);
        }
        self.buf[self.head] = s;
        self.head = (self.head + 1) % self.buf.len();
    }

    #[inline]
    fn heat(&self, s: &Spark, t: f32) -> f32 {
        s.heat * (-(t - s.t0).max(0.0) / self.tau).exp()
    }

    fn update(&mut self, g: &mut Grid, sky: &Sky, t: f32) {
        let n = self.buf.len();
        // 1) wygaszone – przywróć tło
        for k in 0..n {
            let i = (self.head + k) % n;
            let s = self.buf[i];
            if s.live && self.heat(&s, t) < 0.05 {
                self.buf[i].live = false;
                sky.restore(g, s.idx as usize);
            }
        }
        // 2) żywe – od najstarszych (nowsze na wierzchu)
        for k in 0..n {
            let s = self.buf[(self.head + k) % n];
            if !s.live {
                continue;
            }
            let v = quant(self.heat(&s, t), 12);
            let idx = s.idx as usize;
            let bgc = sky.cur[idx].bg;
            let pal: &[(f32, u32)] = if s.warm { &MET_WARM } else { &MET_COOL };
            let fg = color::lerp(bgc, gradient(pal, v), (v / 0.2).min(1.0));
            let ch = if v > 0.42 {
                s.ch
            } else if v > 0.18 {
                '·'
            } else {
                '.'
            };
            g.cells[idx] = Cell::new(ch, fg, bgc);
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Meteor {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    age: f32,
    life: f32,
    heat: f32,
    ch: char,
    warm: bool,
    live: bool,
    last: i32,
}

impl Meteor {
    /// `ang` – kierunek w przestrzeni wizualnej (radiany, y w dół), `speed` w kolumnach/s.
    fn new(x: f32, y: f32, ang: f32, speed: f32, life: f32, heat: f32, warm: bool) -> Meteor {
        let (vx, vy) = (ang.cos() * speed, ang.sin() * speed / ASPECT);
        Meteor { x, y, vx, vy, age: 0.0, life, heat, ch: dir_char(vx, vy), warm, live: true, last: -1 }
    }

    /// Obwiednia jasności: szybkie rozbłyśnięcie, wolniejsze wygasanie.
    #[inline]
    fn env(&self, age: f32) -> f32 {
        let a = (age / (0.1 * self.life).max(1e-3)).min(1.0);
        let b = ((self.life - age) / (0.45 * self.life).max(1e-3)).clamp(0.0, 1.0);
        a * b
    }

    #[inline]
    fn blocked(ground: &[u16], x: i32, y: i32) -> bool {
        !ground.is_empty() && y >= ground[x as usize] as i32
    }

    /// Przesuwa meteor, zapalając każdą mijaną komórkę (niezależnie od FPS).
    fn advance(&mut self, dt: f32, t: f32, g: &mut Grid, sky: &Sky, trails: &mut Trails, ground: &[u16]) {
        if !self.live {
            return;
        }
        let (cols, rows) = (g.cols as i32, g.rows as i32);
        let dist = (self.vx * dt).abs().max((self.vy * dt).abs());
        let n = (dist / 0.5).ceil().clamp(1.0, 400.0) as i32;
        for k in 1..=n {
            let f = k as f32 / n as f32;
            let (x, y) = (self.x + self.vx * dt * f, self.y + self.vy * dt * f);
            let (ix, iy) = (x.floor() as i32, y.floor() as i32);
            if ix < 0 || iy < 0 || ix >= cols || iy >= rows || Self::blocked(ground, ix, iy) {
                continue;
            }
            let idx = iy * cols + ix;
            if idx == self.last {
                continue;
            }
            self.last = idx;
            let e = self.env(self.age + dt * f);
            if e > 0.02 {
                let s = Spark { idx: idx as u32, t0: t - dt * (1.0 - f), heat: self.heat * e, ch: self.ch, warm: self.warm, live: true };
                trails.push(g, sky, s);
            }
        }
        self.x += self.vx * dt;
        self.y += self.vy * dt;
        self.age += dt;
        let m = 40.0;
        if self.age >= self.life || self.x < -m || self.x > cols as f32 + m || self.y > rows as f32 + m {
            self.live = false;
        }
    }

    fn draw_head(&self, g: &mut Grid, sky: &Sky, ground: &[u16]) {
        if !self.live {
            return;
        }
        let e = self.env(self.age);
        let (ix, iy) = (self.x.floor() as i32, self.y.floor() as i32);
        if e < 0.3 || ix < 0 || iy < 0 || ix >= g.cols as i32 || iy >= g.rows as i32 || Self::blocked(ground, ix, iy) {
            return;
        }
        let idx = iy as usize * g.cols + ix as usize;
        let bgc = sky.cur[idx].bg;
        let v = quant(self.heat * e, 6);
        let fg = color::lerp(bgc, if self.warm { 0xfff4dc } else { 0xf2f6ff }, 0.35 + 0.65 * v);
        g.cells[idx] = Cell::new(if v > 0.75 { '✦' } else { '*' }, fg, bgc);
    }
}

// ===========================================================================
// Gwiaździste niebo
// ===========================================================================

#[derive(Default)]
struct StarrySky {
    sky: Sky,
    trails: Trails,
    met: Meteor,
    next: f32,
}

impl Effect for StarrySky {
    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (w, h) = (g.cols, g.rows);
        self.sky.reset(g, 0x01020a, 0x060917);
        // Droga Mleczna: ukośny pas, gęstość z szumu, ciemna szczelina pyłowa
        let (x0, y0) = (0.0, h as f32 * ASPECT * 0.95);
        let (lx, ly) = (w as f32, -(h as f32) * ASPECT * 0.9);
        let len = (lx * lx + ly * ly).sqrt().max(1.0);
        let (nx, ny) = (-ly / len, lx / len);
        let half = (h as f32 * ASPECT * 0.17).max(2.0);
        let mut band = vec![0f32; w * h];
        for y in 0..h {
            for x in 0..w {
                let (px, py) = (x as f32 + 0.5 - x0, (y as f32 + 0.5) * ASPECT - y0);
                let along = (px * lx + py * ly) / len;
                let wob = (noise2(along * 0.015, 3.0, 5) - 0.5) * half * 1.2;
                let d = (px * nx + py * ny + wob) / half;
                let core = (-d * d).exp();
                let clump = fbm(x as f32 * 0.08, y as f32 * 0.16, 4, 6);
                let rift = smooth(0.05, 0.4, (d + 0.1 + (noise2(along * 0.04, 1.0, 8) - 0.5) * 0.6).abs());
                band[y * w + x] = (core * (0.25 + 1.3 * (clump - 0.3)).max(0.0) * (0.35 + 0.65 * rift)).clamp(0.0, 1.0);
            }
        }
        for (i, &v) in band.iter().enumerate() {
            if v < 0.05 {
                continue;
            }
            let b0 = self.sky.bg[i].bg;
            let bg = color::lerp(b0, 0x14163a, quant(v, 8) * 0.7);
            let p = (hash2(i as i32, 77) & 0xFFFF) as f32 / 65535.0;
            let ch = if p < v * 0.22 {
                ':'
            } else if p < v * 0.5 {
                '·'
            } else if p < v * 0.85 {
                '.'
            } else {
                ' '
            };
            let fg = color::lerp(bg, 0x7a80b0, 0.25 + 0.5 * quant(v, 6));
            self.sky.bg[i] = Cell::new(ch, fg, bg);
        }
        // gwiazdy – gęściej w paśmie
        let n = w * h / 16 + 4;
        self.sky.scatter(&mut cx.rng, n, 0.95, |x, y| {
            let p = (hash2(x as i32, y as i32 + 999) & 0xFF) as f32 / 255.0;
            p < 0.4 + 0.6 * band[y * w + x]
        });
        self.trails.reset(256, 0.2);
        self.met = Meteor::default();
        self.next = cx.rng.range(3.0, 8.0);
        self.sky.draw(g, cx.t);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        self.sky.twinkle(g, cx.t);
        self.next -= cx.dt;
        if self.next <= 0.0 && !self.met.live {
            let r = &mut cx.rng;
            let (x, y) = (r.range(0.15, 0.9) * g.cols as f32, r.range(0.0, 0.45) * g.rows as f32);
            let ang = if r.chance(0.5) { r.range(0.6, 1.05) } else { PI - r.range(0.6, 1.05) };
            self.met = Meteor::new(x, y, ang, r.range(60.0, 90.0), r.range(0.5, 0.9), r.range(0.8, 1.0), r.chance(0.2));
            self.next = r.range(7.0, 18.0);
        }
        self.met.advance(cx.dt, cx.t, g, &self.sky, &mut self.trails, &[]);
        self.trails.update(g, &self.sky, cx.t);
        self.met.draw_head(g, &self.sky, &[]);
    }
}

pub fn starry_sky() -> Box<dyn Effect> {
    Box::new(StarrySky::default())
}

// ===========================================================================
// Hiperprzestrzeń
// ===========================================================================

#[derive(Clone, Copy, Default)]
struct HStar {
    x: f32,
    y: f32,
    z: f32,
}

const HYP_PAL: [(f32, u32); 5] = [(0.0, 0x101a3a), (0.3, 0x2c4a8a), (0.6, 0x6e98dc), (0.85, 0xc4dcff), (1.0, 0xf4f8ff)];

#[derive(Default)]
struct Hyperspace {
    stars: Vec<HStar>,
    bg: Vec<Cell>,
    drawn: Vec<u32>,
    cols: usize,
    rows: usize,
    wx: f32,
    wy: f32,
}

impl Hyperspace {
    const SPEED: f32 = 0.26;
    const TRAIL: f32 = 0.075;

    fn spawn(&self, rng: &mut Rng, z: f32) -> HStar {
        let (mut x, mut y) = (0.0, 0.0);
        for _ in 0..8 {
            x = rng.range(-self.wx, self.wx);
            y = rng.range(-self.wy, self.wy);
            // nie w samym środku – tam gwiazdy prawie się nie ruszają
            if (x / self.wx).powi(2) + (y / self.wy).powi(2) > 0.006 {
                break;
            }
        }
        HStar { x, y, z }
    }

    #[inline]
    fn proj(&self, x: f32, y: f32, z: f32) -> (f32, f32) {
        (self.cols as f32 * 0.5 + x / z, self.rows as f32 * 0.5 + y / (z * ASPECT))
    }
}

impl Effect for Hyperspace {
    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        self.cols = g.cols;
        self.rows = g.rows;
        // gwiazdy rodzą się blisko środka i rozlatują na boki
        self.wx = g.cols as f32 * 0.16;
        self.wy = g.rows as f32 * ASPECT * 0.16;
        // tło: delikatna poświata w środku (cel skoku)
        self.bg.clear();
        let s = (g.cols as f32).min(g.rows as f32 * ASPECT).max(1.0) * 0.5;
        for y in 0..g.rows {
            for x in 0..g.cols {
                let dx = x as f32 + 0.5 - g.cols as f32 * 0.5;
                let dy = (y as f32 + 0.5 - g.rows as f32 * 0.5) * ASPECT;
                let r = (dx * dx + dy * dy).sqrt() / s;
                let c = color::lerp(0x000004, 0x08102a, quant((1.0 - r / 1.6).max(0.0).powi(3), 12));
                self.bg.push(Cell::new(' ', c, c));
            }
        }
        g.cells.copy_from_slice(&self.bg);
        let n = (g.cols * g.rows / 90).clamp(12, 800);
        self.stars.clear();
        for _ in 0..n {
            let z = cx.rng.range(0.06, 1.0);
            let s = self.spawn(&mut cx.rng, z);
            self.stars.push(s);
        }
        self.drawn.clear();
        self.drawn.reserve(g.cols * g.rows);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        for &i in &self.drawn {
            g.cells[i as usize] = self.bg[i as usize];
        }
        self.drawn.clear();
        let (cols, rows) = (self.cols as i32, self.rows as i32);
        let maxlen = (self.cols as f32 * 0.28).max(2.0);
        for k in 0..self.stars.len() {
            let mut s = self.stars[k];
            s.z -= Self::SPEED * cx.dt;
            let (mut hx, mut hy) = self.proj(s.x, s.y, s.z.max(0.01));
            if s.z < 0.03 || hx < -2.0 || hy < -2.0 || hx > cols as f32 + 2.0 || hy > rows as f32 + 2.0 {
                let z = cx.rng.range(0.9, 1.0);
                s = self.spawn(&mut cx.rng, z);
                (hx, hy) = self.proj(s.x, s.y, s.z);
            }
            self.stars[k] = s;
            let (mut tx, mut ty) = self.proj(s.x, s.y, s.z + Self::TRAIL);
            let (dx, dy) = (hx - tx, hy - ty);
            let len = dx.abs().max(dy.abs());
            if len > maxlen {
                tx = hx - dx * maxlen / len;
                ty = hy - dy * maxlen / len;
            }
            let b = (0.22 + 0.9 * (1.0 - s.z).max(0.0).powf(0.8)).min(1.0);
            let n = (hx - tx).abs().max((hy - ty).abs()).round() as i32;
            let dch = dir_char(dx, dy);
            for j in 0..=n {
                let f = if n == 0 { 1.0 } else { j as f32 / n as f32 };
                let (x, y) = ((tx + (hx - tx) * f) as i32, (ty + (hy - ty) * f) as i32);
                if x < 0 || y < 0 || x >= cols || y >= rows {
                    continue;
                }
                let idx = (y * cols + x) as usize;
                let v = quant(b * (0.2 + 0.8 * f), 10);
                let ch = if n == 0 {
                    if v < 0.35 {
                        '.'
                    } else if v < 0.7 {
                        '·'
                    } else {
                        '*'
                    }
                } else if j == n && v > 0.8 {
                    '*'
                } else {
                    dch
                };
                // jaśniejsza smuga wygrywa
                if self.bg[idx] != g.cells[idx] && color::luminance(g.cells[idx].fg) > v * 0.9 {
                    continue;
                }
                let bgc = self.bg[idx].bg;
                g.cells[idx] = Cell::new(ch, color::lerp(bgc, gradient(&HYP_PAL, v), (v / 0.25).min(1.0)), bgc);
                if self.drawn.len() < self.drawn.capacity() {
                    self.drawn.push(idx as u32);
                }
            }
        }
    }
}

pub fn hyperspace() -> Box<dyn Effect> {
    Box::new(Hyperspace::default())
}

// ===========================================================================
// Deszcz meteorów
// ===========================================================================

#[derive(Default)]
struct MeteorShower {
    sky: Sky,
    trails: Trails,
    mets: [Meteor; 8],
    ground: Vec<u16>,
    next: f32,
    rx: f32,
    ry: f32,
}

impl Effect for MeteorShower {
    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (w, h) = (g.cols, g.rows);
        self.sky.reset(g, 0x01020a, 0x0d1126);
        // sylwetka wzgórz na dole
        self.ground.clear();
        let land = 0x030407;
        for x in 0..w {
            let n = smooth(0.25, 0.75, fbm(x as f32 * 0.022, 0.3, 4, 11));
            let top = h as f32 * (0.95 - 0.16 * n - 0.02 * noise2(x as f32 * 0.3, 1.0, 12));
            let y0 = top.floor().max(0.0) as usize;
            self.ground.push(y0 as u16);
            for y in y0..h {
                let i = y * w + x;
                let sky_bg = self.sky.bg[i].bg;
                self.sky.bg[i] = if y == y0 && top - top.floor() > 0.5 {
                    Cell::new('▄', land, sky_bg)
                } else {
                    Cell::new(' ', land, land)
                };
            }
        }
        let ground = &self.ground;
        self.sky.scatter(&mut cx.rng, w * h / 34 + 4, 0.85, |x, y| y + 1 < ground[x] as usize);
        self.trails.reset(900, 0.3);
        self.mets = [Meteor::default(); 8];
        self.next = 0.6;
        // radiant – punkt, z którego zdają się wylatywać meteory
        self.rx = w as f32 * 1.6;
        self.ry = -(h as f32) * 1.4;
        self.sky.draw(g, cx.t);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        self.sky.twinkle(g, cx.t);
        self.next -= cx.dt;
        if self.next <= 0.0 {
            if let Some(m) = self.mets.iter_mut().find(|m| !m.live) {
                let r = &mut cx.rng;
                let (x, y) = (r.range(0.2, 1.05) * g.cols as f32, r.range(-0.05, 0.5) * g.rows as f32);
                // kierunek z odległego radiantu w prawym górnym rogu (lekki rozrzut)
                let ang = ((y - self.ry) * ASPECT).atan2(x - self.rx) + r.range(-0.04, 0.04);
                let heat = r.range(0.5, 1.0);
                *m = Meteor::new(x, y, ang, r.range(32.0, 55.0), r.range(0.9, 1.8), heat, r.chance(0.25));
            }
            self.next = cx.rng.range(0.5, 2.0);
        }
        for m in self.mets.iter_mut() {
            m.advance(cx.dt, cx.t, g, &self.sky, &mut self.trails, &self.ground);
        }
        self.trails.update(g, &self.sky, cx.t);
        for m in &self.mets {
            m.draw_head(g, &self.sky, &self.ground);
        }
    }
}

pub fn meteor_shower() -> Box<dyn Effect> {
    Box::new(MeteorShower::default())
}

// ===========================================================================
// Galaktyka spiralna
// ===========================================================================

const G_ANG: usize = 1024; // rozdzielczość kąta fazy spirali
const G_RB: usize = 48; // pasma promienia tekstury
const G_TA: usize = 256; // rozdzielczość kąta tekstury
const G_CB: usize = 8; // pasma promienia kolorów
const G_RAMP: [char; 11] = [' ', '.', '·', ':', '-', '=', '+', '*', '%', '#', '@'];

#[derive(Clone, Copy)]
struct GCell {
    idx: u32,
    a: f32,
    core: f32,
    env: f32,
    dith: f32,
    bg: u32,
    rb: u8,
    cb: u8,
}

#[derive(Default)]
struct Galaxy {
    sky: Sky,
    cells: Vec<GCell>,
    arm: Vec<f32>,
    tex: Vec<f32>,
    pal: Vec<u32>,
    last: i32,
}

impl Galaxy {
    const OMEGA: f32 = TAU / 240.0; // jeden obrót na 4 minuty
}

impl Effect for Galaxy {
    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (w, h) = (g.cols, g.rows);
        self.sky.reset(g, 0x010106, 0x020208);
        let (gx, gy) = (w as f32 * 0.5, h as f32 * 0.5);
        // nachylenie dysku i kąt położenia
        let (incl, pa) = (0.52f32, -0.3f32);
        let (cp, sp) = (pa.cos(), pa.sin());
        let hx = (cp * cp + incl * incl * sp * sp).sqrt();
        let hy = (sp * sp + incl * incl * cp * cp).sqrt();
        let rad = ((w as f32 * 0.5 / hx).min(h as f32 * ASPECT * 0.5 / hy) * 0.92).max(2.0);
        let wind = 1.0 / (21f32.to_radians()).tan();
        self.cells.clear();
        let mut inside = vec![false; w * h];
        for y in 0..h {
            for x in 0..w {
                let dx = x as f32 + 0.5 - gx;
                let dy = (y as f32 + 0.5 - gy) * ASPECT;
                let u = dx * cp + dy * sp;
                let v = (-dx * sp + dy * cp) / incl;
                let r = (u * u + v * v).sqrt() / rad;
                if r > 1.12 {
                    continue;
                }
                inside[y * w + x] = r < 0.95;
                let th = v.atan2(u);
                let a = ((th - wind * r.max(0.015).ln()) / TAU * G_ANG as f32).rem_euclid(G_ANG as f32);
                let core = 1.1 * (-(r / 0.045).powi(2)).exp() + 0.5 * (-r / 0.075).exp();
                let env = 1.1 * (-r / 0.4).exp() * (1.0 - smooth(0.62, 1.05, r)) * smooth(0.04, 0.2, r);
                let glow = (core * 0.45 + env * 0.3).min(1.0);
                let bg0 = self.sky.bg[y * w + x].bg;
                let bg = color::lerp(bg0, 0x16121e, quant(glow, 8));
                self.sky.bg[y * w + x] = Cell::new(' ', bg, bg);
                self.cells.push(GCell {
                    idx: (y * w + x) as u32,
                    a,
                    core,
                    env,
                    dith: ((hash2(x as i32, y as i32 + 31) & 0xFFFF) as f32 / 65535.0 - 0.5) * 0.09,
                    bg,
                    rb: ((r / 1.12 * G_RB as f32) as usize).min(G_RB - 1) as u8,
                    cb: ((r / 1.0 * G_CB as f32) as usize).min(G_CB - 1) as u8,
                });
            }
        }
        // profil ramienia (2 ramiona) i tekstura w układzie spirali
        self.arm = (0..G_ANG).map(|i| (0.5 + 0.5 * (2.0 * i as f32 / G_ANG as f32 * TAU).cos()).powf(3.0)).collect();
        self.tex.clear();
        for rb in 0..G_RB {
            for j in 0..G_TA {
                let n = fbm_wrap(j as f32 / G_TA as f32 * 14.0, rb as f32 * 0.4, 14.0, 4, 31);
                self.tex.push(n);
            }
        }
        // paleta: jądro żółtawe → ramiona niebiesko-fioletowe
        let stops = [(0.0, 0xfff2cc), (0.14, 0xffe0a8), (0.32, 0xd8d0e4), (0.5, 0x9cacf0), (0.75, 0x8a7ee0), (1.0, 0x6a56b8)];
        let lv = G_RAMP.len();
        self.pal.clear();
        for cb in 0..G_CB {
            let base = gradient(&stops, (cb as f32 + 0.5) / G_CB as f32);
            for l in 0..lv {
                let f = l as f32 / (lv - 1) as f32;
                let mut c = color::scale(base, 0.3 + 0.7 * f);
                if f > 0.8 {
                    c = color::lerp(c, 0xffffff, (f - 0.8) * 2.0);
                }
                self.pal.push(c);
            }
        }
        let n = w * h / 45 + 4;
        self.sky.scatter(&mut cx.rng, n, 0.8, |x, y| !inside[y * w + x]);
        self.last = i32::MIN;
        self.sky.draw(g, cx.t);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        self.sky.twinkle(g, cx.t);
        let rot = (cx.t * Self::OMEGA / TAU * G_ANG as f32).rem_euclid(G_ANG as f32);
        let ri = rot as i32;
        if ri == self.last {
            return; // wzór się nie zmienił – nic do roboty
        }
        self.last = ri;
        let lv = G_RAMP.len();
        let mask = G_ANG as i32 - 1;
        for c in &self.cells {
            let ai = ((c.a as i32) + ri) & mask;
            let arm = self.arm[ai as usize];
            let tx = self.tex[c.rb as usize * G_TA + (ai as usize >> 2)];
            let v = c.core + c.env * (0.05 + arm * (0.15 + 1.3 * tx)) + c.dith;
            let l = ((v.clamp(0.0, 1.0).powf(0.8)) * (lv - 1) as f32).round() as usize;
            let idx = c.idx as usize;
            g.cells[idx] = if l == 0 {
                self.sky.cur[idx]
            } else {
                Cell::new(G_RAMP[l], self.pal[c.cb as usize * lv + l], c.bg)
            };
        }
    }
}

pub fn galaxy() -> Box<dyn Effect> {
    Box::new(Galaxy::default())
}

// ===========================================================================
// Czarna dziura
// ===========================================================================

const BH_RB: usize = 40;
const BH_TA: usize = 256;
const BH_RAMP: [char; 11] = [' ', '.', '·', ':', '-', '=', '+', '*', '#', '%', '@'];
const BH_PAL: [(f32, u32); 7] =
    [(0.0, 0x000000), (0.1, 0x2a0a04), (0.25, 0x6a1e06), (0.45, 0xb8460e), (0.65, 0xf08a2a), (0.82, 0xffc878), (1.0, 0xfff4e0)];

#[derive(Clone, Copy)]
struct BCell {
    idx: u32,
    a: f32,
    base: f32,
    rb: u8,
    kind: u8, // 0 dysk, 1 obraz soczewkowany, 2 pierścień fotonowy
}

#[derive(Clone, Copy, Default)]
struct Mote {
    rho: f32,
    phi: f32,
    sp: f32,
}

#[derive(Default)]
struct BlackHole {
    sky: Sky,
    cells: Vec<BCell>,
    tex: Vec<f32>,
    rot: Vec<i32>,
    pal: Vec<u32>,
    motes: Vec<Mote>,
    drawn: Vec<u32>,
    cx: f32,
    cy: f32,
    rs: f32,
    rin: f32,
    rout: f32,
    q: f32,
}

impl BlackHole {
    const OMEGA: f32 = 0.9; // prędkość kątowa na wewnętrznej krawędzi (rad/s)

    #[inline]
    fn omega(&self, rho: f32) -> f32 {
        Self::OMEGA * (self.rin / rho.max(self.rs * 0.5)).powf(1.5)
    }

    fn respawn(&self, rng: &mut Rng, m: &mut Mote) {
        m.rho = self.rout * rng.range(0.8, 1.1);
        m.phi = rng.range(0.0, TAU);
        m.sp = rng.range(0.6, 1.4) * (self.rout - self.rin).max(1.0) / 30.0;
    }
}

impl Effect for BlackHole {
    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (w, h) = (g.cols, g.rows);
        self.sky.reset(g, 0x010104, 0x030206);
        self.cx = w as f32 * 0.5;
        self.cy = h as f32 * 0.5;
        let s = (w as f32).min(h as f32 * ASPECT).max(4.0);
        self.rs = s * 0.16;
        self.rin = self.rs * 1.55;
        self.rout = (self.rs * 4.3).min(w as f32 * 0.48).max(self.rin + 1.0);
        self.q = 0.15;
        let (rs, rin, rout, q) = (self.rs, self.rin, self.rout, self.q);
        let span = rout - rin;
        let rb_of = |rho: f32| (((rho - rin) / span * (BH_RB - 1) as f32).round().clamp(0.0, (BH_RB - 1) as f32)) as u8;
        let ang = |a: f32| (a / TAU * BH_TA as f32).rem_euclid(BH_TA as f32);
        self.cells.clear();
        let mut free = vec![true; w * h];
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                let dx = x as f32 + 0.5 - self.cx;
                let dy = (y as f32 + 0.5 - self.cy) * ASPECT;
                let d = (dx * dx + dy * dy).sqrt();
                // współrzędne w płaszczyźnie dysku (silnie nachylonego)
                let (u, wv) = (dx, dy / q);
                let rho = (u * u + wv * wv).sqrt();
                let disk = rho >= rin * 0.97 && rho <= rout;
                // jasność dysku: rośnie ku środkowi, efekt Dopplera (lewa strona jaśniejsza)
                let dop = 1.0 - 0.4 * u / rho.max(1e-3);
                let prof = (rin / rho.max(1e-3)).powf(1.2) * smooth(rout, rout * 0.65, rho) * smooth(rin * 0.97, rin * 1.1, rho);
                let psi = dy.atan2(dx);
                // obraz soczewkowany (tylna część dysku zagięta wokół cienia):
                // gruby u góry, cieńszy u dołu, najcieńszy po bokach
                let up = (-psi.sin()).max(0.0);
                let dn = psi.sin().max(0.0);
                let rl = rs * (1.07 + 0.5 * up.powf(1.5) + 0.2 * dn.powi(2));
                if disk && wv > 0.0 {
                    self.cells.push(BCell { idx: i as u32, a: ang(wv.atan2(u)), base: (prof * dop).min(1.3), rb: rb_of(rho), kind: 0 });
                } else if d < rs {
                    self.sky.bg[i] = Cell::new(' ', 0, 0);
                } else if d < rl {
                    let f = ((d - rs) / (rl - rs)).clamp(0.0, 1.0);
                    let rho_l = rin + f * span * 0.6;
                    let dop = 1.0 - 0.3 * psi.cos();
                    // wewnętrzna krawędź = pierścień fotonowy (najjaśniejsza)
                    let ring = (1.0 - f / 0.18).max(0.0);
                    let base = ((1.0 - f).powf(0.7) * (0.55 + 0.35 * up + 0.2 * dn) + 0.5 * ring) * dop;
                    self.cells.push(BCell { idx: i as u32, a: ang(psi), base, rb: rb_of(rho_l), kind: if ring > 0.0 { 2 } else { 1 } });
                } else if disk {
                    self.cells.push(BCell { idx: i as u32, a: ang(wv.atan2(u)), base: (prof * dop * 0.85).min(1.3), rb: rb_of(rho), kind: 0 });
                } else {
                    // delikatna ciepła poświata wokół dysku
                    let haze = if rho > rout { (-(rho - rout) / (rout * 0.25)).exp() } else { 0.0 };
                    let b0 = self.sky.bg[i].bg;
                    let c = color::lerp(b0, 0x120703, quant(haze * 0.8, 10));
                    self.sky.bg[i] = Cell::new(' ', c, c);
                    free[i] = d > rs * 1.9 && haze < 0.3;
                    continue;
                }
                free[i] = false;
            }
        }
        self.tex.clear();
        for rb in 0..BH_RB {
            for j in 0..BH_TA {
                self.tex.push(fbm_wrap(j as f32 / BH_TA as f32 * 18.0, rb as f32 * 0.55, 18.0, 4, 51));
            }
        }
        self.rot = vec![0; BH_RB];
        self.pal = (0..BH_RAMP.len()).map(|l| gradient(&BH_PAL, l as f32 / (BH_RAMP.len() - 1) as f32)).collect();
        self.sky.scatter(&mut cx.rng, w * h / 40 + 4, 0.8, |x, y| free[y * w + x]);
        let n = ((w * h) / 400).clamp(6, 60);
        self.motes = vec![Mote::default(); n];
        for k in 0..n {
            let mut m = Mote::default();
            self.respawn(&mut cx.rng, &mut m);
            m.rho = cx.rng.range(rin, rout);
            self.motes[k] = m;
        }
        self.drawn.clear();
        self.drawn.reserve(n * 12);
        self.sky.draw(g, cx.t);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        self.sky.twinkle(g, cx.t);
        for &i in &self.drawn {
            self.sky.restore(g, i as usize);
        }
        self.drawn.clear();
        // obrót tekstury: im bliżej środka, tym szybciej (Kepler)
        let span = self.rout - self.rin;
        for rb in 0..BH_RB {
            let rho = self.rin + rb as f32 / (BH_RB - 1) as f32 * span;
            self.rot[rb] = (cx.t * self.omega(rho) / TAU * BH_TA as f32).rem_euclid(BH_TA as f32) as i32;
        }
        let lv = BH_RAMP.len();
        let mask = BH_TA as i32 - 1;
        for c in &self.cells {
            let ai = ((c.a as i32 + self.rot[c.rb as usize]) & mask) as usize;
            let tx = self.tex[c.rb as usize * BH_TA + ai];
            let v = match c.kind {
                2 => c.base * (0.85 + 0.3 * tx),
                _ => c.base * (0.35 + 1.0 * tx),
            };
            let l = (v.clamp(0.0, 1.0) * (lv - 1) as f32).round() as usize;
            let idx = c.idx as usize;
            let bgc = self.sky.bg[idx].bg;
            g.cells[idx] = if l == 0 {
                self.sky.cur[idx]
            } else {
                Cell::new(BH_RAMP[l], self.pal[l], bgc)
            };
        }
        // cząstki wciągane spiralnie do środka
        let (cols, rows) = (g.cols as i32, g.rows as i32);
        for k in 0..self.motes.len() {
            let mut m = self.motes[k];
            let om = self.omega(m.rho) * 1.25;
            m.phi -= om * cx.dt;
            m.rho -= m.sp * (self.rout / m.rho.max(1.0)).powf(1.2) * cx.dt;
            if m.rho < self.rs * 1.02 {
                self.respawn(&mut cx.rng, &mut m);
            }
            self.motes[k] = m;
            let (sn, cs) = m.phi.sin_cos();
            let (u, wv) = (m.rho * cs, m.rho * sn);
            let (hx, hy) = (self.cx + u, self.cy + wv * self.q / ASPECT);
            let d = (u * u + (wv * self.q).powi(2)).sqrt();
            if wv < 0.0 && d < self.rs * 1.1 {
                continue; // za horyzontem
            }
            // prędkość na ekranie → rozciągnięcie smugi
            let (vu, vw) = (m.rho * sn * om, -m.rho * cs * om);
            let (vx, vy) = (vu, vw * self.q / ASPECT);
            let len = ((vx * vx + vy * vy).sqrt() * 0.18).clamp(0.0, 7.0);
            let heat = smooth(self.rout * 1.05, self.rin, m.rho);
            let n = len.round() as i32;
            let sp = (vx * vx + vy * vy).sqrt().max(1e-3);
            let dch = dir_char(vx, vy);
            for j in 0..=n {
                let f = if n == 0 { 0.0 } else { j as f32 / n as f32 };
                let (x, y) = ((hx - vx / sp * len * f).floor() as i32, (hy - vy / sp * len * f).floor() as i32);
                if x < 0 || y < 0 || x >= cols || y >= rows {
                    continue;
                }
                let idx = (y * cols + x) as usize;
                let v = quant((0.45 + 0.55 * heat) * (1.0 - 0.7 * f), 8);
                let ch = if j == 0 {
                    if heat > 0.5 {
                        '•'
                    } else {
                        '·'
                    }
                } else if n >= 2 {
                    dch
                } else {
                    '·'
                };
                let bgc = self.sky.bg[idx].bg;
                g.cells[idx] = Cell::new(ch, color::lerp(0x803010, 0xfff0d0, v), bgc);
                if self.drawn.len() < self.drawn.capacity() {
                    self.drawn.push(idx as u32);
                }
            }
        }
    }
}

pub fn black_hole() -> Box<dyn Effect> {
    Box::new(BlackHole::default())
}

// ===========================================================================
// Układ planetarny
// ===========================================================================

#[derive(Clone, Copy)]
struct Body {
    a: f32,
    per: f32,
    ph: f32,
    ch: char,
    col: u32,
    moons: u8,
    ring: bool,
}

const PLANETS: [(char, u32, u8, bool); 7] = [
    ('•', 0xa49c94, 0, false), // Merkury
    ('●', 0xe2cc94, 0, false), // Wenus
    ('●', 0x4c90e2, 1, false), // Ziemia
    ('•', 0xd0663e, 0, false), // Mars
    ('●', 0xd8aa74, 2, false), // Jowisz
    ('●', 0xe6d09c, 0, true),  // Saturn
    ('●', 0x6a92ea, 1, false), // Neptun
];

#[derive(Default)]
struct Solar {
    sky: Sky,
    bodies: Vec<Body>,
    drawn: Vec<u32>,
    cx: f32,
    cy: f32,
    k: f32,
    sun_r: f32,
}

impl Effect for Solar {
    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (w, h) = (g.cols, g.rows);
        self.sky.reset(g, 0x010207, 0x020309);
        self.cx = w as f32 * 0.5;
        self.cy = h as f32 * 0.5;
        let s = (w as f32).min(h as f32 * ASPECT).max(4.0);
        self.sun_r = (s * 0.05).clamp(0.8, 7.0);
        let n = if w >= 60 && h >= 16 {
            7
        } else if w >= 30 {
            5
        } else {
            3
        };
        let pick: &[usize] = match n {
            7 => &[0, 1, 2, 3, 4, 5, 6],
            5 => &[0, 2, 3, 4, 5],
            _ => &[2, 4, 5],
        };
        let a_max = (w as f32 * 0.47 - 1.0).max(1.0);
        let a_min = (self.sun_r * 3.6 + 2.0).min(a_max * 0.3);
        self.k = ((h as f32 * ASPECT * 0.5 - 1.5) / a_max).clamp(0.15, 0.5);
        // słońce z poświatą (statyczne)
        let glow_r = self.sun_r * 3.4;
        for y in 0..h {
            for x in 0..w {
                let dx = x as f32 + 0.5 - self.cx;
                let dy = (y as f32 + 0.5 - self.cy) * ASPECT;
                let d = (dx * dx + dy * dy).sqrt();
                let i = y * w + x;
                let b0 = self.sky.bg[i].bg;
                if d < self.sun_r {
                    // tarcza: jasny środek → pomarańczowy brzeg (kolor tła = pełna komórka)
                    let f = d / self.sun_r;
                    let c = color::lerp(0xfff2c8, 0xf4a030, quant(f * f, 8));
                    self.sky.bg[i] = Cell::new(' ', c, c);
                } else if d < glow_r {
                    // poświata: gradient tła + rzadkie iskry korony
                    let f = (d - self.sun_r) / (glow_r - self.sun_r);
                    let gl = quant((1.0 - f).powf(2.2), 12);
                    let bg = color::lerp(b0, 0x5a2c06, gl);
                    let ch = if f < 0.5 && (hash2(x as i32, y as i32) % 5) == 0 { '·' } else { ' ' };
                    self.sky.bg[i] = Cell::new(ch, color::lerp(bg, 0xffb040, 0.5), bg);
                }
            }
        }
        // orbity: kropki co ~2,6 kolumny
        self.bodies.clear();
        let orbit_col = 0x2c3850;
        for (k, &pi) in pick.iter().enumerate() {
            let f = if n > 1 { k as f32 / (n - 1) as f32 } else { 1.0 };
            let a = a_min + (a_max - a_min) * f.powf(1.15);
            let b = a * self.k;
            let mut th = 0.0f32;
            while th < TAU {
                let (x, y) = (self.cx + a * th.cos(), self.cy + b * th.sin() / ASPECT);
                let (ix, iy) = (x.floor() as i32, y.floor() as i32);
                if ix >= 0 && iy >= 0 && (ix as usize) < w && (iy as usize) < h {
                    let i = iy as usize * w + ix as usize;
                    if self.sky.bg[i].ch == ' ' && self.sky.bg[i].bg < 0x080808 {
                        let bgc = self.sky.bg[i].bg;
                        self.sky.bg[i] = Cell::new('·', orbit_col, bgc);
                    }
                }
                let sp = (a * a * th.sin().powi(2) + b * b * th.cos().powi(2)).sqrt().max(0.2);
                th += 2.6 / sp;
            }
            let (ch, col, moons, ring) = PLANETS[pi];
            let per = 9.0 * ((a / a_min.max(0.5)).max(1.0)).powf(1.5);
            self.bodies.push(Body { a, per, ph: cx.rng.range(0.0, TAU), ch, col, moons, ring });
            // pas planetoid między Marsem a Jowiszem
            if pi == 3 && n == 7 {
                let a2 = a + (a_max - a_min) / (n - 1) as f32 * 0.5;
                for _ in 0..(a2 * 0.9) as usize {
                    let th = cx.rng.range(0.0, TAU);
                    let rr = a2 * cx.rng.range(0.94, 1.06);
                    let (x, y) = (self.cx + rr * th.cos(), self.cy + rr * self.k * th.sin() / ASPECT);
                    let (ix, iy) = (x.floor() as i32, y.floor() as i32);
                    if ix >= 0 && iy >= 0 && (ix as usize) < w && (iy as usize) < h {
                        let i = iy as usize * w + ix as usize;
                        if self.sky.bg[i].ch == ' ' {
                            let bgc = self.sky.bg[i].bg;
                            self.sky.bg[i] = Cell::new('.', 0x3a3632, bgc);
                        }
                    }
                }
            }
        }
        let empty: Vec<bool> = self.sky.bg.iter().map(|c| c.ch == ' ' && c.fg == c.bg && c.bg < 0x080808).collect();
        self.sky.scatter(&mut cx.rng, w * h / 60 + 3, 0.6, |x, y| empty[y * w + x]);
        self.drawn.clear();
        self.drawn.reserve(64);
        self.sky.draw(g, cx.t);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        self.sky.twinkle(g, cx.t);
        for &i in &self.drawn {
            self.sky.restore(g, i as usize);
        }
        self.drawn.clear();
        let (w, h) = (g.cols as i32, g.rows as i32);
        let put = |g: &mut Grid, drawn: &mut Vec<u32>, sky: &Sky, x: f32, y: f32, ch: char, col: u32| {
            let (ix, iy) = (x.floor() as i32, y.floor() as i32);
            if ix < 0 || iy < 0 || ix >= w || iy >= h {
                return;
            }
            let i = (iy * w + ix) as usize;
            g.cells[i] = Cell::new(ch, col, sky.cur[i].bg);
            if drawn.len() < drawn.capacity() {
                drawn.push(i as u32);
            }
        };
        for (bi, b) in self.bodies.iter().enumerate() {
            let th = b.ph + cx.t * TAU / b.per;
            let (s, c) = th.sin_cos();
            let (px, py) = (self.cx + b.a * c, self.cy + b.a * self.k * s / ASPECT);
            let dvis = ((px - self.cx).powi(2) + ((py - self.cy) * ASPECT).powi(2)).sqrt();
            if s < 0.0 && dvis < self.sun_r * 1.4 {
                continue; // za słońcem
            }
            if b.ring {
                put(g, &mut self.drawn, &self.sky, px - 1.0, py, '-', 0x9c8c68);
                put(g, &mut self.drawn, &self.sky, px + 1.0, py, '-', 0x9c8c68);
            }
            put(g, &mut self.drawn, &self.sky, px, py, b.ch, b.col);
            for m in 0..b.moons {
                let mper = 2.6 + m as f32 * 1.7 + bi as f32 * 0.3;
                let mth = cx.t * TAU / mper + m as f32 * 2.1 + bi as f32;
                let mr = 2.4 + m as f32 * 1.1;
                let (ms, mc) = mth.sin_cos();
                let (mx, my) = (px + mr * mc, py + mr * 0.5 * ms / ASPECT);
                if ms < 0.0 && (mx.floor() == px.floor() && my.floor() == py.floor()) {
                    continue;
                }
                put(g, &mut self.drawn, &self.sky, mx, my, '·', 0xc4c4cc);
            }
        }
    }
}

pub fn solar_system() -> Box<dyn Effect> {
    Box::new(Solar::default())
}

// ===========================================================================
// Zorza polarna
// ===========================================================================

const AU_LV: usize = 7;
const AU_BANDS: usize = 10;
const AU_RAMP: [char; AU_LV] = [' ', '\'', '\'', ':', '!', '|', '|'];

#[derive(Default)]
struct Aurora {
    sky: Sky,
    ridge: Vec<u16>,
    col: Vec<[f32; 6]>,
    pal: Vec<u32>,
    bgt: Vec<u32>,
    pink: Vec<u32>,
}

impl Aurora {
    /// Profil pionowy wstęgi: ostra dolna krawędź, wygaszanie ku górze.
    #[inline]
    fn profile(h: f32, edge: f32) -> f32 {
        if h < 0.0 {
            (1.0 + h / edge).max(0.0)
        } else if h < 1.0 {
            let k = 1.0 - h;
            k * k.sqrt() * (0.55 + 0.45 * (-h * 5.0).exp())
        } else {
            0.0
        }
    }
}

impl Effect for Aurora {
    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (w, h) = (g.cols, g.rows);
        self.sky.reset(g, 0x010208, 0x061222);
        // góry: dalsze (jaśniejsze, z śniegiem) i bliższe (prawie czarne)
        self.ridge.clear();
        let (far, near, snow) = (0x0c1320, 0x04070b, 0x1f2a3a);
        for x in 0..w {
            let xf = x as f32;
            let rf = h as f32 * (0.8 - 0.16 * fbm(xf * 0.022, 3.3, 4, 21));
            let rn = h as f32 * (0.9 - 0.08 * fbm(xf * 0.04, 7.7, 3, 22));
            let (yf, yn) = (rf.floor().max(0.0) as usize, rn.floor().max(0.0) as usize);
            self.ridge.push(yf.min(yn) as u16);
            for y in yf.min(h)..h {
                let i = y * w + x;
                let sb = self.sky.bg[i].bg;
                let in_near = y >= yn;
                let cell = if in_near {
                    if y == yn && rn - rn.floor() > 0.5 {
                        Cell::new('▄', near, if y >= yf { far } else { sb })
                    } else {
                        Cell::new(' ', near, near)
                    }
                } else if y == yf && rf - rf.floor() > 0.5 {
                    Cell::new('▄', far, sb)
                } else if y <= yf + 1 && rf < h as f32 * 0.72 {
                    // śnieg na najwyższych szczytach
                    Cell::new('▀', snow, far)
                } else {
                    Cell::new(' ', far, far)
                };
                self.sky.bg[i] = cell;
            }
        }
        let ridge = &self.ridge;
        self.sky.scatter(&mut cx.rng, w * h / 40 + 4, 0.75, |x, y| y + 2 < ridge[x] as usize);
        self.col = vec![[0.0; 6]; w];
        // paleta: zielony u dołu → turkus → fiolet u góry
        let stops = [(0.0, 0x4cf0a0), (0.25, 0x34e0aa), (0.45, 0x2cb8b8), (0.65, 0x4a7ac8), (0.85, 0x7452b8), (1.0, 0x6040a0)];
        self.pal.clear();
        for b in 0..AU_BANDS {
            let base = gradient(&stops, b as f32 / (AU_BANDS - 1) as f32);
            for l in 0..AU_LV {
                self.pal.push(color::scale(base, 0.2 + 0.8 * l as f32 / (AU_LV - 1) as f32));
            }
        }
        self.pink = (0..AU_LV).map(|l| color::scale(0xd06aa0, 0.2 + 0.6 * l as f32 / (AU_LV - 1) as f32)).collect();
        // tło nieba lekko podświetlone przez zorzę (na wiersz i poziom)
        self.bgt.clear();
        for y in 0..h {
            let sb = self.sky.bg[y * w].bg;
            for l in 0..AU_LV {
                self.bgt.push(color::lerp(sb, 0x06261c, l as f32 / (AU_LV - 1) as f32 * 0.55));
            }
        }
        self.sky.draw(g, cx.t);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        self.sky.twinkle(g, cx.t);
        let (w, h) = (g.cols, g.rows);
        let (hf, t) = (h as f32, cx.t);
        // parametry kolumn: podstawa, wysokość i natężenie dwóch wstęg
        for x in 0..w {
            let xf = x as f32;
            let b1 = hf * (0.52 + 0.12 * (noise2(xf * 0.011 + t * 0.012, 1.7, 5) * 2.0 - 1.0) + 0.04 * (noise2(xf * 0.035 - t * 0.03, 4.2, 6) * 2.0 - 1.0));
            let h1 = hf * (0.24 + 0.16 * noise2(xf * 0.02 + t * 0.015, 9.1, 7));
            let rays = 0.55 + 0.45 * noise2(xf * 0.45 + t * 0.12, t * 0.08, 9);
            let i1 = smooth(0.32, 0.72, fbm(xf * 0.016 + t * 0.03, t * 0.02, 3, 8)) * rays;
            let b2 = hf * (0.34 + 0.1 * (noise2(xf * 0.009 - t * 0.01, 2.9, 15) * 2.0 - 1.0));
            let h2 = hf * (0.18 + 0.1 * noise2(xf * 0.025 - t * 0.012, 5.5, 16));
            let rays2 = 0.6 + 0.4 * noise2(xf * 0.5 - t * 0.1, t * 0.07 + 3.0, 17);
            let i2 = 0.7 * smooth(0.4, 0.78, fbm(xf * 0.02 - t * 0.025, 5.0 + t * 0.02, 3, 18)) * rays2;
            self.col[x] = [b1, h1.max(1.0), i1, b2, h2.max(1.0), i2];
        }
        for x in 0..w {
            let [b1, h1, i1, b2, h2, i2] = self.col[x];
            let top = (b1 - h1).min(b2 - h2).floor().max(0.0) as usize;
            let bottom = (self.ridge[x] as usize).min(h);
            if i1 < 0.02 && i2 < 0.02 {
                for y in top..bottom {
                    let idx = y * w + x;
                    g.cells[idx] = self.sky.cur[idx];
                }
                continue;
            }
            for y in top..bottom {
                let yf = y as f32 + 0.5;
                let hh1 = (b1 - yf) / h1;
                let hh2 = (b2 - yf) / h2;
                let v1 = i1 * Self::profile(hh1, 1.2 / h1);
                let v2 = i2 * Self::profile(hh2, 1.2 / h2);
                let (v, hh) = if v1 >= v2 { (v1, hh1) } else { (v2, hh2) };
                let l = (v.clamp(0.0, 1.0) * (AU_LV - 1) as f32).round() as usize;
                let idx = y * w + x;
                g.cells[idx] = if l == 0 {
                    self.sky.cur[idx]
                } else {
                    let fg = if hh < 0.0 {
                        self.pink[l]
                    } else {
                        self.pal[((hh * AU_BANDS as f32) as usize).min(AU_BANDS - 1) * AU_LV + l]
                    };
                    Cell::new(AU_RAMP[l], fg, self.bgt[y * AU_LV + l])
                };
            }
            // komórki powyżej obszaru wstęg mogły zostać z poprzedniej klatki
            let prev_top = top.saturating_sub(4);
            for y in prev_top..top {
                let idx = y * w + x;
                g.cells[idx] = self.sky.cur[idx];
            }
        }
    }
}

pub fn aurora() -> Box<dyn Effect> {
    Box::new(Aurora::default())
}

// ===========================================================================
// Obracająca się planeta
// ===========================================================================

const PW: usize = 512; // tekstura: długość geograficzna
const PH: usize = 128; // tekstura: szerokość geograficzna
const P_SL: usize = 10; // poziomy oświetlenia
const P_ATM: usize = 4; // poziomy poświaty atmosfery
const P_CL: usize = 4; // poziomy chmur
const P_CLASSES: usize = 11;
const P_RAMP: [char; 10] = [' ', '.', ':', '-', '=', '+', '*', '#', '%', '@'];
// klasy powierzchni: kolor, albedo
const P_SURF: [(u32, f32); P_CLASSES] = [
    (0x0e2a5c, 0.30), // 0 głęboki ocean
    (0x173f82, 0.36), // 1 ocean
    (0x2a68a8, 0.45), // 2 płycizna
    (0x9aa868, 0.62), // 3 nizina/plaża
    (0x3f8a3c, 0.55), // 4 trawa
    (0x2a6430, 0.48), // 5 las
    (0xc4a464, 0.72), // 6 pustynia
    (0x7a6a48, 0.58), // 7 wyżyny
    (0x8a7c6e, 0.66), // 8 góry
    (0xe8f0f8, 0.95), // 9 lód i śnieg
    (0x4a8a40, 0.55), // 10 ląd z miastami (nocą światła)
];

#[derive(Clone, Copy)]
struct PCell {
    idx: u32,
    lon: u16,
    lat: u16,
    sh: u8,
}

#[derive(Default)]
struct Planet {
    sky: Sky,
    cells: Vec<PCell>,
    surf: Vec<u8>,
    cloud: Vec<u8>,
    lut: Vec<Cell>,
    last: (usize, usize),
}

impl Planet {
    const PERIOD: f32 = 110.0; // sekundy na pełny obrót

    fn build_textures(&mut self) {
        self.surf.clear();
        self.cloud.clear();
        let (per, sea) = (8.0, 0.5);
        for j in 0..PH {
            let lat = (j as f32 + 0.5) / PH as f32; // 0 = północ
            let lat_deg = (0.5 - lat) * 180.0;
            let v = lat * 4.0;
            for i in 0..PW {
                let u = i as f32 / PW as f32 * per;
                let hgt = fbm_wrap(u, v, per, 5, 41);
                let moist = fbm_wrap(u * 1.3, v * 1.3 + 10.0, per * 1.3, 3, 42);
                let ice = lat_deg.abs() > 68.0 + 14.0 * (fbm_wrap(u * 2.0, v * 2.0 + 5.0, per * 2.0, 2, 44) - 0.5) * 2.0;
                let cls = if ice {
                    9
                } else if hgt < sea {
                    let d = sea - hgt;
                    if d > 0.12 {
                        0
                    } else if d > 0.04 {
                        1
                    } else {
                        2
                    }
                } else {
                    let e = (hgt - sea) / (1.0 - sea);
                    if e > 0.48 {
                        9
                    } else if e > 0.36 {
                        8
                    } else if e > 0.25 {
                        7
                    } else if e < 0.03 {
                        3
                    } else if lat_deg.abs() < 32.0 && moist < 0.45 {
                        6
                    } else if moist > 0.55 {
                        5
                    } else if (hash2(i as i32, j as i32) & 31) < 2 && e < 0.2 {
                        10
                    } else {
                        4
                    }
                };
                self.surf.push(cls);
                let c = fbm_wrap(u * 1.6, v * 2.4 + 20.0, per * 1.6, 4, 43);
                let cl = (smooth(0.5, 0.78, c) * (P_CL - 1) as f32).round() as u8;
                self.cloud.push(cl);
            }
        }
    }

    fn build_lut(&mut self) {
        self.lut.clear();
        for cls in 0..P_CLASSES {
            let (base, alb) = P_SURF[cls];
            for sl in 0..P_SL {
                let l = sl as f32 / (P_SL - 1) as f32;
                for atm in 0..P_ATM {
                    let a = atm as f32 / (P_ATM - 1) as f32;
                    for cl in 0..P_CL {
                        let c = cl as f32 / (P_CL - 1) as f32;
                        let surf = color::lerp(base, 0xeef2f8, c * 0.85);
                        let albedo = alb + (0.95 - alb) * c * 0.85;
                        let lit = color::scale(surf, 0.06 + 0.94 * l);
                        let fg = color::lerp(lit, color::scale(0x6aa8ff, 0.3 + 0.7 * l), a * 0.45);
                        let cell = if sl == 0 {
                            if cls == 10 && cl < 2 {
                                Cell::new('·', 0xb08a40, 0x000000)
                            } else {
                                Cell::new(' ', 0x000000, 0x000000)
                            }
                        } else {
                            let ch = ramp(&P_RAMP, (l * albedo * 1.15 + a * 0.1).min(1.0));
                            Cell::new(if ch == ' ' { '.' } else { ch }, fg, color::scale(fg, 0.22))
                        };
                        self.lut.push(cell);
                    }
                }
            }
        }
    }
}

impl Effect for Planet {
    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (w, h) = (g.cols, g.rows);
        self.sky.reset(g, 0x010106, 0x020208);
        if self.surf.len() != PW * PH {
            self.build_textures();
            self.build_lut();
        }
        let pcx = w as f32 * 0.56;
        let pcy = h as f32 * 0.5;
        let rad = (h as f32 * ASPECT * 0.42).min(w as f32 * 0.3).max(1.5);
        let halo = (rad * 0.06).max(1.5);
        // światło z lewej, z góry, lekko od widza
        let (lx, ly, lz) = (-0.66f32, -0.36f32, 0.66f32);
        let ln = (lx * lx + ly * ly + lz * lz).sqrt();
        let (lx, ly, lz) = (lx / ln, ly / ln, lz / ln);
        let tilt = 0.4f32; // nachylenie osi obrotu
        let (ct, st) = (tilt.cos(), tilt.sin());
        self.cells.clear();
        let mut free = vec![true; w * h];
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                let dx = (x as f32 + 0.5 - pcx) / rad;
                let dy = (y as f32 + 0.5 - pcy) * ASPECT / rad;
                let r2 = dx * dx + dy * dy;
                if r2 < 1.0 {
                    free[i] = false;
                    let nz = (1.0 - r2).sqrt();
                    let ndl = dx * lx + dy * ly + nz * lz;
                    let l = ndl.max(0.0).powf(0.8);
                    let sl = (l * (P_SL - 1) as f32).round() as usize;
                    let atm = ((1.0 - nz).powi(3) * (0.25 + 0.75 * (ndl + 0.3).clamp(0.0, 1.0)) * (P_ATM - 1) as f32).round() as usize;
                    // współrzędne na planecie (oś nachylona)
                    let (px, py) = (dx * ct - dy * st, dx * st + dy * ct);
                    let lat = (-py).clamp(-1.0, 1.0).asin();
                    let lon = px.atan2(nz);
                    let lo = ((lon / TAU + 0.5) * PW as f32).rem_euclid(PW as f32) as usize % PW;
                    let la = (((0.5 - lat / PI) * PH as f32) as usize).min(PH - 1);
                    self.cells.push(PCell { idx: i as u32, lon: lo as u16, lat: la as u16, sh: (sl * P_ATM + atm.min(P_ATM - 1)) as u8 });
                } else {
                    let d = r2.sqrt() * rad;
                    if d < rad + halo {
                        // poświata atmosfery wokół brzegu (od strony światła)
                        free[i] = false;
                        let lit = ((dx * lx + dy * ly) / r2.sqrt() + 0.35).clamp(0.0, 1.0);
                        let v = quant((1.0 - (d - rad) / halo).powi(2) * lit, 6);
                        let b0 = self.sky.bg[i].bg;
                        let bg = color::lerp(b0, 0x10285a, v * 0.8);
                        let ch = if v > 0.5 { '·' } else { ' ' };
                        self.sky.bg[i] = Cell::new(ch, color::lerp(bg, 0x5a8ae0, v), bg);
                    } else if d < rad + halo * 3.0 {
                        free[i] = false;
                    }
                }
            }
        }
        self.sky.scatter(&mut cx.rng, w * h / 40 + 4, 0.8, |x, y| free[y * w + x]);
        self.last = (usize::MAX, usize::MAX);
        self.sky.draw(g, cx.t);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        self.sky.twinkle(g, cx.t);
        let rot = cx.t / Self::PERIOD * PW as f32;
        let shift = (rot as usize) % PW;
        let cshift = ((rot * 1.18) as usize) % PW;
        if (shift, cshift) == self.last {
            return;
        }
        self.last = (shift, cshift);
        let stride = P_SL * P_ATM * P_CL;
        for c in &self.cells {
            let row = c.lat as usize * PW;
            let li = (c.lon as usize + PW - shift) % PW;
            let ci = (c.lon as usize + PW - cshift) % PW;
            let s = self.surf[row + li] as usize;
            let cl = self.cloud[row + ci] as usize;
            g.cells[c.idx as usize] = self.lut[s * stride + c.sh as usize * P_CL + cl];
        }
    }
}

pub fn planet() -> Box<dyn Effect> {
    Box::new(Planet::default())
}
