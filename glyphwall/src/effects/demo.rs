//! Tapety: Demoscena i geometria.
//!
//! Efekty pełnoekranowe (plazma, tunel, fale, spirala, kalejdoskop, lampa)
//! liczą wartość każdej komórki z tablic przygotowanych w `init` i
//! zamieniają ją na jedną z kilkunastu gotowych komórek palety – w klatce
//! zmieniają się więc tylko komórki na granicach pasm. Efekty z obiektami
//! (sześcian, pączek, helisa, oscyloskop) kopiują zapamiętane tło i rysują
//! na nim obiekt; renderer i tak rysuje tylko różnice.

use super::*;
use crate::color::{hsv, lerp, scale};
use crate::grid::{Cell, Grid};
use std::f32::consts::{FRAC_PI_2, TAU};
use std::time::{Duration, Instant};

// ===========================================================================
// Wspólne narzędzia
// ===========================================================================

const LUT_N: usize = 1024;
const LUT_K: f32 = LUT_N as f32 / TAU;

/// Tablica sinusa (krok ~0,35°) – szybsza od `f32::sin` w pętlach po komórkach.
struct Lut(Box<[f32; LUT_N]>);

impl Lut {
    fn new() -> Lut {
        let mut t = Box::new([0.0f32; LUT_N]);
        for (i, v) in t.iter_mut().enumerate() {
            *v = (i as f32 / LUT_K).sin();
        }
        Lut(t)
    }
    #[inline(always)]
    fn sin(&self, x: f32) -> f32 {
        self.0[((x * LUT_K + 0.5) as i32 as usize) & (LUT_N - 1)]
    }
    #[inline(always)]
    fn cos(&self, x: f32) -> f32 {
        self.sin(x + FRAC_PI_2)
    }
}

impl Default for Lut {
    fn default() -> Lut {
        Lut::new()
    }
}

#[inline(always)]
fn fract(x: f32) -> f32 {
    x - x.floor()
}

