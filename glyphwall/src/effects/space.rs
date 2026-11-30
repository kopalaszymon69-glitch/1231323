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
// Kolory ustawiane przez użytkownika
// ---------------------------------------------------------------------------

/// Kolory domyślne z listy slotów.
pub(super) fn slot_defaults<const N: usize>(slots: &[ColorSlot; N]) -> [u32; N] {
    std::array::from_fn(|i| slots[i].default)
}

/// Przepisuje kolory od użytkownika (brakujące = domyślne).
pub(super) fn apply_colors<const N: usize>(dst: &mut [u32; N], slots: &[ColorSlot; N], src: &[u32]) {
    for i in 0..N {
        dst[i] = src.get(i).copied().unwrap_or(slots[i].default) & 0xFFFFFF;
    }
}

/// RGB → (barwa w stopniach, nasycenie, jasność).
fn to_hsv(c: u32) -> (f32, f32, f32) {
    let (r, g, b) = color::to_f(c);
    let mx = r.max(g).max(b);
    let d = mx - r.min(g).min(b);
    let h = if d < 1e-6 {
        0.0
    } else if mx == r {
        60.0 * ((g - b) / d).rem_euclid(6.0)
    } else if mx == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    (h, if mx > 0.0 { d / mx } else { 0.0 }, mx)
}

/// Kolor pochodny `c` (zaprojektowany dla koloru bazowego `base`) po zmianie
/// bazy na `new`: obrót barwy, nasycenie i jasność w tych samych proporcjach.
/// Dla `new == base` zwraca dokładnie `c` – domyślny wygląd się nie zmienia.
pub(super) fn tint(c: u32, base: u32, new: u32) -> u32 {
    if base == new {
        return c;
    }
    let (hc, sc, vc) = to_hsv(c);
    let (hb, sb, vb) = to_hsv(base);
    let (hn, sn, vn) = to_hsv(new);
    let (h, s) = if sb >= 0.08 {
        (hc + hn - hb, sc * sn / sb)
    } else {
        // baza szara (np. biel): przejmij barwę i nasycenie nowego koloru
        (if sn >= 0.08 { hn } else { hc }, sc + sn)
    };
    // jasność: proporcjonalnie, a dla bardzo ciemnej bazy (tło) – przesunięcie
    let v = if vb >= 0.12 { vc * vn / vb } else { vc + vn - vb };
    color::hsv(h, s.clamp(0.0, 1.0), v.clamp(0.0, 1.0))
}

// ---------------------------------------------------------------------------
// Niebo: statyczne tło + migoczące gwiazdy
// ---------------------------------------------------------------------------

const STAR_LV: f32 = 10.0;
/// Odcienie gwiazd (dla gwiazd białych; przy innym kolorze – przebarwione).
const STAR_TINTS: [u32; 6] = [0xffffff, 0xf4f6ff, 0xd4e0ff, 0xbcd0ff, 0xffefd4, 0xffdcb8];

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
            let len = self.bg.len();
            self.bg.resize(len + g.cols, Cell::new(' ', c, c));
        }
        self.cur.clear();
        self.cur.extend_from_slice(&self.bg);
    }

    /// Rozsiewa ok. `n` gwiazd w kolorze `star` tam, gdzie `ok(x, y)`
    /// (najjaśniejsze mają jasność `max_b`).
    fn scatter(&mut self, rng: &mut Rng, n: usize, max_b: f32, star: u32, ok: impl Fn(usize, usize) -> bool) {
        if self.cols == 0 || self.rows == 0 {
            return;
        }
        let tints = STAR_TINTS.map(|t| tint(t, 0xffffff, star));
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
            let tint = rng.pick(&tints);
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

/// Gradienty śladu (zaprojektowane dla kolorów bazowych MET_*_BASE).
const MET_COOL: [(f32, u32); 5] = [(0.0, 0x1a1c4a), (0.3, 0x34548e), (0.55, 0x7ca2e0), (0.8, 0xd6e6ff), (1.0, 0xffffff)];
const MET_WARM: [(f32, u32); 5] = [(0.0, 0x34120a), (0.3, 0x7e3c18), (0.55, 0xd88c40), (0.8, 0xffdc9c), (1.0, 0xfffcf0)];
const MET_COOL_BASE: u32 = 0x7ca2e0;
const MET_WARM_BASE: u32 = 0xd88c40;
const MET_LV: usize = 11; // poziomy jasności śladu (0..=MET_LV)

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
    /// Paleta śladu [chłodna, ciepła] dla poziomów 0..=MET_LV.
    pal: [[u32; MET_LV + 1]; 2],
    /// Kolor głowy [chłodna, ciepła].
    heads: [u32; 2],
}

impl Trails {
    fn reset(&mut self, cap: usize, tau: f32, cool: u32, warm: u32) {
        self.buf.clear();
        self.buf.resize(cap.max(1), Spark::default());
        self.head = 0;
        self.tau = tau;
        for i in 0..=MET_LV {
            let v = i as f32 / MET_LV as f32;
            self.pal[0][i] = tint(gradient(&MET_COOL, v), MET_COOL_BASE, cool);
            self.pal[1][i] = tint(gradient(&MET_WARM, v), MET_WARM_BASE, warm);
        }
        self.heads = [tint(0xf2f6ff, MET_COOL_BASE, cool), tint(0xfff4dc, MET_WARM_BASE, warm)];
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
            let li = (self.heat(&s, t).clamp(0.0, 1.0) * MET_LV as f32).round() as usize;
            let v = li as f32 / MET_LV as f32;
            let idx = s.idx as usize;
            let bgc = sky.cur[idx].bg;
            let fg = color::lerp(bgc, self.pal[s.warm as usize][li], (v / 0.2).min(1.0));
            let ch = if v > 0.28 {
                s.ch
            } else if v > 0.13 {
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

    fn draw_head(&self, g: &mut Grid, sky: &Sky, trails: &Trails, ground: &[u16]) {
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
        let fg = color::lerp(bgc, trails.heads[self.warm as usize], 0.35 + 0.65 * v);
        g.cells[idx] = Cell::new(if v > 0.75 { '✦' } else { '*' }, fg, bgc);
    }
}

// ===========================================================================
// Gwiaździste niebo
// ===========================================================================

static STARRY_SLOTS: [ColorSlot; 4] = [
    ColorSlot { id: "bg", name: "Tło", default: 0x01020a },
    ColorSlot { id: "stars", name: "Gwiazdy", default: 0xffffff },
    ColorSlot { id: "milky_way", name: "Droga Mleczna", default: 0x7a80b0 },
    ColorSlot { id: "meteor", name: "Spadająca gwiazda", default: MET_COOL_BASE },
];

#[derive(Default)]
struct StarrySky {
    col: [u32; 4],
    sky: Sky,
    trails: Trails,
    met: Meteor,
    next: f32,
}

impl Effect for StarrySky {
    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let [bg, stars, milky, meteor] = self.col;
        let d = slot_defaults(&STARRY_SLOTS);
        let (w, h) = (g.cols, g.rows);
        self.sky.reset(g, bg, tint(0x060917, d[0], bg));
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
        let haze = tint(0x14163a, d[2], milky);
        for (i, &v) in band.iter().enumerate() {
            if v < 0.05 {
                continue;
            }
            let b0 = self.sky.bg[i].bg;
            let bgc = color::lerp(b0, haze, quant(v, 8) * 0.7);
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
            let fg = color::lerp(bgc, milky, 0.25 + 0.5 * quant(v, 6));
            self.sky.bg[i] = Cell::new(ch, fg, bgc);
        }
        // gwiazdy – gęściej w paśmie
        let n = w * h / 16 + 4;
        self.sky.scatter(&mut cx.rng, n, 0.95, stars, |x, y| {
            let p = (hash2(x as i32, y as i32 + 999) & 0xFF) as f32 / 255.0;
            p < 0.4 + 0.6 * band[y * w + x]
        });
        self.trails.reset(256, 0.2, meteor, meteor);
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
            self.met = Meteor::new(x, y, ang, r.range(60.0, 90.0), r.range(0.5, 0.9), r.range(0.8, 1.0), false);
            self.next = r.range(7.0, 18.0);
        }
        self.met.advance(cx.dt, cx.t, g, &self.sky, &mut self.trails, &[]);
        self.trails.update(g, &self.sky, cx.t);
        self.met.draw_head(g, &self.sky, &self.trails, &[]);
    }

    fn colors(&self) -> &'static [ColorSlot] {
        &STARRY_SLOTS
    }

    fn set_colors(&mut self, colors: &[u32]) {
        apply_colors(&mut self.col, &STARRY_SLOTS, colors);
    }
}

pub fn starry_sky() -> Box<dyn Effect> {
    Box::new(StarrySky { col: slot_defaults(&STARRY_SLOTS), ..Default::default() })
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
const HYP_LV: usize = 9; // poziomy jasności smug (0..=HYP_LV)

static HYPER_SLOTS: [ColorSlot; 3] = [
    ColorSlot { id: "bg", name: "Tło", default: 0x000004 },
    ColorSlot { id: "stars", name: "Smugi gwiazd", default: 0x6e98dc },
    ColorSlot { id: "glow", name: "Poświata w środku", default: 0x060c22 },
];

#[derive(Default)]
struct Hyperspace {
    col: [u32; 3],
    stars: Vec<HStar>,
    bg: Vec<Cell>,
    drawn: Vec<u32>,
    pal: [u32; HYP_LV + 1],
    cols: usize,
    rows: usize,
    wx: f32,
    wy: f32,
}

impl Hyperspace {
    const SPEED: f32 = 0.26;
    const TRAIL: f32 = 0.065;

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
        let [bgcol, stars, glow] = self.col;
        self.cols = g.cols;
        self.rows = g.rows;
        // gwiazdy rodzą się blisko środka i rozlatują na boki
        self.wx = g.cols as f32 * 0.16;
        self.wy = g.rows as f32 * ASPECT * 0.16;
        for (i, p) in self.pal.iter_mut().enumerate() {
            *p = tint(gradient(&HYP_PAL, i as f32 / HYP_LV as f32), HYPER_SLOTS[1].default, stars);
        }
        // tło: delikatna poświata w środku (cel skoku)
        self.bg.clear();
        let s = (g.cols as f32).min(g.rows as f32 * ASPECT).max(1.0) * 0.5;
        for y in 0..g.rows {
            for x in 0..g.cols {
                let dx = x as f32 + 0.5 - g.cols as f32 * 0.5;
                let dy = (y as f32 + 0.5 - g.rows as f32 * 0.5) * ASPECT;
                let r = (dx * dx + dy * dy).sqrt() / s;
                let c = color::lerp(bgcol, glow, quant((1.0 - r / 1.8).max(0.0).powi(3), 16));
                self.bg.push(Cell::new(' ', c, c));
            }
        }
        g.cells.copy_from_slice(&self.bg);
        let n = (g.cols * g.rows / 105).clamp(12, 800);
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
            // ogon = pozycja sprzed chwili (stała w czasie, nie w klatkach)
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
                let li = ((b * (0.2 + 0.8 * f)).clamp(0.0, 1.0) * HYP_LV as f32).round() as usize;
                let v = li as f32 / HYP_LV as f32;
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
                g.cells[idx] = Cell::new(ch, color::lerp(bgc, self.pal[li], (v / 0.25).min(1.0)), bgc);
                if self.drawn.len() < self.drawn.capacity() {
                    self.drawn.push(idx as u32);
                }
            }
        }
    }

    fn colors(&self) -> &'static [ColorSlot] {
        &HYPER_SLOTS
    }

    fn set_colors(&mut self, colors: &[u32]) {
        apply_colors(&mut self.col, &HYPER_SLOTS, colors);
    }
}

pub fn hyperspace() -> Box<dyn Effect> {
    Box::new(Hyperspace { col: slot_defaults(&HYPER_SLOTS), ..Default::default() })
}

// ===========================================================================
// Deszcz meteorów
// ===========================================================================