#[inline]
fn smooth(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

const BLANK: Cell = Cell::new(' ', 0, 0);

/// Pusta komórka w kolorze tła (znak w kolorze tła – stały, więc bez zbędnych różnic).
#[inline]
fn space(bg: u32) -> Cell {
    Cell::new(' ', bg, bg)
}

/// Znak odcinka według jego nachylenia na ekranie (z korektą proporcji komórki).
fn slope_ch(dx: f32, dy: f32) -> char {
    let mut a = (dy * ASPECT).atan2(dx).to_degrees();
    if a < 0.0 {
        a += 180.0;
    }
    if !(22.5..157.5).contains(&a) {
        '-'
    } else if a < 67.5 {
        '\\'
    } else if a < 112.5 {
        '|'
    } else {
        '/'
    }
}

/// Komórka z "pół-bloku": górna połowa `top`, dolna `bot` (piksele są wtedy kwadratowe).
#[inline]
fn half(top: u32, bot: u32) -> Cell {
    if top == bot {
        space(top)
    } else {
        Cell::new('▀', top, bot)
    }
}

/// Szum wartości zawijany co `p` oczek (do kafelkowanych tekstur).
fn tnoise(x: f32, y: f32, p: i32, seed: i32) -> f32 {
    let (xi, yi) = (x.floor() as i32, y.floor() as i32);
    let (u, v) = (x - x.floor(), y - y.floor());
    let (u, v) = (u * u * (3.0 - 2.0 * u), v * v * (3.0 - 2.0 * v));
    let p = p.max(1);
    let hh = |a: i32, b: i32| (hash2(a.rem_euclid(p) + seed * 7919, b.rem_euclid(p)) & 0xFFFF) as f32 / 65535.0;
    let a = hh(xi, yi) + (hh(xi + 1, yi) - hh(xi, yi)) * u;
    let b = hh(xi, yi + 1) + (hh(xi + 1, yi + 1) - hh(xi, yi + 1)) * u;
    a + (b - a) * v
}

/// Kafelkowany szum fraktalny 0..1 (`x`, `y` w oczkach okresu `p`).
fn tfbm(x: f32, y: f32, p: i32, oct: u32, seed: i32) -> f32 {
    let (mut s, mut a, mut f, mut n) = (0.0, 0.5, 1.0, 0.0);
    for i in 0..oct {
        s += tnoise(x * f, y * f, p * f as i32, seed + i as i32) * a;
        n += a;
        a *= 0.5;
        f *= 2.0;
    }
    s / n
}

// ===========================================================================
// Plazma
// ===========================================================================

const PL_N: usize = 16;

#[derive(Default)]
struct Plasma {
    lut: Lut,
    // składowe zależne tylko od kolumny / wiersza (liczone raz na klatkę)
    ca: Vec<f32>,
    cs: Vec<f32>,
    cc: Vec<f32>,
    cd: Vec<f32>,
    ra: Vec<f32>,
    rs: Vec<f32>,
    rc: Vec<f32>,
    rd: Vec<f32>,
    pal: Vec<Cell>,
}

pub fn plasma() -> Box<dyn Effect> {
    Box::new(Plasma::default())
}

impl Effect for Plasma {
    fn init(&mut self, g: &mut Grid, _cx: &mut Ctx) {
        let (w, h) = (g.cols, g.rows);
        for v in [&mut self.ca, &mut self.cs, &mut self.cc, &mut self.cd] {
            *v = vec![0.0; w];
        }
        for v in [&mut self.ra, &mut self.rs, &mut self.rc, &mut self.rd] {
            *v = vec![0.0; h];
        }
        // 16 odcieni po kole barw; jasność i gęstość znaku falują w cyklu
        const CH: [char; 8] = ['.', ':', '-', '=', '+', '*', '#', '%'];
        self.pal = (0..PL_N)
            .map(|i| {
                let f = i as f32 / PL_N as f32;
                let tri = 1.0 - (f * 2.0 - 1.0).abs();
                let hue = 215.0 + f * 360.0;
                let fg = hsv(hue, 0.55, 0.30 + 0.50 * tri);
                let bg = hsv(hue, 0.65, 0.05 + 0.07 * tri);
                Cell::new(CH[((tri * 7.0).round() as usize).min(7)], fg, bg)
            })
            .collect();
        clear(g, 0);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (w, h) = (g.cols, g.rows);
        if self.ca.len() != w || self.ra.len() != h {
            return;
        }
        let t = cx.t;
        let s = 9.0 / w as f32; // ok. 9 jednostek na szerokość ekranu
        let px = w as f32 * s * (0.5 + 0.3 * (t * 0.071).sin());
        let py = h as f32 * ASPECT * s * (0.5 + 0.3 * (t * 0.053).cos());
        let lut = &self.lut;
        for x in 0..w {
            let u = x as f32 * s;
            self.ca[x] = lut.sin(u * 1.1 + t * 0.21);
            let a = u * 0.6 + t * 0.13;
            self.cs[x] = lut.sin(a);
            self.cc[x] = lut.cos(a);
            self.cd[x] = (u - px) * (u - px);
        }
        for y in 0..h {
            let v = y as f32 * ASPECT * s;
            self.ra[y] = lut.sin(v * 1.4 - t * 0.17);
            self.rs[y] = lut.sin(v * 0.8);
            self.rc[y] = lut.cos(v * 0.8);
            self.rd[y] = (v - py) * (v - py);
        }
        let shift = t * 0.04;
        let n = PL_N as f32;
        for y in 0..h {
            let (ra, rs, rc, rd) = (self.ra[y], self.rs[y], self.rc[y], self.rd[y]);
            let row = &mut g.cells[y * w..(y + 1) * w];
            for x in 0..w {
                let d = (self.cd[x] + rd).sqrt();
                // suma czterech fal: pozioma, pionowa, ukośna i kolista (-4..4)
                let v = self.ca[x] + ra + self.cs[x] * rc + self.cc[x] * rs + lut.sin(d * 1.7 - t * 0.4);
                let q = fract(v * 0.17 + shift);
                row[x] = self.pal[((q * n) as usize).min(PL_N - 1)];
            }
        }
    }
}

// ===========================================================================
// Tunel
// ===========================================================================

const TU_L: usize = 12;

#[derive(Default)]
struct Tunnel {
    w: usize,
    h: usize,
    // tablice dla obszaru 2× większego od ekranu: środek tunelu może się przesuwać
    dep: Vec<f32>,
    ang: Vec<f32>,
    lv: Vec<u8>,
    pal: Vec<Cell>, // [kafelek 0/1][poziom cienia]
}

pub fn tunnel() -> Box<dyn Effect> {
    Box::new(Tunnel::default())
}

impl Effect for Tunnel {
    fn init(&mut self, g: &mut Grid, _cx: &mut Ctx) {
        let (w, h) = (g.cols, g.rows);
        let (tw, th) = (w * 2, h * 2);
        self.w = w;
        self.h = h;
        let r0 = 0.5 * (w as f32).min(h as f32 * ASPECT).max(1.0);
        self.dep = Vec::with_capacity(tw * th);
        self.ang = Vec::with_capacity(tw * th);
        self.lv = Vec::with_capacity(tw * th);
        for j in 0..th {
            for i in 0..tw {
                let dx = i as f32 + 0.5 - w as f32;
                let dy = (j as f32 + 0.5 - h as f32) * ASPECT;
                let r = (dx * dx + dy * dy).sqrt() / r0;
                // współrzędna głębokości tekstury ~ 1/r, cień: ciemno w głębi
                self.dep.push(2.2 / r.max(0.02));
                self.ang.push(dy.atan2(dx) / TAU);
                let s = smooth(0.12, 1.5, r).powf(0.9);
                self.lv.push((s * (TU_L - 1) as f32).round() as u8);
            }
        }
        // jasny kafelek: turkus, ciemny: granat; znak według jasności
        const CH: [char; 10] = [' ', '.', '·', ':', ';', 'o', '*', '%', '#', '@'];
        let (ca, cb) = (0x52c0d0, 0x4048b8);
        let bg = 0x020309;
        self.pal = Vec::with_capacity(TU_L * 2);
        for c in 0..2 {
            for l in 0..TU_L {
                let b = l as f32 / (TU_L - 1) as f32 * if c == 0 { 1.0 } else { 0.5 };
                let ch = CH[((b * 9.0).round() as usize).min(9)];
                let col = if c == 0 { ca } else { cb };
                self.pal.push(if ch == ' ' {
                    space(bg)
                } else {
                    Cell::new(ch, scale(col, 0.3 + 0.7 * b), lerp(bg, scale(col, 0.14), b))
                });
            }
        }
        clear(g, bg);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (w, h) = (g.cols, g.rows);
        if self.w != w || self.h != h || self.lv.len() != 4 * w * h {
            return;
        }
        let t = cx.t;
        let tw = 2 * w;
        // położenie środka tunelu na ekranie → okno w tablicach
        let ox = ((w as f32 * (0.5 + 0.06 * (t * 0.19).sin())) as usize).min(w);
        let oy = ((h as f32 * (0.5 + 0.08 * (t * 0.13).cos())) as usize).min(h);
        let (wx, wy) = (w - ox, h - oy);
        let fwd = t * 0.45;
        let rot = t * 0.025;
        for y in 0..h {
            let base = (y + wy) * tw + wx;
            let row = &mut g.cells[y * w..(y + 1) * w];
            for x in 0..w {
                let i = base + x;
                let l = self.lv[i] as usize;
                if l == 0 {
                    row[x] = self.pal[0];
                    continue;
                }
                let d = self.dep[i];
                let u = d + fwd;
                let v = (self.ang[i] + rot + d * 0.012) * 16.0;
                let c = ((u.floor() as i32 ^ v.floor() as i32) & 1) as usize;
                row[x] = self.pal[c * TU_L + l];
            }
        }
    }
}

// ===========================================================================
// Sześcian
// ===========================================================================

#[derive(Default)]
struct Cube {
    bg: Vec<Cell>,
    zb: Vec<f32>,
}

pub fn cube() -> Box<dyn Effect> {
    Box::new(Cube::default())
}

/// Obrót punktu kolejno wokół osi X, Y, Z (`s`, `c` – sinusy i cosinusy kątów).
fn rot3(p: [f32; 3], s: [f32; 3], c: [f32; 3]) -> [f32; 3] {
    let (y, z) = (p[1] * c[0] - p[2] * s[0], p[1] * s[0] + p[2] * c[0]);
    let (x, z) = (p[0] * c[1] + z * s[1], -p[0] * s[1] + z * c[1]);
    let (x, y) = (x * c[2] - y * s[2], x * s[2] + y * c[2]);
    [x, y, z]
}

/// Odcinek między rzutami punktów [x, y, z]: znak wg nachylenia, jasność wg głębokości, bufor Z.
fn seg3(g: &mut Grid, zb: &mut [f32], a: [f32; 3], b: [f32; 3], col: u32, zr: (f32, f32)) {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let ch = slope_ch(dx, dy);
    let n = dx.abs().max(dy.abs()).ceil().clamp(1.0, 4000.0) as i32;
    let (w, h) = (g.cols as i32, g.rows as i32);
    for k in 0..=n {
        let f = k as f32 / n as f32;
        let x = (a[0] + dx * f).round() as i32;
        let y = (a[1] + dy * f).round() as i32;
        if x < 0 || y < 0 || x >= w || y >= h {
            continue;
        }
        let z = a[2] + (b[2] - a[2]) * f;
        let i = (y * w + x) as usize;
        if z < zb[i] {
            zb[i] = z;
            let br = 0.3 + 0.7 * quant(1.0 - (z - zr.0) / (zr.1 - zr.0), 8);
            g.cells[i] = Cell::new(ch, scale(col, br), g.cells[i].bg);
        }
    }
}

impl Effect for Cube {
    fn init(&mut self, g: &mut Grid, _cx: &mut Ctx) {
        let (w, h) = (g.cols, g.rows);
        // tło: delikatna winieta
        let r0 = 0.5 * (w as f32).max(h as f32 * ASPECT).max(1.0);
        self.bg = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let dx = x as f32 + 0.5 - w as f32 * 0.5;
                let dy = (y as f32 + 0.5 - h as f32 * 0.5) * ASPECT;
                let r = (dx * dx + dy * dy).sqrt() / r0;
                self.bg.push(space(lerp(0x0b111c, 0x030508, quant(r, 12))));
            }
        }
        self.zb = vec![f32::MAX; w * h];
        g.cells.copy_from_slice(&self.bg);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (w, h) = (g.cols, g.rows);
        if self.bg.len() != w * h {
            return;
        }
        g.cells.copy_from_slice(&self.bg);
        self.zb.fill(f32::MAX);
        let t = cx.t;
        const D: f32 = 4.5; // odległość kamery
        let k = (0.82 * h as f32).min(0.45 * w as f32);
        let (cxs, cys) = (w as f32 * 0.5, h as f32 * 0.5);
        let proj = |p: [f32; 3]| [cxs + p[0] * k * ASPECT / (p[2] + D), cys + p[1] * k / (p[2] + D), p[2]];
        // sześcian zewnętrzny i wewnętrzny (mniejszy, obraca się w inną stronę)
        let cubes = [
            ([t * 0.31, t * 0.43, t * 0.17], 1.0f32, 0x7ad6ea, '●'),
            ([-t * 0.52, t * 0.29, -t * 0.23], 0.48, 0xc08ae8, '•'),
        ];
        let zr = (-1.75, 1.75);
        for (ang, size, col, vch) in cubes {
            let s = [ang[0].sin(), ang[1].sin(), ang[2].sin()];
            let c = [ang[0].cos(), ang[1].cos(), ang[2].cos()];
            let mut v = [[0.0f32; 3]; 8];
            for (i, p) in v.iter_mut().enumerate() {
                let q = [
                    if i & 1 == 0 { -size } else { size },
                    if i & 2 == 0 { -size } else { size },
                    if i & 4 == 0 { -size } else { size },
                ];
                *p = proj(rot3(q, s, c));
            }
            for i in 0..8 {
                for b in [1, 2, 4] {
                    let j = i ^ b;
                    if i < j {
                        seg3(g, &mut self.zb, v[i], v[j], col, zr);
                    }
                }
            }
            for p in v {
                let (x, y) = (p[0].round() as i32, p[1].round() as i32);
                if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
                    let i = y as usize * w + x as usize;
                    if p[2] - 0.05 < self.zb[i] {
                        self.zb[i] = p[2] - 0.05;
                        let br = 0.35 + 0.65 * quant(1.0 - (p[2] - zr.0) / (zr.1 - zr.0), 8);
                        g.cells[i] = Cell::new(vch, scale(lerp(col, 0xffffff, 0.35), br), g.cells[i].bg);
                    }
                }
            }
        }
    }
}

// ===========================================================================
// Pączek (torus)
// ===========================================================================

const DN_CH: [char; 12] = ['.', ',', '-', '~', ':', ';', '=', '!', '*', '#', '$', '@'];

#[derive(Default)]
struct Donut {
    bg: Vec<Cell>,
    zb: Vec<f32>,
    lum: Vec<u8>,
    ct: Vec<f32>,
    st: Vec<f32>,
    cp: Vec<f32>,
    sp: Vec<f32>,
    k1: (f32, f32),
    bb: [usize; 4],
    pal: Vec<Cell>,
}

pub fn donut() -> Box<dyn Effect> {
    Box::new(Donut::default())
}

impl Effect for Donut {
    fn init(&mut self, g: &mut Grid, _cx: &mut Ctx) {
        let (w, h) = (g.cols, g.rows);
        let (wf, hf) = (w as f32, h as f32);
        // skala: wysokość ok. 60% ekranu, szerokość z korektą ASPECT
        let k1y = (0.5 * hf).min(0.95 * wf / (1.5 * ASPECT)).max(1.0);
        let k1x = k1y * ASPECT;
        self.k1 = (k1x, k1y);
        let (ex, ey) = (k1x * 0.78 + 2.0, k1y * 0.78 + 2.0);
        self.bb = [
            (wf * 0.5 - ex).max(0.0) as usize,
            ((wf * 0.5 + ex).ceil() as usize).min(w),
            (hf * 0.5 - ey).max(0.0) as usize,
            ((hf * 0.5 + ey).ceil() as usize).min(h),
        ];
        let nt = ((k1x * 1.7) as usize).clamp(24, 900);
        let np = ((k1x * 4.6) as usize).clamp(48, 2400);
        self.ct = (0..nt).map(|i| (i as f32 * TAU / nt as f32).cos()).collect();
        self.st = (0..nt).map(|i| (i as f32 * TAU / nt as f32).sin()).collect();
        self.cp = (0..np).map(|i| (i as f32 * TAU / np as f32).cos()).collect();
        self.sp = (0..np).map(|i| (i as f32 * TAU / np as f32).sin()).collect();
        self.zb = vec![0.0; w * h];
        self.lum = vec![0; w * h];
        // tło: ciemne, z bardzo słabą poświatą za pączkiem
        self.bg = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let dx = (x as f32 + 0.5 - wf * 0.5) / k1x.max(1.0);
                let dy = (y as f32 + 0.5 - hf * 0.5) / k1y.max(1.0);
                let r = (dx * dx + dy * dy).sqrt();
                self.bg.push(space(lerp(0x150d0c, 0x060507, quant(smooth(0.2, 1.6, r), 10))));
            }
        }
        self.pal = (0..12)
            .map(|i| {
                let f = i as f32 / 11.0;
                Cell::new(DN_CH[i], gradient(&[(0.0, 0x4a2a14), (0.45, 0xb86a2c), (0.8, 0xe8b060), (1.0, 0xfde2a8)], f), 0)
            })
            .collect();
        g.cells.copy_from_slice(&self.bg);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (w, h) = (g.cols, g.rows);
        if self.bg.len() != w * h {
            return;
        }
        let t = cx.t;
        let (a, b) = (t * 0.55 + 0.4, t * 0.31);
        let (sa, ca, sb, cb) = (a.sin(), a.cos(), b.sin(), b.cos());
        let (k1x, k1y) = self.k1;
        let (cxs, cys) = (w as f32 * 0.5, h as f32 * 0.5);
        let [x0, x1, y0, y1] = self.bb;
        for y in y0..y1 {
            self.zb[y * w + x0..y * w + x1].fill(0.0);
        }
        let (wi, hi) = (w as i32, h as i32);
        for j in 0..self.ct.len() {
            let (ct, st) = (self.ct[j], self.st[j]);
            let hh = ct + 2.0;
            for i in 0..self.cp.len() {
                let (cp, sp) = (self.cp[i], self.sp[i]);
                let d = 1.0 / (sp * hh * sa + st * ca + 5.0);
                let tt = sp * hh * ca - st * sa;
                let x = (cxs + k1x * d * (cp * hh * cb - tt * sb)) as i32;
                let y = (cys + k1y * d * (cp * hh * sb + tt * cb)) as i32;
                if x < 0 || y < 0 || x >= wi || y >= hi {
                    continue;
                }
                let o = (y * wi + x) as usize;
                if d > self.zb[o] {
                    self.zb[o] = d;
                    let n = 8.0 * ((st * sa - sp * ct * ca) * cb - sp * ct * sa - st * ca - cp * ct * sb);
                    self.lum[o] = n.clamp(0.0, 11.0) as u8;
                }
            }
        }
        for y in y0..y1 {
            for x in x0..x1 {
                let o = y * w + x;
                g.cells[o] = if self.zb[o] > 0.0 {
                    let p = self.pal[self.lum[o] as usize];
                    Cell::new(p.ch, p.fg, self.bg[o].bg)
                } else {
                    self.bg[o]
                };
            }
        }
    }
}

// ===========================================================================
// Fale interferencyjne
// ===========================================================================

const IF_L: usize = 14;

#[derive(Default)]
struct Interf {
    lut: Lut,
    dx: Vec<f32>, // [źródło][kolumna] – kwadraty odległości w poziomie
    dy: Vec<f32>, // [źródło][wiersz]
    pal: Vec<Cell>,
}

pub fn interference() -> Box<dyn Effect> {
    Box::new(Interf::default())
}

impl Effect for Interf {
    fn init(&mut self, g: &mut Grid, _cx: &mut Ctx) {
        let (w, h) = (g.cols, g.rows);
        self.dx = vec![0.0; 3 * w];
        self.dy = vec![0.0; 3 * h];
        const CH: [char; IF_L] = [' ', ' ', '.', '.', '·', ':', '-', '~', '=', '+', '*', 'o', 'O', '@'];
        self.pal = (0..IF_L)
            .map(|i| {
                let f = i as f32 / (IF_L - 1) as f32;
                let fg = gradient(&[(0.0, 0x081830), (0.35, 0x14507a), (0.65, 0x1f8f9c), (0.85, 0x56c8c0), (1.0, 0xb4f0e6)], f);
                let bg = gradient(&[(0.0, 0x02050a), (0.6, 0x041220), (1.0, 0x0a2a34)], f);
                if CH[i] == ' ' {
                    space(bg)
                } else {
                    Cell::new(CH[i], fg, bg)
                }
            })
            .collect();
        clear(g, 0x02050a);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (w, h) = (g.cols, g.rows);
        if self.dx.len() != 3 * w || self.dy.len() != 3 * h {
            return;
        }
        let t = cx.t;
        let (wf, hv) = (w as f32, h as f32 * ASPECT);
        let lam = wf.max(hv) / 15.0;
        let k = TAU / lam.max(1.0);
        let ph = t * 1.1;
        // trzy źródła krążące po wolnych krzywych Lissajous
        const P: [[f32; 4]; 3] = [[0.11, 0.07, 0.0, 1.3], [0.08, 0.13, 2.1, 0.4], [0.06, 0.09, 4.2, 2.7]];
        for (j, p) in P.iter().enumerate() {
            let sx = wf * (0.5 + 0.33 * (t * p[0] + p[2]).sin());
            let sy = hv * (0.5 + 0.33 * (t * p[1] + p[3]).sin());
            for x in 0..w {
                let d = x as f32 + 0.5 - sx;
                self.dx[j * w + x] = d * d;
            }
            for y in 0..h {
                let d = (y as f32 + 0.5) * ASPECT - sy;
                self.dy[j * h + y] = d * d;
            }
        }
        let lut = &self.lut;
        let (d0, rest) = self.dx.split_at(w);
        let (d1, d2) = rest.split_at(w);
        let m = IF_L as f32 / 6.0;
        for y in 0..h {
            let (a0, a1, a2) = (self.dy[y], self.dy[h + y], self.dy[2 * h + y]);
            let row = &mut g.cells[y * w..(y + 1) * w];
            for x in 0..w {
                let v = lut.sin((d0[x] + a0).sqrt() * k - ph)
                    + lut.sin((d1[x] + a1).sqrt() * k - ph)
                    + lut.sin((d2[x] + a2).sqrt() * k - ph);
                row[x] = self.pal[(((v + 3.0) * m) as usize).min(IF_L - 1)];
            }
        }
    }
}