static SHOWER_SLOTS: [ColorSlot; 5] = [
    ColorSlot { id: "bg", name: "Tło", default: 0x01020a },
    ColorSlot { id: "stars", name: "Gwiazdy", default: 0xffffff },
    ColorSlot { id: "cool", name: "Meteory chłodne", default: MET_COOL_BASE },
    ColorSlot { id: "warm", name: "Meteory ciepłe", default: MET_WARM_BASE },
    ColorSlot { id: "hills", name: "Wzgórza", default: 0x030407 },
];

#[derive(Default)]
struct MeteorShower {
    col: [u32; 5],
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
        let [bg, stars, cool, warm, land] = self.col;
        let (w, h) = (g.cols, g.rows);
        self.sky.reset(g, bg, tint(0x0d1126, SHOWER_SLOTS[0].default, bg));
        // sylwetka wzgórz na dole
        self.ground.clear();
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
        self.sky.scatter(&mut cx.rng, w * h / 34 + 4, 0.85, stars, |x, y| y + 1 < ground[x] as usize);
        self.trails.reset(900, 0.3, cool, warm);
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
            self.next = cx.rng.range(0.5, 1.6);
        }
        for m in self.mets.iter_mut() {
            m.advance(cx.dt, cx.t, g, &self.sky, &mut self.trails, &self.ground);
        }
        self.trails.update(g, &self.sky, cx.t);
        for m in &self.mets {
            m.draw_head(g, &self.sky, &self.trails, &self.ground);
        }
    }

    fn colors(&self) -> &'static [ColorSlot] {
        &SHOWER_SLOTS
    }

    fn set_colors(&mut self, colors: &[u32]) {
        apply_colors(&mut self.col, &SHOWER_SLOTS, colors);
    }
}

pub fn meteor_shower() -> Box<dyn Effect> {
    Box::new(MeteorShower { col: slot_defaults(&SHOWER_SLOTS), ..Default::default() })
}

// ===========================================================================
// Galaktyka spiralna
// ===========================================================================

const G_ANG: usize = 1024; // rozdzielczość kąta fazy spirali
const G_RB: usize = 48; // pasma promienia tekstury
const G_TA: usize = 256; // rozdzielczość kąta tekstury
const G_CB: usize = 8; // pasma promienia kolorów
const G_RAMP: [char; 11] = [' ', '.', '·', ':', '-', '=', '+', '*', '%', '#', '@'];

static GALAXY_SLOTS: [ColorSlot; 5] = [
    ColorSlot { id: "bg", name: "Tło", default: 0x010106 },
    ColorSlot { id: "core", name: "Jądro", default: 0xffe0a8 },
    ColorSlot { id: "arms", name: "Ramiona", default: 0x9cacf0 },
    ColorSlot { id: "outer", name: "Skraj ramion", default: 0x8a7ee0 },
    ColorSlot { id: "stars", name: "Gwiazdy", default: 0xffffff },
];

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
    col: [u32; 5],
    sky: Sky,
    cells: Vec<GCell>,
    arm: Vec<f32>,
    tex: Vec<f32>,
    pal: Vec<u32>,
    lvl: Vec<u8>,
    last: i32,
}

impl Galaxy {
    const OMEGA: f32 = TAU / 240.0; // jeden obrót na 4 minuty
}

impl Effect for Galaxy {
    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let [bgcol, core_c, arms_c, outer_c, stars] = self.col;
        let d = slot_defaults(&GALAXY_SLOTS);
        let (w, h) = (g.cols, g.rows);
        self.sky.reset(g, bgcol, tint(0x020208, d[0], bgcol));
        let glow_c = tint(0x16121e, d[0], bgcol);
        let (gx, gy) = (w as f32 * 0.5, h as f32 * 0.5);
        // nachylenie dysku i kąt położenia
        let (incl, pa) = (0.6f32, -0.35f32);
        let (cp, sp) = (pa.cos(), pa.sin());
        let hx = (cp * cp + incl * incl * sp * sp).sqrt();
        let hy = (sp * sp + incl * incl * cp * cp).sqrt();
        let rad = ((w as f32 * 0.5 / hx).min(h as f32 * ASPECT * 0.5 / hy) * 0.85).max(2.0);
        let wind = 1.0 / (20f32.to_radians()).tan();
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
                let env = 1.25 * (-r / 0.6).exp() * (1.0 - smooth(0.62, 1.05, r)) * smooth(0.04, 0.2, r);
                let glow = (core * 0.45 + env * 0.3).min(1.0);
                let bg0 = self.sky.bg[y * w + x].bg;
                let bg = color::lerp(bg0, glow_c, quant(glow, 8));
                self.sky.bg[y * w + x] = Cell::new(' ', bg, bg);
                self.cells.push(GCell {
                    idx: (y * w + x) as u32,
                    a,
                    core,
                    env,
                    dith: ((hash2(x as i32, y as i32 + 31) & 0xFFFF) as f32 / 65535.0 - 0.5) * 0.05,
                    bg,
                    rb: ((r / 1.12 * G_RB as f32) as usize).min(G_RB - 1) as u8,
                    cb: ((r / 1.0 * G_CB as f32) as usize).min(G_CB - 1) as u8,
                });
            }
        }
        // profil ramienia (2 ramiona) i tekstura w układzie spirali
        self.arm = (0..G_ANG).map(|i| (0.5 + 0.5 * (2.0 * i as f32 / G_ANG as f32 * TAU).cos()).powf(2.6)).collect();
        self.tex.clear();
        for rb in 0..G_RB {
            for j in 0..G_TA {
                // grudki wydłużone wzdłuż ramion
                let n = fbm_wrap(j as f32 / G_TA as f32 * 16.0, rb as f32 * 0.12, 16.0, 4, 31);
                self.tex.push(n);
            }
        }
        // paleta: jądro (żółtawe) → ramiona (niebieskie) → skraj (fioletowy)
        let stops = [
            (0.0, tint(0xfff2cc, d[1], core_c)),
            (0.14, core_c),
            (0.32, tint(0xd8d0e4, d[2], arms_c)),
            (0.5, arms_c),
            (0.75, outer_c),
            (1.0, tint(0x6a56b8, d[3], outer_c)),
        ];
        let lv = G_RAMP.len();
        self.pal.clear();
        for cb in 0..G_CB {
            let base = gradient(&stops, (cb as f32 + 0.5) / G_CB as f32);
            let hot = color::lerp(base, 0xffffff, 0.7);
            for l in 0..lv {
                let f = l as f32 / (lv - 1) as f32;
                let mut c = color::scale(base, 0.45 + 0.55 * f);
                if f > 0.8 {
                    c = color::lerp(c, hot, (f - 0.8) * 2.0 / 0.7);
                }
                self.pal.push(c);
            }
        }
        // jasność 0..1 → poziom rampy (z korekcją gamma)
        self.lvl = (0..256).map(|i| ((i as f32 / 255.0).powf(0.8) * (lv - 1) as f32).round() as u8).collect();
        let n = w * h / 45 + 4;
        self.sky.scatter(&mut cx.rng, n, 0.8, stars, |x, y| !inside[y * w + x]);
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
            let v = c.core + c.env * (0.02 + arm * (0.45 + 0.8 * tx)) + c.dith;
            let l = self.lvl[(v.clamp(0.0, 1.0) * 255.0) as usize] as usize;
            let idx = c.idx as usize;
            g.cells[idx] = if l == 0 {
                self.sky.cur[idx]
            } else {
                Cell::new(G_RAMP[l], self.pal[c.cb as usize * lv + l], c.bg)
            };
        }
    }

    fn colors(&self) -> &'static [ColorSlot] {
        &GALAXY_SLOTS
    }

    fn set_colors(&mut self, colors: &[u32]) {
        apply_colors(&mut self.col, &GALAXY_SLOTS, colors);
    }
}