// ===========================================================================
// Spirala
// ===========================================================================

const SP_F: usize = 6; // poziomy wygaszania (środek / brzegi)

#[derive(Default)]
struct Spiral {
    base: Vec<f32>,
    fade: Vec<u8>,
    pal: Vec<Cell>, // [wygaszenie][pas 0/1][podpoziom 0..3]
}

pub fn spiral() -> Box<dyn Effect> {
    Box::new(Spiral::default())
}

impl Effect for Spiral {
    fn init(&mut self, g: &mut Grid, _cx: &mut Ctx) {
        let (w, h) = (g.cols, g.rows);
        let r0 = 0.5 * (w as f32).min(h as f32 * ASPECT).max(1.0);
        const ARMS: f32 = 3.0;
        const K: f32 = 1.8;
        self.base = Vec::with_capacity(w * h);
        self.fade = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let dx = x as f32 + 0.5 - w as f32 * 0.5;
                let dy = (y as f32 + 0.5 - h as f32 * 0.5) * ASPECT;
                let r = ((dx * dx + dy * dy).sqrt() / r0).max(1e-3);
                self.base.push(dy.atan2(dx) / TAU * ARMS + r.ln() * K);
                let f = smooth(0.02, 0.25, r) * (1.0 - 0.55 * smooth(0.7, 2.2, r));
                self.fade.push((f * (SP_F - 1) as f32).round() as u8);
            }
        }
        let bg = 0x040309;
        let cols = [0x8a5ad8, 0x3ab0b8];
        const CH: [[char; 4]; 2] = [['.', ':', '+', '*'], ['.', '-', '=', '#']];
        self.pal = Vec::with_capacity(SP_F * 8);
        for f in 0..SP_F {
            let ff = f as f32 / (SP_F - 1) as f32;
            for s in 0..2 {
                for l in 0..4 {
                    let b = ff * (0.35 + 0.65 * l as f32 / 3.0);
                    self.pal.push(if f == 0 {
                        space(bg)
                    } else {
                        Cell::new(CH[s][l], scale(cols[s], 0.15 + 0.85 * b), lerp(bg, scale(cols[s], 0.16), ff))
                    });
                }
            }
        }
        clear(g, bg);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        if self.base.len() != g.cells.len() {
            return;
        }
        let off = cx.t * 0.22;
        for (i, c) in g.cells.iter_mut().enumerate() {
            let f = fract(self.base[i] - off) * 2.0;
            let s = f as usize & 1; // który pas
            let tri = 1.0 - (fract(f) * 2.0 - 1.0).abs(); // 0 na brzegu pasa, 1 w środku
            let l = ((tri * 3.999) as usize).min(3);
            *c = self.pal[self.fade[i] as usize * 8 + s * 4 + l];
        }
    }
}

// ===========================================================================
// Kalejdoskop
// ===========================================================================

const KT: usize = 128; // rozmiar tekstury
const KH: usize = 12; // odcienie
const KV: usize = 8; // jasności

#[derive(Default)]
struct Kaleido {
    lut: Lut,
    rad: Vec<f32>,
    ang: Vec<f32>,
    vig: Vec<f32>,
    th: Vec<u8>,
    tv: Vec<u8>,
    pal: Vec<Cell>, // [odcień][jasność]
}

pub fn kaleidoscope() -> Box<dyn Effect> {
    Box::new(Kaleido::default())
}

impl Effect for Kaleido {
    fn init(&mut self, g: &mut Grid, _cx: &mut Ctx) {
        let (w, h) = (g.cols, g.rows);
        if self.th.is_empty() {
            // kafelkowane tekstury: odcień (wolny szum) i jasność (kontrastowe plamy)
            self.th = Vec::with_capacity(KT * KT);
            self.tv = Vec::with_capacity(KT * KT);
            for j in 0..KT {
                for i in 0..KT {
                    let (u, v) = (i as f32 / KT as f32, j as f32 / KT as f32);
                    let hv = tfbm(u * 4.0, v * 4.0, 4, 2, 11);
                    self.th.push(((fract(hv * 2.2) * KH as f32) as usize).min(KH - 1) as u8);
                    let vv = smooth(0.38, 0.68, tfbm(u * 8.0, v * 8.0, 8, 3, 23));
                    self.tv.push((vv * (KV - 1) as f32).round() as u8);
                }
            }
        }
        let r0 = 0.5 * (w as f32).min(h as f32 * ASPECT).max(1.0);
        self.rad = Vec::with_capacity(w * h);
        self.ang = Vec::with_capacity(w * h);
        self.vig = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let dx = x as f32 + 0.5 - w as f32 * 0.5;
                let dy = (y as f32 + 0.5 - h as f32 * 0.5) * ASPECT;
                let r = (dx * dx + dy * dy).sqrt() / r0;
                self.rad.push(r * 36.0);
                self.ang.push(dy.atan2(dx));
                self.vig.push(1.0 - 0.6 * smooth(0.85, 2.0, r));
            }
        }
        let bg = 0x050408;
        const CH: [char; KV] = [' ', '.', '·', ':', '+', '*', '•', '●'];
        self.pal = Vec::with_capacity(KH * KV);
        for hi in 0..KH {
            for vi in 0..KV {
                let b = vi as f32 / (KV - 1) as f32;
                let hue = 20.0 + hi as f32 * 360.0 / KH as f32;
                self.pal.push(if vi == 0 { space(bg) } else { Cell::new(CH[vi], hsv(hue, 0.55, 0.25 + 0.6 * b), bg) });
            }
        }
        clear(g, bg);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        if self.rad.len() != g.cells.len() {
            return;
        }
        let t = cx.t;
        const N: f32 = 6.0; // krotność symetrii
        let w2 = TAU / N;
        let (inv, half) = (1.0 / w2, w2 * 0.5);
        let rot = t * 0.04;
        let (ox, oy) = (4096.0 + t * 2.1, 4096.0 + t * 1.3);
        let shift = ((t * 0.12) as usize) % KH;
        let lut = &self.lut;
        let m = KT as i32 - 1;
        for (i, c) in g.cells.iter_mut().enumerate() {
            // kąt złożony do klina (odbicie lustrzane)
            let a = self.ang[i] + rot;
            let mut f = a - (a * inv).floor() * w2;
            if f > half {
                f = w2 - f;
            }
            let r = self.rad[i];
            let u = (r * lut.cos(f) + ox) as i32 & m;
            let v = (r * lut.sin(f) + oy) as i32 & m;
            let ti = (v * KT as i32 + u) as usize;
            let vi = (self.tv[ti] as f32 * self.vig[i] + 0.3) as usize;
            let hi = (self.th[ti] as usize + shift) % KH;
            *c = self.pal[hi * KV + vi.min(KV - 1)];
        }
    }
}

// ===========================================================================
// Helisa DNA
// ===========================================================================

struct Hx {
    cy: f32,
    amp: f32,
    k: f32,
    spin: f32,
    drift: f32,
    gap: f32,
    dim: f32,
    seed: i32,
}

#[derive(Default)]
struct Dna {
    bg: Vec<Cell>,
    hx: Vec<Hx>,
    ya: Vec<f32>,
}

pub fn dna() -> Box<dyn Effect> {
    Box::new(Dna::default())
}

const BASES: [(char, char); 4] = [('A', 'T'), ('T', 'A'), ('G', 'C'), ('C', 'G')];

fn base_col(c: char) -> u32 {
    match c {
        'A' => 0x6cc47a,
        'T' => 0xe07070,
        'G' => 0xe0c060,
        _ => 0x6aa2ea,
    }
}

impl Dna {
    fn draw(&mut self, g: &mut Grid, hx_i: usize, t: f32) {
        let (w, h) = (g.cols, g.rows);
        let hx = &self.hx[hx_i];
        let (cy, amp, k, dim) = (hx.cy, hx.amp, hx.k, hx.dim);
        let s0 = hx.drift * t;
        let sp = hx.spin * t;
        // wysokość nici A na granicach kolumn (x − 0,5)
        for x in 0..=w {
            self.ya[x] = (( x as f32 - 0.5 + s0) * k + sp).sin();
        }
        let col_a = 0x5ea6e8;
        let col_b = 0xc47ad8;
        const DEP: [char; 5] = ['.', '·', 'o', 'O', '●'];
        let put = |g: &mut Grid, x: usize, y: i32, ch: char, fg: u32| {
            if y >= 0 && (y as usize) < h {
                let i = y as usize * w + x;
                g.cells[i] = Cell::new(ch, fg, g.cells[i].bg);
            }
        };
        let strand = |g: &mut Grid, x: usize, y0: f32, y1: f32, z: f32, col: u32| {
            let (lo, hi) = (y0.min(y1).round() as i32, y0.max(y1).round() as i32);
            let zi = (((z + 1.0) * 0.5 * 4.0).round() as usize).min(4);
            let br = dim * (0.3 + 0.7 * zi as f32 / 4.0);
            for y in lo..=hi {
                put(g, x, y, DEP[zi], scale(col, br));
            }
        };
        for x in 0..w {
            let s = x as f32 + s0;
            let ph = s * k + sp;
            let (sn, cs) = (ph.sin(), ph.cos());
            let (a0, a1) = (cy + amp * self.ya[x], cy + amp * self.ya[x + 1]);
            let (b0, b1) = (2.0 * cy - a0, 2.0 * cy - a1);
            let (ya, yb) = (cy + amp * sn, cy - amp * sn);
            // tylna nić, szczebel, przednia nić
            if cs >= 0.0 {
                strand(g, x, b0, b1, -cs, col_b);
            } else {
                strand(g, x, a0, a1, cs, col_a);
            }
            if (s / hx.gap).floor() > ((s - 1.0) / hx.gap).floor() {
                let n = (s / hx.gap).floor() as i32;
                let pair = BASES[(hash2(n, hx.seed) & 3) as usize];
                let (top, bot) = if ya < yb { (pair.0, pair.1) } else { (pair.1, pair.0) };
                let (yt, ybm) = (ya.min(yb).round() as i32, ya.max(yb).round() as i32);
                if ybm - yt >= 2 {
                    let mid = (yt + ybm) / 2;
                    for y in yt + 1..ybm {
                        let (bc, up) = if y <= mid { (top, true) } else { (bot, false) };
                        let letter = (up && y == yt + 1) || (!up && y == ybm - 1);
                        let br = dim * if letter { 0.95 } else { 0.45 };
                        put(g, x, y, if letter { bc } else { '│' }, scale(base_col(bc), br));
                    }
                }
            }
            if cs >= 0.0 {
                strand(g, x, a0, a1, cs, col_a);
            } else {
                strand(g, x, b0, b1, -cs, col_b);
            }
        }
    }
}

impl Effect for Dna {
    fn init(&mut self, g: &mut Grid, _cx: &mut Ctx) {
        let (w, h) = (g.cols, g.rows);
        let hf = h as f32;
        self.bg = Vec::with_capacity(w * h);
        for y in 0..h {
            let bgc = lerp(0x040912, 0x07101e, quant(y as f32 / hf.max(1.0), 8));
            for x in 0..w {
                let hs = hash2(x as i32, y as i32 + 7000);
                self.bg.push(if hs % 97 == 0 { Cell::new('·', 0x16253a, bgc) } else { space(bgc) });
            }
        }
        self.ya = vec![0.0; w + 1];
        // dwie słabsze helisy w tle i jedna główna
        let mk = |cy: f32, amp: f32, spin: f32, drift: f32, dim: f32, seed: i32| {
            let amp = amp.max(1.0);
            let lam = (amp * ASPECT * 2.0 * 1.25).max(8.0);
            Hx { cy, amp, k: TAU / lam, spin, drift, gap: (lam / 10.0).max(2.0), dim, seed }
        };
        self.hx = vec![
            mk(hf * 0.2, hf * 0.09, 0.35, 0.8, 0.32, 3),
            mk(hf * 0.8, hf * 0.09, 0.3, 0.6, 0.32, 5),
            mk(hf * 0.5 - 0.5, hf * 0.27, 0.6, 1.6, 1.0, 1),
        ];
        g.cells.copy_from_slice(&self.bg);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        if self.bg.len() != g.cells.len() || self.ya.len() != g.cols + 1 {
            return;
        }
        g.cells.copy_from_slice(&self.bg);
        for i in 0..self.hx.len() {
            self.draw(g, i, cx.t);
        }
    }
}

// ===========================================================================
// Oscyloskop
// ===========================================================================

#[derive(Default)]
struct Scope {
    bg: Vec<Cell>,
    inten: Vec<f32>,
    chs: Vec<char>,
    area: [f32; 4], // środek x, środek y, amplituda x, amplituda y
}

pub fn oscilloscope() -> Box<dyn Effect> {
    Box::new(Scope::default())
}

const SC_RATIOS: [(f32, f32); 7] = [(3.0, 2.0), (5.0, 4.0), (1.0, 2.0), (4.0, 3.0), (2.0, 3.0), (3.0, 5.0), (1.0, 3.0)];
const SC_BG: u32 = 0x020604;