pub fn galaxy() -> Box<dyn Effect> {
    Box::new(Galaxy { col: slot_defaults(&GALAXY_SLOTS), ..Default::default() })
}

// ===========================================================================
// Czarna dziura
// ===========================================================================

const BH_RB: usize = 40;
const BH_TA: usize = 256;
const BH_RAMP: [char; 11] = [' ', '.', '·', ':', '-', '=', '+', '*', '#', '%', '@'];

static BH_SLOTS: [ColorSlot; 6] = [
    ColorSlot { id: "bg", name: "Tło", default: 0x010104 },
    ColorSlot { id: "shadow", name: "Cień horyzontu", default: 0x000000 },
    ColorSlot { id: "ember", name: "Żar zewnętrzny", default: 0xb8460e },
    ColorSlot { id: "disk", name: "Dysk akrecyjny", default: 0xf08a2a },
    ColorSlot { id: "hot", name: "Najgorętsze światło", default: 0xfff4e0 },
    ColorSlot { id: "stars", name: "Gwiazdy", default: 0xffffff },
];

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
    col: [u32; 6],
    sky: Sky,
    cells: Vec<BCell>,
    tex: Vec<f32>,
    rot: Vec<i32>,
    pal: Vec<u32>,
    mote_col: [u32; 2],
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
        let [bgcol, shadow, ember, disk_c, hot, stars] = self.col;
        let d = slot_defaults(&BH_SLOTS);
        let (w, h) = (g.cols, g.rows);
        self.sky.reset(g, bgcol, tint(0x030206, d[0], bgcol));
        self.cx = w as f32 * 0.5;
        self.cy = h as f32 * 0.5;
        let s = (w as f32).min(h as f32 * ASPECT).max(4.0);
        self.rs = s * 0.18;
        self.rin = self.rs * 1.55;
        self.rout = (self.rs * 4.0).min(w as f32 * 0.48).max(self.rin + 1.0);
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
                let dist = (dx * dx + dy * dy).sqrt();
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
                } else if dist < rs {
                    self.sky.bg[i] = Cell::new(' ', shadow, shadow);
                } else if dist < rl {
                    let f = ((dist - rs) / (rl - rs)).clamp(0.0, 1.0);
                    let rho_l = rin + f * span * 0.6;
                    let dop = 1.0 - 0.3 * psi.cos();
                    // wewnętrzna krawędź = pierścień fotonowy (najjaśniejsza)
                    let ring = (1.0 - f / 0.18).max(0.0);
                    let base = ((1.0 - f).powf(0.7) * (0.55 + 0.35 * up + 0.2 * dn) + 0.5 * ring) * dop;
                    self.cells.push(BCell { idx: i as u32, a: ang(psi), base, rb: rb_of(rho_l), kind: if ring > 0.0 { 2 } else { 1 } });
                } else if disk {
                    self.cells.push(BCell { idx: i as u32, a: ang(wv.atan2(u)), base: (prof * dop * 0.85).min(1.3), rb: rb_of(rho), kind: 0 });
                } else {
                    free[i] = dist > rs * 1.9 && rho > rout * 1.15;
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
        // paleta: ciemny żar → pomarańczowy dysk → białe, najgorętsze wnętrze
        let stops = [
            (0.0, bgcol),
            (0.1, tint(0x2a0a04, d[2], ember)),
            (0.25, tint(0x6a1e06, d[2], ember)),
            (0.45, ember),
            (0.65, disk_c),
            (0.82, tint(0xffc878, d[3], disk_c)),
            (1.0, hot),
        ];
        self.pal = (0..BH_RAMP.len()).map(|l| gradient(&stops, l as f32 / (BH_RAMP.len() - 1) as f32)).collect();
        self.mote_col = [tint(0x803010, d[2], ember), tint(0xfff0d0, d[4], hot)];
        self.sky.scatter(&mut cx.rng, w * h / 40 + 4, 0.8, stars, |x, y| free[y * w + x]);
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
            g.cells[idx] = if l == 0 { self.sky.cur[idx] } else { Cell::new(BH_RAMP[l], self.pal[l], bgc) };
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
                g.cells[idx] = Cell::new(ch, color::lerp(self.mote_col[0], self.mote_col[1], v), bgc);
                if self.drawn.len() < self.drawn.capacity() {
                    self.drawn.push(idx as u32);
                }
            }
        }
    }

    fn colors(&self) -> &'static [ColorSlot] {
        &BH_SLOTS
    }

    fn set_colors(&mut self, colors: &[u32]) {
        apply_colors(&mut self.col, &BH_SLOTS, colors);
    }
}