impl Effect for Scope {
    fn init(&mut self, g: &mut Grid, _cx: &mut Ctx) {
        let (w, h) = (g.cols, g.rows);
        self.bg = vec![space(SC_BG); w * h];
        self.inten = vec![0.0; w * h];
        self.chs = vec!['·'; w * h];
        // siatka 10×8 działek
        let dw = ((w as i32 - 4) / 10).max(1);
        let dh = ((h as i32 - 4) / 8).max(1);
        let (aw, ah) = (dw * 10, dh * 8);
        let x0 = (w as i32 - aw) / 2;
        let y0 = (h as i32 - ah) / 2 - if h > 12 { 1 } else { 0 };
        self.area = [x0 as f32 + aw as f32 * 0.5, y0 as f32 + ah as f32 * 0.5, aw as f32 * 0.42, ah as f32 * 0.42];
        let mut bgg = Grid { cols: w, rows: h, cells: std::mem::take(&mut self.bg) };
        let (cg, ca, cf) = (0x0e2a18, 0x174a28, 0x1c4028);
        for gy in 0..=8 {
            for gx in 0..=10 {
                let (x, y) = (x0 + gx * dw, y0 + gy * dh);
                // kropkowane linie siatki
                if gx < 10 {
                    for i in (2..dw).step_by(2) {
                        bgg.set(x + i, y, Cell::new('·', cg, SC_BG));
                    }
                }
                if gy < 8 {
                    for i in 1..dh {
                        bgg.set(x, y + i, Cell::new('·', cg, SC_BG));
                    }
                }
                bgg.set(x, y, Cell::new('+', ca, SC_BG));
            }
        }
        // osie środkowe z drobnymi podziałkami
        let (mx, my) = (x0 + 5 * dw, y0 + 4 * dh);
        for i in 0..aw {
            if i % dw != 0 && (i * 5) % dw < 5 {
                bgg.set(x0 + i, my, Cell::new('+', cg, SC_BG));
            }
        }
        for i in 0..ah {
            if i % dh != 0 {
                bgg.set(mx, y0 + i, Cell::new('+', cg, SC_BG));
            }
        }
        // ramka i opis
        for x in x0..=x0 + aw {
            bgg.set(x, y0 - 1, Cell::new('─', cf, SC_BG));
            bgg.set(x, y0 + ah + 1, Cell::new('─', cf, SC_BG));
        }
        for y in y0..=y0 + ah {
            bgg.set(x0 - 2, y, Cell::new('│', cf, SC_BG));
            bgg.set(x0 + aw + 2, y, Cell::new('│', cf, SC_BG));
        }
        for x in [x0 - 2, x0 + aw + 2] {
            bgg.set(x, y0 - 1, Cell::new('─', cf, SC_BG));
            bgg.set(x, y0 + ah + 1, Cell::new('─', cf, SC_BG));
        }
        bgg.set(x0 - 2, y0 - 1, Cell::new('┌', cf, SC_BG));
        bgg.set(x0 + aw + 2, y0 - 1, Cell::new('┐', cf, SC_BG));
        bgg.set(x0 - 2, y0 + ah + 1, Cell::new('└', cf, SC_BG));
        bgg.set(x0 + aw + 2, y0 + ah + 1, Cell::new('┘', cf, SC_BG));
        let label = "CH1 0.5V/div   CH2 0.5V/div   X-Y   2ms/div";
        if (aw as usize) > label.len() + 4 && h > 12 {
            bgg.put_str(x0, y0 + ah + 2, label, 0x2a6a3a, SC_BG);
        }
        self.bg = bgg.cells;
        g.cells.copy_from_slice(&self.bg);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (w, h) = (g.cols, g.rows);
        if self.bg.len() != w * h {
            return;
        }
        let t = cx.t;
        // poświata fosforu gaśnie wykładniczo
        let decay = (-cx.dt / 0.45).exp();
        for v in self.inten.iter_mut() {
            *v *= decay;
        }
        // stosunek częstotliwości: 18 s stały, potem 4 s płynnego przejścia
        const SEG: f32 = 22.0;
        let si = (t / SEG) as usize;
        let (p, q) = (SC_RATIOS[si % SC_RATIOS.len()], SC_RATIOS[(si + 1) % SC_RATIOS.len()]);
        let m = smooth(18.0, SEG, t - si as f32 * SEG);
        let (fa, fb) = (p.0 + (q.0 - p.0) * m, p.1 + (q.1 - p.1) * m);
        let delta = t * 0.3;
        let [mx, my, ax, ay] = self.area;
        let n = ((TAU * (fa * ax).max(fb * ay) / 0.5) as usize).clamp(64, 40000);
        let ds = TAU as f64 / n as f64;
        // obroty rekurencyjne zamiast sin/cos w każdym kroku
        let (dca, dsa) = ((fa as f64 * ds).cos(), (fa as f64 * ds).sin());
        let (dcb, dsb) = ((fb as f64 * ds).cos(), (fb as f64 * ds).sin());
        let (mut ca, mut sa) = ((delta as f64).cos(), (delta as f64).sin());
        let (mut cb, mut sb) = (1.0f64, 0.0f64);
        let (wi, hi) = (w as i32, h as i32);
        for _ in 0..=n {
            let x = (mx + ax * sa as f32).floor() as i32;
            let y = (my - ay * sb as f32).floor() as i32;
            if x >= 0 && y >= 0 && x < wi && y < hi {
                let i = (y * wi + x) as usize;
                self.inten[i] = 1.0;
                self.chs[i] = slope_ch(ax * fa * ca as f32, -ay * fb * cb as f32 / ASPECT);
            }
            (ca, sa) = (ca * dca - sa * dsa, sa * dca + ca * dsa);
            (cb, sb) = (cb * dcb - sb * dsb, sb * dcb + cb * dsb);
        }
        const LV: [u32; 8] = [0, 0x0f3a1c, 0x16572a, 0x1f7a38, 0x2fa04c, 0x52c26a, 0x8ee09a, 0xc8f8cc];
        for (i, c) in g.cells.iter_mut().enumerate() {
            let l = (self.inten[i] * 7.99) as usize;
            *c = if l == 0 {
                self.bg[i]
            } else {
                Cell::new(if l >= 3 { self.chs[i] } else { '·' }, LV[l], SC_BG)
            };
        }
    }
}

// ===========================================================================
// Zbiór Mandelbrota
// ===========================================================================

const MB_X: f64 = -0.743643887037151;
const MB_Y: f64 = 0.13182590420533;
const MB_START: f64 = 1.6;
const MB_END: f64 = 1.5e-12;
const MB_RATE: f64 = 0.09; // tempo zoomu (1/s)
const MB_PASS: f32 = 0.5; // minimalny czas jednego przebiegu (s)
const MB_P: usize = 48;

#[derive(Default)]
struct Mandel {
    order: Vec<u32>,
    pos: usize,
    scale: f64,
    iters: u32,
    pass_t0: f32,
    pal: Vec<Cell>,
}

pub fn mandelbrot() -> Box<dyn Effect> {
    Box::new(Mandel::default())
}

/// Gładka liczba iteracji; wartość ujemna = punkt należy do zbioru.
fn mandel(cr: f64, ci: f64, max: u32, eps: f64) -> f32 {
    let q = (cr - 0.25) * (cr - 0.25) + ci * ci;
    if q * (q + cr - 0.25) <= 0.25 * ci * ci || (cr + 1.0) * (cr + 1.0) + ci * ci <= 0.0625 {
        return -1.0;
    }
    let (mut zr, mut zi) = (0.0f64, 0.0f64);
    let (mut or, mut oi) = (0.0f64, 0.0f64);
    let (mut lim, mut cnt) = (8u32, 0u32);
    for n in 0..max {
        let (zr2, zi2) = (zr * zr, zi * zi);
        if zr2 + zi2 > 256.0 {
            let lz = 0.5 * (zr2 + zi2).ln();
            return (n as f64 + 1.0 - (lz / std::f64::consts::LN_2).log2()) as f32;
        }
        zi = 2.0 * zr * zi + ci;
        zr = zr2 - zi2 + cr;
        // wykrywanie cyklu (punkt wewnątrz zbioru)
        if (zr - or).abs() < eps && (zi - oi).abs() < eps {
            return -1.0;
        }
        cnt += 1;
        if cnt == lim {
            cnt = 0;
            lim = (lim * 2).min(1 << 14);
            or = zr;
            oi = zi;
        }
    }
    -1.0
}

impl Mandel {
    fn start_pass(&mut self, t: f32, scale: f64) {
        self.scale = scale;
        let depth = (MB_START / scale).log2().max(0.0);
        self.iters = (96.0 + 52.0 * depth).min(3200.0) as u32;
        self.pos = 0;
        self.pass_t0 = t;
    }

    /// Liczy kolejne piksele przebiegu (w kolejności z przeplotem) do limitu czasu / wierszy.
    fn render(&mut self, g: &mut Grid, deadline: Option<Instant>, max_rows: usize) {
        let (w, h) = (g.cols, g.rows);
        let total = self.order.len() * w;
        let end = (self.pos + max_rows * w).min(total);
        let px = 2.0 * self.scale / w as f64;
        let eps = (px * 1e-3).max(1e-17);
        let pk = 1.0 / (1.0 + 0.04 * (MB_START / self.scale).log2().max(0.0)) as f32;
        while self.pos < end {
            let (k, x) = (self.pos / w, self.pos % w);
            let y = self.order[k] as usize;
            let cr = MB_X + (x as f64 + 0.5 - w as f64 * 0.5) * px;
            let ci = MB_Y - (y as f64 + 0.5 - h as f64 * 0.5) * px * ASPECT as f64;
            let mu = mandel(cr, ci, self.iters, eps);
            g.cells[y * w + x] = if mu < 0.0 {
                space(0x010204)
            } else {
                let p = (mu.max(0.0) + 1.0).sqrt() * 5.0 * pk + 2.0;
                self.pal[(p as usize) % MB_P]
            };
            self.pos += 1;
            if self.pos & 15 == 0 {
                if let Some(d) = deadline {
                    if Instant::now() >= d {
                        break;
                    }
                }
            }
        }
    }
}