pub fn black_hole() -> Box<dyn Effect> {
    Box::new(BlackHole { col: slot_defaults(&BH_SLOTS), ..Default::default() })
}

// ===========================================================================
// Układ planetarny
// ===========================================================================

static SOLAR_SLOTS: [ColorSlot; 6] = [
    ColorSlot { id: "bg", name: "Tło", default: 0x010207 },
    ColorSlot { id: "sun", name: "Słońce", default: 0xf4a030 },
    ColorSlot { id: "orbits", name: "Orbity", default: 0x262e42 },
    ColorSlot { id: "rocky", name: "Planety skaliste", default: 0x4c90e2 },
    ColorSlot { id: "giants", name: "Gazowe olbrzymy", default: 0xd8aa74 },
    ColorSlot { id: "stars", name: "Gwiazdy i księżyce", default: 0xffffff },
];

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

/// Planety: znak, kolor domyślny, liczba księżyców, pierścień, olbrzym (slot koloru).
const PLANETS: [(char, u32, u8, bool, bool); 7] = [
    ('•', 0xa49c94, 0, false, false), // Merkury
    ('●', 0xe2cc94, 0, false, false), // Wenus
    ('●', 0x4c90e2, 1, false, false), // Ziemia
    ('•', 0xd0663e, 0, false, false), // Mars
    ('●', 0xd8aa74, 2, false, true),  // Jowisz
    ('●', 0xe6d09c, 0, true, true),   // Saturn
    ('●', 0x6a92ea, 1, false, true),  // Neptun
];

#[derive(Default)]
struct Solar {
    col: [u32; 6],
    sky: Sky,
    bodies: Vec<Body>,
    drawn: Vec<u32>,
    ring_col: u32,
    moon_col: u32,
    cx: f32,
    cy: f32,
    k: f32,
    sun_r: f32,
}

impl Effect for Solar {
    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let [bgcol, sun, orbits, rocky, giants, stars] = self.col;
        let d = slot_defaults(&SOLAR_SLOTS);
        let (w, h) = (g.cols, g.rows);
        self.sky.reset(g, bgcol, tint(0x020309, d[0], bgcol));
        self.ring_col = tint(0x9c8c68, d[4], giants);
        self.moon_col = tint(0xc4c4cc, d[5], stars);
        self.cx = w as f32 * 0.5;
        self.cy = h as f32 * 0.5;
        let s = (w as f32).min(h as f32 * ASPECT).max(4.0);
        self.sun_r = (s * 0.05).clamp(0.8, 7.0);
        // liczba planet zależna od miejsca (orbity nie mogą się zlewać)
        let n = if w >= 60 && h >= 44 {
            7
        } else if w >= 60 && h >= 30 {
            6
        } else if w >= 30 {
            5
        } else {
            3
        };
        let pick: &[usize] = match n {
            7 => &[0, 1, 2, 3, 4, 5, 6],
            6 => &[1, 2, 3, 4, 5, 6],
            5 => &[0, 2, 3, 4, 5],
            _ => &[2, 4, 5],
        };
        let a_max = (w as f32 * 0.47 - 1.0).max(1.0);
        let a_min = (self.sun_r * 3.6 + 2.0).min(a_max * 0.3);
        self.k = ((h as f32 * ASPECT * 0.5 - 1.5) / a_max).clamp(0.15, 0.5);
        // słońce z poświatą (statyczne)
        let (sun_core, sun_glow, sun_spark) = (tint(0xfff2c8, d[1], sun), tint(0x5a2c06, d[1], sun), tint(0xffb040, d[1], sun));
        let glow_r = self.sun_r * 3.4;
        let mut empty = vec![true; w * h];
        for y in 0..h {
            for x in 0..w {
                let dx = x as f32 + 0.5 - self.cx;
                let dy = (y as f32 + 0.5 - self.cy) * ASPECT;
                let dist = (dx * dx + dy * dy).sqrt();
                let i = y * w + x;
                let b0 = self.sky.bg[i].bg;
                if dist < self.sun_r {
                    // tarcza: jasny środek → brzeg (kolor tła = pełna komórka)
                    let f = dist / self.sun_r;
                    let c = color::lerp(sun_core, sun, quant(f * f, 8));
                    self.sky.bg[i] = Cell::new(' ', c, c);
                    empty[i] = false;
                } else if dist < glow_r {
                    // poświata: gradient tła + rzadkie iskry korony
                    let f = (dist - self.sun_r) / (glow_r - self.sun_r);
                    let gl = quant((1.0 - f).powf(2.2), 12);
                    let bgc = color::lerp(b0, sun_glow, gl);
                    let ch = if f < 0.5 && hash2(x as i32, y as i32) % 5 < 1 { '·' } else { ' ' };
                    self.sky.bg[i] = Cell::new(ch, color::lerp(bgc, sun_spark, 0.5), bgc);
                    empty[i] = false;
                }
            }
        }
        // orbity: kropki co ~1,9 kolumny, w przygaszonym kolorze planety
        self.bodies.clear();
        for (k, &pi) in pick.iter().enumerate() {
            let (ch, def, moons, ring, giant) = PLANETS[pi];
            let col = if giant { tint(def, d[4], giants) } else { tint(def, d[3], rocky) };
            let orbit_col = color::lerp(orbits, col, 0.22);
            let f = if n > 1 { k as f32 / (n - 1) as f32 } else { 1.0 };
            let a = a_min + (a_max - a_min) * f.powf(1.15);
            let b = a * self.k;
            let mut th = 0.0f32;
            while th < TAU {
                let (x, y) = (self.cx + a * th.cos(), self.cy + b * th.sin() / ASPECT);
                let (ix, iy) = (x.floor() as i32, y.floor() as i32);
                if ix >= 0 && iy >= 0 && (ix as usize) < w && (iy as usize) < h {
                    let i = iy as usize * w + ix as usize;
                    if empty[i] {
                        let bgc = self.sky.bg[i].bg;
                        self.sky.bg[i] = Cell::new('·', orbit_col, bgc);
                        empty[i] = false;
                    }
                }
                let sp = (a * a * th.sin().powi(2) + b * b * th.cos().powi(2)).sqrt().max(0.2);
                th += 1.9 / sp;
            }
            let per = 9.0 * ((a / a_min.max(0.5)).max(1.0)).powf(1.5);
            self.bodies.push(Body { a, per, ph: cx.rng.range(0.0, TAU), ch, col, moons, ring });
            // pas planetoid między Marsem a Jowiszem
            if pi == 3 && n >= 6 {
                let belt = tint(0x3a3632, d[2], orbits);
                let a2 = a + (a_max - a_min) / (n - 1) as f32 * 0.5;
                for _ in 0..(a2 * 0.9) as usize {
                    let th = cx.rng.range(0.0, TAU);
                    let rr = a2 * cx.rng.range(0.94, 1.06);
                    let (x, y) = (self.cx + rr * th.cos(), self.cy + rr * self.k * th.sin() / ASPECT);
                    let (ix, iy) = (x.floor() as i32, y.floor() as i32);
                    if ix >= 0 && iy >= 0 && (ix as usize) < w && (iy as usize) < h {
                        let i = iy as usize * w + ix as usize;
                        if empty[i] {
                            let bgc = self.sky.bg[i].bg;
                            self.sky.bg[i] = Cell::new('.', belt, bgc);
                            empty[i] = false;
                        }
                    }
                }
            }
        }
        self.sky.scatter(&mut cx.rng, w * h / 60 + 3, 0.6, stars, |x, y| empty[y * w + x]);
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
                put(g, &mut self.drawn, &self.sky, px - 1.0, py, '-', self.ring_col);
                put(g, &mut self.drawn, &self.sky, px + 1.0, py, '-', self.ring_col);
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
                put(g, &mut self.drawn, &self.sky, mx, my, '·', self.moon_col);
            }
        }
    }

    fn colors(&self) -> &'static [ColorSlot] {
        &SOLAR_SLOTS
    }

    fn set_colors(&mut self, colors: &[u32]) {
        apply_colors(&mut self.col, &SOLAR_SLOTS, colors);
    }
}

pub fn solar_system() -> Box<dyn Effect> {
    Box::new(Solar { col: slot_defaults(&SOLAR_SLOTS), ..Default::default() })
}

// ===========================================================================
// Zorza polarna
// ===========================================================================

const AU_LV: usize = 7;
const AU_BANDS: usize = 10;
const AU_RAMP: [char; AU_LV] = [' ', '\'', '\'', ':', '!', '|', '|'];

static AURORA_SLOTS: [ColorSlot; 5] = [
    ColorSlot { id: "bg", name: "Tło", default: 0x010208 },
    ColorSlot { id: "low", name: "Zorza – dolna krawędź", default: 0x4cf0a0 },
    ColorSlot { id: "high", name: "Zorza – górne promienie", default: 0x7452b8 },
    ColorSlot { id: "mountains", name: "Góry", default: 0x070b13 },
    ColorSlot { id: "stars", name: "Gwiazdy", default: 0xffffff },
];

#[derive(Default)]
struct Aurora {
    col: [u32; 5],
    sky: Sky,
    ridge: Vec<u16>,
    tops: Vec<u16>,
    ends: Vec<u16>,
    cols: Vec<[f32; 6]>,
    coarse: Vec<[f32; 6]>,
    pal: Vec<u32>,
    bgt: Vec<u32>,
    pink: Vec<u32>,
    prof: Vec<f32>,
    lvl: Vec<u8>,
    acc: f32,
}

impl Aurora {
    const PROF_N: usize = 256;
    /// Najczęstsze przeliczanie wstęg (Hz) – przy wysokim FPS oszczędza procesor.
    const MAX_HZ: f32 = 20.0;
    /// Co ile kolumn liczymy wolnozmienny szum (pomiędzy – interpolacja).
    const STEP: usize = 4;

    /// Profil pionowy wstęgi (h = 0 dolna krawędź, 1 górny koniec), z tablicy.
    #[inline]
    fn profile(&self, h: f32, edge: f32) -> f32 {
        if h < 0.0 {
            (1.0 + h / edge).max(0.0)
        } else if h < 1.0 {
            self.prof[(h * Self::PROF_N as f32) as usize]
        } else {
            0.0
        }
    }
}