impl Effect for Mandel {
    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let h = g.rows;
        self.order.clear();
        for s in [0, 4, 2, 6, 1, 5, 3, 7] {
            self.order.extend((s..h).step_by(8).map(|y| y as u32));
        }
        // cykliczna paleta: granat → turkus → kremowy → bursztyn → bordo
        let stops = [(0.0, 0x0c1a44), (0.22, 0x1f6090), (0.42, 0x7cc0b4), (0.52, 0xe6dcb0), (0.66, 0xd88a3c), (0.82, 0x7a2840), (1.0, 0x0c1a44)];
        const CH: [char; 8] = ['.', ':', '-', '=', '+', '*', '#', '%'];
        self.pal = (0..MB_P)
            .map(|i| {
                let fg = gradient(&stops, i as f32 / MB_P as f32);
                let l = color::luminance(fg);
                let ch = CH[((l * 1.4 * 7.0) as usize).min(7)];
                Cell::new(ch, fg, scale(fg, 0.16))
            })
            .collect();
        // pierwszy obraz liczony od razu w całości
        self.start_pass(cx.t, MB_START);
        self.render(g, None, h);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (w, h) = (g.cols, g.rows);
        if self.order.len() != h || self.pal.is_empty() {
            return;
        }
        let t = cx.t;
        if self.pos >= self.order.len() * w {
            let el = t - self.pass_t0;
            if el < MB_PASS {
                return;
            }
            let mut s = self.scale * (-MB_RATE * el as f64).exp().max(0.8);
            if s < MB_END {
                s = MB_START; // koniec precyzji f64 – od nowa
            }
            self.start_pass(t, s);
        }
        // przebieg rozłożony na co najmniej MB_PASS sekund, limit czasu na klatkę
        let rows = ((h as f32 * cx.dt / MB_PASS).ceil() as usize).max(1);
        let budget = (cx.dt * 3500.0).clamp(120.0, 900.0) as u64;
        self.render(g, Some(Instant::now() + Duration::from_micros(budget)), rows);
    }
}

// ===========================================================================
// Synthwave
// ===========================================================================

const SW_M: u32 = 1 << 24; // znacznik subpiksela gór (zasłaniają słońce)

#[derive(Default)]
struct Synth {
    bg: Vec<Cell>,
    pix: Vec<u32>, // subpiksele nieba i gór: w × 2·hz
    hz: usize,
    sun: [f32; 3],
    sbox: [usize; 4],
    stars: Vec<(usize, f32, f32, u32)>,
    hc: f32,
}

pub fn synthwave() -> Box<dyn Effect> {
    Box::new(Synth::default())
}

/// Kolor słońca: `v` = -1 (góra) … 0,35 (horyzont).
fn sun_col(v: f32) -> u32 {
    gradient(&[(0.0, 0xffe08a), (0.4, 0xffa262), (0.75, 0xff5c8a), (1.0, 0xe0408c)], (v + 1.0) / 1.35)
}

impl Effect for Synth {
    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (w, h) = (g.cols, g.rows);
        let wf = w as f32;
        let hz = ((h as f32 * 0.62).round() as usize).clamp(1, h.saturating_sub(1).max(1));
        self.hz = hz;
        let ph = 2 * hz;
        let phf = ph as f32;
        let r = (phf * 0.62).min(wf * 0.2).max(1.0);
        let (scx, scy) = (wf * 0.5, phf - r * 0.35);
        self.sun = [scx, scy, r];
        // góry: wyższe po bokach, niższe na środku (słońce widoczne)
        let ridge = |x: f32, seed: i32, f: f32| {
            let mut s = 0.0;
            let mut a = 1.0;
            let mut fr = f;
            for o in 0..4 {
                s += a * (1.0 - (noise2(x * fr, 0.5, seed + o) * 2.0 - 1.0).abs());
                a *= 0.5;
                fr *= 2.1;
            }
            s / 1.875
        };
        let mut hb = vec![0.0f32; w];
        let mut hfr = vec![0.0f32; w];
        for x in 0..w {
            let side = ((x as f32 + 0.5 - scx).abs() / (wf * 0.5)).min(1.0);
            hb[x] = phf * (0.05 + 0.30 * side.powf(1.4)) * (0.45 + 0.55 * ridge(x as f32, 31, 0.035));
            hfr[x] = phf * (0.02 + 0.17 * side.powf(1.8)) * (0.4 + 0.6 * ridge(x as f32, 57, 0.05));
        }
        self.pix = vec![0; w * ph];
        for py in 0..ph {
            let sky = gradient(&[(0.0, 0x04020c), (0.5, 0x10051f), (0.82, 0x240a36), (1.0, 0x3c1046)], py as f32 / phf);
            let hgt = phf - py as f32 - 0.5;
            for x in 0..w {
                let dx = x as f32 + 0.5 - scx;
                let dy = py as f32 + 0.5 - scy;
                let d = (dx * dx + dy * dy).sqrt();
                // poświata wokół słońca
                let glow = 0.35 * (-(d - r).max(0.0) / (r * 0.6)).exp();
                let c = if hgt <= hfr[x] {
                    SW_M | if hgt > hfr[x] - 1.0 { 0x9a2e8e } else { 0x0d0519 }
                } else if hgt <= hb[x] {
                    SW_M | if hgt > hb[x] - 1.0 { 0x4a1f6a } else { 0x1a0a30 }
                } else {
                    lerp(sky, 0x6a1a5a, glow)
                };
                self.pix[py * w + x] = c;
            }
        }
        self.bg = vec![BLANK; w * h];
        for y in 0..hz {
            for x in 0..w {
                let (a, b) = (self.pix[2 * y * w + x] & 0xFFFFFF, self.pix[(2 * y + 1) * w + x] & 0xFFFFFF);
                self.bg[y * w + x] = half(a, b);
            }
        }
        let sx0 = (scx - r - 1.0).max(0.0) as usize;
        let sx1 = ((scx + r + 2.0) as usize).min(w);
        let sy0 = ((scy - r) * 0.5 - 1.0).max(0.0) as usize;
        self.sbox = [sx0, sx1, sy0.min(hz), hz];
        // gwiazdy (poza obszarem słońca i nad górami)
        self.stars.clear();
        for y in 0..hz {
            for x in 0..w {
                let i = y * w + x;
                let in_sun = x >= sx0 && x < sx1 && y >= sy0;
                if in_sun || (self.pix[(2 * y + 1) * w + x] & SW_M) != 0 {
                    continue;
                }
                let p = 0.03 * (1.0 - y as f32 / hz as f32).powf(1.5);
                if cx.rng.chance(p) {
                    let col = cx.rng.pick(&[0xc8c0e0u32, 0xe0b0d8, 0xa8b8f0]);
                    self.stars.push((i, cx.rng.range(0.5, 2.0), cx.rng.range(0.0, TAU), col));
                }
            }
        }
        // podłoga: tło, odbicie słońca, linie zbiegające się w punkcie zbiegu
        let d = (h - hz).max(1) as f32;
        self.hc = d * 1.6;
        for y in hz..h {
            let dy = (y - hz) as f32 + 0.5;
            let base = lerp(0x1c0628, 0x07020e, (dy / d).sqrt());
            for x in 0..w {
                let ax = ((x as f32 + 0.5 - scx).abs() / (r * 0.9)).min(1.0);
                let refl = 0.35 * (1.0 - ax).powf(1.5) * (1.0 - dy / d).max(0.0).powi(3);
                self.bg[y * w + x] = space(lerp(base, 0x6a1a52, quant(refl, 8)));
            }
        }
        let gap = wf / 9.0;
        let kmax = (wf * 0.5 / (gap / d).max(0.01)) as i32 + 1;
        for kk in -kmax..=kmax {
            let m = kk as f32 * gap / d; // przesunięcie w kolumnach na wiersz
            let ang = ASPECT.atan2(m.abs()).to_degrees();
            let ch = if ang > 72.0 {
                '|'
            } else if ang > 24.0 {
                if kk > 0 { '\\' } else { '/' }
            } else {
                '_'
            };
            for y in hz + 1..h {
                let dy = (y - hz) as f32;
                let xa = scx + m * dy;
                let xb = scx + m * (dy + 1.0);
                let (lo, hi) = (xa.min(xb).round() as i32, (xa.max(xb).round() as i32 - 1).max(xa.min(xb).round() as i32));
                let br = 0.25 + 0.75 * quant((dy / d).powf(0.7), 6);
                for x in lo..=hi {
                    if x >= 0 && (x as usize) < w {
                        let i = y * w + x as usize;
                        self.bg[i] = Cell::new(ch, scale(0xc8409e, br), self.bg[i].bg);
                    }
                }
            }
        }
        for x in 0..w {
            let i = hz * w + x;
            if hz < h {
                self.bg[i] = Cell::new('─', 0xd85aa8, self.bg[i].bg);
            }
        }
        g.cells.copy_from_slice(&self.bg);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (w, h) = (g.cols, g.rows);
        if self.bg.len() != w * h || self.pix.len() != w * 2 * self.hz {
            return;
        }
        let t = cx.t;
        // 1) słońce z pasami przesuwającymi się w dół
        let [scx, scy, r] = self.sun;
        let [x0, x1, y0, y1] = self.sbox;
        let band = t * 0.035;
        for y in y0..y1 {
            for x in x0..x1 {
                let mut sub = [0u32; 2];
                let mut hit = false;
                for (k, s) in sub.iter_mut().enumerate() {
                    let py = 2 * y + k;
                    let p = self.pix[py * w + x];
                    if p & SW_M != 0 {
                        *s = p & 0xFFFFFF;
                        continue;
                    }
                    let dx = x as f32 + 0.5 - scx;
                    let dy = py as f32 + 0.5 - scy;
                    let cov = (r - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
                    let v = dy / r;
                    let gapw = ((v + 0.15) / 1.15).clamp(0.0, 1.0) * 0.6;
                    if cov > 0.0 && fract(v / 0.17 - band) >= gapw {
                        *s = lerp(p, sun_col(v), quant(cov, 4));
                        hit = true;
                    } else {
                        *s = p;
                    }
                }
                let i = y * w + x;
                g.cells[i] = if hit { half(sub[0], sub[1]) } else { self.bg[i] };
            }
        }
        // 2) migoczące gwiazdy
        for &(i, f, p, col) in &self.stars {
            let b = quant(0.5 + 0.5 * (t * f + p).sin(), 3);
            let ch = if b > 0.9 { '+' } else if b > 0.4 { '·' } else { '.' };
            g.cells[i] = Cell::new(ch, scale(col, 0.35 + 0.5 * b), self.bg[i].bg);
        }
        // 3) podłoga: poziome linie płyną w stronę widza
        let hz = self.hz;
        if hz >= h {
            return;
        }
        g.cells[hz * w..].copy_from_slice(&self.bg[hz * w..]);
        let d = (h - hz) as f32;
        let phase = fract(t * 0.4);
        let mut prev = f32::MAX;
        for n in 1..400 {
            let z = n as f32 - phase;
            if z < 0.05 {
                continue;
            }
            let dy = self.hc / z;
            let spacing = prev - dy;
            prev = dy;
            if dy > d + 1.0 {
                continue;
            }
            let alpha = ((spacing - 0.5) / 1.2).clamp(0.0, 1.0);
            if dy < 1.2 || alpha <= 0.0 {
                break;
            }
            let rr = dy.floor();
            let f = dy - rr;
            let (row, ch) = if f < 0.3 { (rr - 1.0, '_') } else if f < 0.7 { (rr, '─') } else { (rr, '_') };
            let y = hz + row as usize;
            if row < 1.0 || y >= h {
                continue;
            }
            let br = alpha * (0.3 + 0.7 * (dy / d).min(1.0).powf(0.6));
            let col = scale(0xd04aa8, quant(br, 8));
            for c in &mut g.cells[y * w..(y + 1) * w] {
                if c.ch == ' ' {
                    *c = Cell::new(ch, col, c.bg);
                }
            }
        }
    }
}