impl Effect for Aurora {
    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let [bgcol, low, high, far, stars] = self.col;
        let d = slot_defaults(&AURORA_SLOTS);
        let (w, h) = (g.cols, g.rows);
        self.sky.reset(g, bgcol, tint(0x0a1a2c, d[0], bgcol));
        // góry: dalsze (jaśniejsze, ze śniegiem) i bliższe (prawie czarne)
        self.ridge.clear();
        let (near, snow) = (tint(0x020305, d[3], far), tint(0x1a2332, d[3], far));
        for x in 0..w {
            let xf = x as f32;
            let sf = smooth(0.25, 0.78, fbm(xf * 0.02, 3.3, 5, 21));
            let sn = smooth(0.25, 0.75, fbm(xf * 0.035, 7.7, 4, 22));
            let rf = h as f32 * (0.86 - 0.22 * sf);
            let rn = h as f32 * (0.95 - 0.12 * sn);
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
                } else if y <= yf + 1 && rf < h as f32 * 0.71 {
                    // śnieg na najwyższych szczytach
                    Cell::new('▀', snow, far)
                } else {
                    Cell::new(' ', far, far)
                };
                self.sky.bg[i] = cell;
            }
        }
        let ridge = &self.ridge;
        self.sky.scatter(&mut cx.rng, w * h / 40 + 4, 0.75, stars, |x, y| y + 2 < ridge[x] as usize);
        self.cols = vec![[0.0; 6]; w];
        self.coarse = vec![[0.0; 6]; w / Self::STEP + 2];
        self.tops = self.ridge.clone();
        self.ends = self.ridge.clone();
        // paleta: zielony u dołu → turkus → fiolet u góry
        let stops = [
            (0.0, low),
            (0.25, tint(0x34e0aa, d[1], low)),
            (0.45, tint(0x2cb8b8, d[1], low)),
            (0.65, tint(0x4a7ac8, d[2], high)),
            (0.85, high),
            (1.0, tint(0x6040a0, d[2], high)),
        ];
        self.pal.clear();
        for b in 0..AU_BANDS {
            let base = gradient(&stops, b as f32 / (AU_BANDS - 1) as f32);
            for l in 0..AU_LV {
                self.pal.push(color::scale(base, 0.2 + 0.8 * l as f32 / (AU_LV - 1) as f32));
            }
        }
        // różowawa dolna frędzla
        let fringe = tint(0xd06aa0, d[2], high);
        self.pink = (0..AU_LV).map(|l| color::scale(fringe, 0.2 + 0.6 * l as f32 / (AU_LV - 1) as f32)).collect();
        // ostra dolna krawędź, szybkie wygaszanie ku górze
        self.prof = (0..Self::PROF_N)
            .map(|i| {
                let h = i as f32 / Self::PROF_N as f32;
                (1.0 - h).powi(2) * (0.6 + 0.4 * (-h * 6.0).exp())
            })
            .collect();
        // natężenie 0..1 → poziom (z korekcją gamma)
        self.lvl = (0..256).map(|i| ((i as f32 / 255.0).powf(0.75) * (AU_LV - 1) as f32).round() as u8).collect();
        // tło nieba lekko podświetlone przez zorzę (na wiersz i poziom)
        let lit = tint(0x06261c, d[1], low);
        self.bgt.clear();
        for y in 0..h {
            let sb = self.sky.bg[y * w].bg;
            for l in 0..AU_LV {
                self.bgt.push(color::lerp(sb, lit, l as f32 / (AU_LV - 1) as f32 * 0.55));
            }
        }
        self.acc = f32::MAX;
        self.sky.draw(g, cx.t);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        self.sky.twinkle(g, cx.t);
        self.acc += cx.dt;
        if self.acc < 1.0 / Self::MAX_HZ {
            return;
        }
        self.acc = 0.0;
        let (w, h) = (g.cols, g.rows);
        let (hf, t) = (h as f32, cx.t);
        // parametry wolnozmienne (co STEP kolumn): podstawa, wysokość, natężenie
        for (k, c) in self.coarse.iter_mut().enumerate() {
            let xf = (k * Self::STEP) as f32;
            // wstęga główna: falująca (fałdy) dolna krawędź
            let b1 = hf * (0.5 + 0.12 * (noise2(xf * 0.008 + t * 0.01, 1.7, 5) * 2.0 - 1.0) + 0.06 * (noise2(xf * 0.03 - t * 0.025, 4.2, 6) * 2.0 - 1.0));
            let h1 = hf * (0.24 + 0.24 * noise2(xf * 0.015 + t * 0.012, 9.1, 7));
            let i1 = smooth(0.28, 0.55, fbm(xf * 0.025 + t * 0.025, t * 0.015, 3, 8));
            // druga, słabsza i wyższa
            let b2 = hf * (0.3 + 0.08 * (noise2(xf * 0.009 - t * 0.01, 2.9, 15) * 2.0 - 1.0) + 0.04 * (noise2(xf * 0.04 + t * 0.02, 1.1, 19) * 2.0 - 1.0));
            let h2 = hf * (0.16 + 0.12 * noise2(xf * 0.025 - t * 0.012, 5.5, 16));
            let i2 = smooth(0.32, 0.6, fbm(xf * 0.03 - t * 0.02, 5.0 + t * 0.015, 3, 18));
            *c = [b1, h1, i1, b2, h2, i2];
        }
        // każda kolumna: interpolacja + własne pionowe promienie
        for x in 0..w {
            let xf = x as f32;
            let (k, f) = (x / Self::STEP, (x % Self::STEP) as f32 / Self::STEP as f32);
            let (a, b) = (self.coarse[k], self.coarse[k + 1]);
            let m = |i: usize| a[i] + (b[i] - a[i]) * f;
            let r1 = 0.2 + 0.8 * smooth(0.25, 0.75, noise2(xf * 0.5 + t * 0.1, t * 0.06, 9));
            let r2 = 0.2 + 0.8 * smooth(0.25, 0.75, noise2(xf * 0.6 - t * 0.08, t * 0.05 + 3.0, 17));
            let i1 = (1.5 * m(2) * r1).min(1.0);
            let i2 = (1.1 * m(5) * r2).min(1.0);
            // jaśniejsze promienie sięgają wyżej – postrzępiona górna granica
            self.cols[x] = [m(0), (m(1) * (0.45 + 0.75 * r1)).max(1.0), i1, m(3), (m(4) * (0.45 + 0.75 * r2)).max(1.0), i2];
        }
        for x in 0..w {
            let [b1, h1, i1, b2, h2, i2] = self.cols[x];
            let bottom = (self.ridge[x] as usize).min(h);
            // liczymy tylko pas, w którym wstęgi mogą świecić
            let top = ((b1 - h1).min(b2 - h2).floor().max(0.0) as usize).min(bottom);
            let end = ((b1.max(b2) + 2.0).max(0.0) as usize).clamp(top, bottom);
            for y in top..end {
                let yf = y as f32 + 0.5;
                let hh1 = (b1 - yf) / h1;
                let hh2 = (b2 - yf) / h2;
                let v1 = i1 * self.profile(hh1, 1.2 / h1);
                let v2 = i2 * self.profile(hh2, 1.2 / h2);
                let (v, hh) = if v1 >= v2 { (v1, hh1) } else { (v2, hh2) };
                let l = self.lvl[(v.clamp(0.0, 1.0) * 255.0) as usize] as usize;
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
            // komórki poza pasem mogły zostać z poprzedniej klatki
            for y in (self.tops[x] as usize)..top {
                let idx = y * w + x;
                g.cells[idx] = self.sky.cur[idx];
            }
            for y in end..(self.ends[x] as usize).min(bottom) {
                let idx = y * w + x;
                g.cells[idx] = self.sky.cur[idx];
            }
            self.tops[x] = top as u16;
            self.ends[x] = end as u16;
        }
    }

    fn colors(&self) -> &'static [ColorSlot] {
        &AURORA_SLOTS
    }

    fn set_colors(&mut self, colors: &[u32]) {
        apply_colors(&mut self.col, &AURORA_SLOTS, colors);
    }
}

pub fn aurora() -> Box<dyn Effect> {
    Box::new(Aurora { col: slot_defaults(&AURORA_SLOTS), ..Default::default() })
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
const P_RAMP: [char; 10] = [' ', '.', '·', ':', ';', '+', '*', '%', '#', '@'];
/// Klasy powierzchni: kolor domyślny, albedo, slot koloru (1 ocean, 2 ląd, 3 lód).
const P_SURF: [(u32, f32, usize); P_CLASSES] = [
    (0x123a7a, 0.34, 1), // 0 głęboki ocean
    (0x1a4f9c, 0.40, 1), // 1 ocean
    (0x2f78c0, 0.48, 1), // 2 płycizna
    (0xa8b070, 0.62, 2), // 3 nizina/plaża
    (0x4c9a44, 0.56, 2), // 4 trawa
    (0x2f7436, 0.50, 2), // 5 las
    (0xd0aa68, 0.72, 2), // 6 pustynia
    (0x8a7650, 0.6, 2),  // 7 wyżyny
    (0x9a8c7c, 0.66, 2), // 8 góry
    (0xecf2fa, 0.92, 3), // 9 lód i śnieg
    (0x56984a, 0.56, 2), // 10 ląd z miastami (nocą światła)
];

static PLANET_SLOTS: [ColorSlot; 6] = [
    ColorSlot { id: "bg", name: "Tło", default: 0x010106 },
    ColorSlot { id: "ocean", name: "Oceany", default: 0x1a4f9c },
    ColorSlot { id: "land", name: "Lądy", default: 0x4c9a44 },
    ColorSlot { id: "ice", name: "Lód i chmury", default: 0xecf2fa },
    ColorSlot { id: "atmosphere", name: "Atmosfera", default: 0x6aa8ff },
    ColorSlot { id: "stars", name: "Gwiazdy", default: 0xffffff },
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
    col: [u32; 6],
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

    /// Tablica wyglądu: klasa × oświetlenie × atmosfera × chmury → komórka.
    fn build_lut(&mut self) {
        let d = slot_defaults(&PLANET_SLOTS);
        let cloud = tint(0xeef2f8, d[3], self.col[3]);
        let atmo = self.col[4];
        let lights = tint(0xb08a40, d[2], self.col[2]);
        self.lut.clear();
        for (cls, &(def, alb, slot)) in P_SURF.iter().enumerate() {
            let base = tint(def, d[slot], self.col[slot]);
            for sl in 0..P_SL {
                let l = sl as f32 / (P_SL - 1) as f32;
                for atm in 0..P_ATM {
                    let a = atm as f32 / (P_ATM - 1) as f32;
                    for cl in 0..P_CL {
                        let c = cl as f32 / (P_CL - 1) as f32;
                        let surf = color::lerp(base, cloud, c * 0.85);
                        let albedo = alb + (0.95 - alb) * c * 0.85;
                        let lit = color::scale(surf, 0.06 + 0.94 * l);
                        let fg = color::lerp(lit, color::scale(atmo, 0.3 + 0.7 * l), a * 0.45);
                        let cell = if sl == 0 {
                            if cls == 10 && cl < 2 {
                                Cell::new('·', lights, 0x000000)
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
        let [bgcol, _, _, _, atmo, stars] = self.col;
        let d = slot_defaults(&PLANET_SLOTS);
        let (w, h) = (g.cols, g.rows);
        self.sky.reset(g, bgcol, tint(0x020208, d[0], bgcol));
        if self.surf.len() != PW * PH {
            self.build_textures();
        }
        self.build_lut();
        let (halo_bg, halo_fg) = (tint(0x10285a, d[4], atmo), tint(0x5a8ae0, d[4], atmo));
        let pcx = w as f32 * 0.56;
        let pcy = h as f32 * 0.5;
        let rad = (h as f32 * ASPECT * 0.42).min(w as f32 * 0.3).max(1.5);
        let halo = (rad * 0.06).max(1.5);
        // światło z lewej, z góry, lekko od widza
        let (lx, ly, lz) = (-0.58f32, -0.3f32, 0.76f32);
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
                    let dist = r2.sqrt() * rad;
                    if dist < rad + halo {
                        // poświata atmosfery wokół brzegu (od strony światła)
                        free[i] = false;
                        let lit = ((dx * lx + dy * ly) / r2.sqrt() + 0.35).clamp(0.0, 1.0);
                        let v = quant((1.0 - (dist - rad) / halo).powi(2) * lit, 6);
                        let b0 = self.sky.bg[i].bg;
                        let bgc = color::lerp(b0, halo_bg, v * 0.8);
                        let ch = if v > 0.5 { '·' } else { ' ' };
                        self.sky.bg[i] = Cell::new(ch, color::lerp(bgc, halo_fg, v), bgc);
                    } else if dist < rad + halo * 3.0 {
                        free[i] = false;
                    }
                }
            }
        }
        self.sky.scatter(&mut cx.rng, w * h / 40 + 4, 0.8, stars, |x, y| free[y * w + x]);
        self.last = (usize::MAX, usize::MAX);
        self.sky.draw(g, cx.t);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        self.sky.twinkle(g, cx.t);
        let rot = cx.t / Self::PERIOD * PW as f32;
        let shift = (rot as usize) % PW;
        let cshift = ((rot * 1.18) as usize) % PW;
        if (shift, cshift) == self.last {
            return; // obrót o mniej niż jeden słupek tekstury – bez zmian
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

    fn colors(&self) -> &'static [ColorSlot] {
        &PLANET_SLOTS
    }

    fn set_colors(&mut self, colors: &[u32]) {
        apply_colors(&mut self.col, &PLANET_SLOTS, colors);
    }
}

pub fn planet() -> Box<dyn Effect> {
    Box::new(Planet { col: slot_defaults(&PLANET_SLOTS), ..Default::default() })
}