// ===========================================================================
// Lampa lava
// ===========================================================================

const LV_P: usize = 40; // pole 0..4 w krokach 0,1

#[derive(Default)]
struct Lava {
    blobs: Vec<[f32; 6]>, // x, promień, okres, faza, kołysanie, amplituda
    dx: Vec<f32>,
    dy: Vec<f32>,
    r2: Vec<f32>,
    acc: Vec<f32>,
    pal: Vec<Cell>,
}

pub fn lava_lamp() -> Box<dyn Effect> {
    Box::new(Lava::default())
}

impl Effect for Lava {
    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (w, h) = (g.cols, g.rows);
        let n = 7;
        self.blobs = (0..n)
            .map(|i| {
                [
                    (i as f32 + 0.5) / n as f32 + cx.rng.range(-0.05, 0.05),
                    cx.rng.range(0.07, 0.13),
                    cx.rng.range(28.0, 55.0),
                    cx.rng.range(0.0, TAU),
                    cx.rng.range(0.02, 0.06),
                    cx.rng.range(0.25, 0.42),
                ]
            })
            .collect();
        self.dx = vec![0.0; n * w];
        self.dy = vec![0.0; n * h];
        self.r2 = vec![0.0; n];
        self.acc = vec![0.0; w];
        let bg = 0x0e0416;
        self.pal = (0..LV_P)
            .map(|i| {
                let f = (i as f32 + 0.5) / 10.0;
                if f < 0.75 {
                    space(lerp(bg, 0x2a0826, quant(f / 0.75, 5)))
                } else if f < 0.9 {
                    Cell::new('░', 0x8a1c2e, 0x2a0826)
                } else if f < 1.0 {
                    Cell::new('▒', 0xb02a2a, 0x2a0826)
                } else if f < 1.2 {
                    Cell::new('▓', 0xcc3c28, 0x5a1020)
                } else {
                    let c = gradient(&[(0.0, 0xd24a26), (0.4, 0xe0702a), (0.75, 0xeb9432), (1.0, 0xf4b848)], quant((f - 1.2) / 2.6, 6));
                    Cell::new('█', c, c)
                }
            })
            .collect();
        clear(g, bg);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (w, h) = (g.cols, g.rows);
        let n = self.blobs.len();
        if self.dx.len() != n * w || self.dy.len() != n * h {
            return;
        }
        let t = cx.t;
        let (wf, hv) = (w as f32, h as f32 * ASPECT);
        let unit = wf.min(hv * 1.6);
        for (j, b) in self.blobs.iter().enumerate() {
            let bx = wf * (b[0] + b[4] * (t * 0.05 + b[3] * 1.7).sin());
            let by = hv * (0.5 + b[5] * (TAU * t / b[2] + b[3]).sin());
            // promień "oddycha" powoli
            let rr = unit * b[1] * (1.0 + 0.12 * (t * 0.13 + b[3]).sin());
            self.r2[j] = rr * rr;
            for x in 0..w {
                let d = x as f32 + 0.5 - bx;
                self.dx[j * w + x] = d * d;
            }
            for y in 0..h {
                let d = (y as f32 + 0.5) * ASPECT - by;
                self.dy[j * h + y] = d * d + 0.5;
            }
        }
        for y in 0..h {
            self.acc.fill(0.0);
            for j in 0..n {
                let (dyj, r2) = (self.dy[j * h + y], self.r2[j]);
                let dx = &self.dx[j * w..(j + 1) * w];
                for (a, &d) in self.acc.iter_mut().zip(dx) {
                    *a += r2 / (d + dyj);
                }
            }
            let row = &mut g.cells[y * w..(y + 1) * w];
            for (c, &f) in row.iter_mut().zip(&self.acc) {
                *c = self.pal[((f * 10.0) as usize).min(LV_P - 1)];
            }
        }
    }
}
