//! Tapety: Demoscena i geometria.
//!
//! Efekty pełnoekranowe (plazma, tunel, fale, spirala, kalejdoskop, lampa)
//! liczą wartość każdej komórki z tablic przygotowanych w `init` i
//! zamieniają ją na jedną z kilkunastu gotowych komórek palety – w klatce
//! zmieniają się więc tylko komórki na granicach pasm. Efekty z obiektami
//! (sześcian, pączek, helisa, oscyloskop) kopiują zapamiętane tło i rysują
//! na nim obiekt; renderer i tak rysuje tylko różnice.
//!
//! Każdy efekt ma nazwane kolory (`colors()`, zawsze z "Tło"); wszystkie
//! palety są z nich wyliczane w `init`. Ciężkie efekty przeliczają się
//! najwyżej ~45 razy na sekundę (`Pace`), więc wysoki FPS nie mnoży kosztu.

use super::*;
use crate::color::{lerp, scale};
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

/// Mieszanka dwóch kolorów z podbitym nasyceniem (żywsze kolory pośrednie).
fn vivid_mix(a: u32, b: u32, t: f32, k: f32) -> u32 {
    let (r, g, bb) = color::to_f(lerp(a, b, t));
    let m = (r + g + bb) / 3.0;
    color::rgbf(m + (r - m) * (1.0 + k), m + (g - m) * (1.0 + k), m + (bb - m) * (1.0 + k))
}

/// Ogranicza częstotliwość przeliczania ciężkich efektów przy bardzo wysokim FPS
/// (animacja zależy od czasu, więc pominięte klatki niczego nie psują).
#[derive(Default)]
struct Pace(f32);

impl Pace {
    const MIN_DT: f32 = 1.0 / 45.0;
    /// Następny `due` od razu zwróci klatkę (po `init`).
    fn ready() -> Pace {
        Pace(Pace::MIN_DT)
    }
    /// Zgromadzony czas, jeśli pora przeliczyć klatkę.
    fn due(&mut self, dt: f32) -> Option<f32> {
        self.0 += dt;
        if self.0 >= Pace::MIN_DT {
            let a = self.0;
            self.0 = 0.0;
            Some(a)
        } else {
            None
        }
    }
}

const fn slot(id: &'static str, name: &'static str, default: u32) -> ColorSlot {
    ColorSlot { id, name, default }
}

/// Kolory domyślne z listy slotów.
const fn defaults<const N: usize>(s: &[ColorSlot; N]) -> [u32; N] {
    let mut a = [0u32; N];
    let mut i = 0;
    while i < N {
        a[i] = s[i].default;
        i += 1;
    }
    a
}

/// Kopiuje kolory użytkownika (nadmiar pomija, brakujące zostawia bez zmian).
fn copy_colors(dst: &mut [u32], src: &[u32]) {
    for (d, &c) in dst.iter_mut().zip(src) {
        *d = c & 0xFFFFFF;
    }
}

/// `colors` / `set_colors` dla efektu z polem `col` (palety liczy potem `init`).
macro_rules! color_api {
    ($slots:expr) => {
        fn colors(&self) -> &'static [ColorSlot] {
            &$slots
        }
        fn set_colors(&mut self, c: &[u32]) {
            copy_colors(&mut self.col, c);
        }
    };
}

// ===========================================================================
// Plazma
// ===========================================================================

const PL_N: usize = 16;

const PL_COLORS: [ColorSlot; 5] = [
    slot("c1", "Color 1", 0x26388a),
    slot("c2", "Color 2", 0x50b4a8),
    slot("c3", "Color 3", 0x60389a),
    slot("c4", "Color 4", 0xdc8c78),
    slot("bg", "Background", 0x141a3c),
];

#[derive(Default)]
struct Plasma {
    pace: Pace,
    col: [u32; 5],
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
    Box::new(Plasma { col: defaults(&PL_COLORS), ..Default::default() })
}

impl Effect for Plasma {
    color_api!(PL_COLORS);

    fn init(&mut self, g: &mut Grid, _cx: &mut Ctx) {
        self.pace = Pace::ready();
        let (w, h) = (g.cols, g.rows);
        for v in [&mut self.ca, &mut self.cs, &mut self.cc, &mut self.cd] {
            *v = vec![0.0; w];
        }
        for v in [&mut self.ra, &mut self.rs, &mut self.rc, &mut self.rd] {
            *v = vec![0.0; h];
        }
        // cykliczna paleta: tło → kolor 1 → 2 → 3 → 4 → tło (pośrednie = mieszanki);
        // gęstość znaku według jasności koloru
        let [c1, c2, c3, c4, bg] = self.col;
        let stops = [
            (0.0, bg),
            (0.14, c1),
            (0.28, lerp(c1, c2, 0.5)),
            (0.4, c2),
            (0.5, lerp(c2, c3, 0.45)),
            (0.6, c3),
            (0.73, lerp(c3, c4, 0.5)),
            (0.85, c4),
            (0.93, lerp(c4, bg, 0.55)),
            (1.0, bg),
        ];
        const CH: [char; 8] = ['.', ':', ';', '+', '*', 'o', '%', '#'];
        self.pal = (0..PL_N)
            .map(|i| {
                let fg = scale(gradient(&stops, i as f32 / PL_N as f32), 0.9);
                let l = color::luminance(fg);
                let ch = CH[(((l - 0.08) / 0.5 * 7.0).round().max(0.0) as usize).min(7)];
                Cell::new(ch, fg, scale(fg, 0.14))
            })
            .collect();
        clear(g, 0);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        if self.pace.due(cx.dt).is_none() {
            return;
        }
        let (w, h) = (g.cols, g.rows);
        if self.ca.len() != w || self.ra.len() != h {
            return;
        }
        let t = cx.t;
        let s = 13.0 / w as f32; // ok. 13 jednostek na szerokość ekranu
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

const TU_COLORS: [ColorSlot; 3] = [
    slot("tile1", "Light tiles", 0x4cb4c8),
    slot("tile2", "Dark tiles", 0x3c44b0),
    slot("bg", "Background", 0x020309),
];

#[derive(Default)]
struct Tunnel {
    pace: Pace,
    col: [u32; 3],
    w: usize,
    h: usize,
    // tablice dla obszaru 2× większego od ekranu: środek tunelu może się przesuwać
    dep: Vec<f32>,
    ang: Vec<f32>,
    lv: Vec<u8>,
    pal: Vec<Cell>, // [kafelek 0/1][poziom cienia]
}

pub fn tunnel() -> Box<dyn Effect> {
    Box::new(Tunnel { col: defaults(&TU_COLORS), ..Default::default() })
}

impl Effect for Tunnel {
    color_api!(TU_COLORS);

    fn init(&mut self, g: &mut Grid, _cx: &mut Ctx) {
        self.pace = Pace::ready();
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
                self.dep.push(4.0 / r.max(0.02));
                self.ang.push(dy.atan2(dx) / TAU);
                let s = smooth(0.1, 1.5, r).powf(0.8) * (1.0 - 0.3 * smooth(1.4, 2.4, r));
                self.lv.push((s * (TU_L - 1) as f32).round() as u8);
            }
        }
        // jasny kafelek: turkus, ciemny: granat; znak według jasności
        const CH: [char; 10] = [' ', '.', '·', ':', ';', '+', '*', 'o', '%', '#'];
        let [ca, cb, bg] = self.col;
        self.pal = Vec::with_capacity(TU_L * 2);
        for c in 0..2 {
            for l in 0..TU_L {
                let b = l as f32 / (TU_L - 1) as f32 * if c == 0 { 1.0 } else { 0.45 };
                let ch = CH[((b * 9.0).round() as usize).min(9)];
                let col = if c == 0 { ca } else { cb };
                self.pal.push(if ch == ' ' {
                    space(bg)
                } else {
                    Cell::new(ch, scale(col, 0.3 + 0.55 * b), lerp(bg, scale(col, 0.12), b))
                });
            }
        }
        clear(g, bg);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        if self.pace.due(cx.dt).is_none() {
            return;
        }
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
                let v = (self.ang[i] + rot + d * 0.006) * 20.0;
                let c = ((u.floor() as i32 ^ v.floor() as i32) & 1) as usize;
                row[x] = self.pal[c * TU_L + l];
            }
        }
    }
}

// ===========================================================================
// Sześcian
// ===========================================================================

const CU_COLORS: [ColorSlot; 4] = [
    slot("outer", "Outer cube", 0x7ad6ea),
    slot("inner", "Inner cube", 0xc08ae8),
    slot("vertex", "Vertex highlight", 0xffffff),
    slot("bg", "Background", 0x0b111c),
];

#[derive(Default)]
struct Cube {
    col: [u32; 4],
    bg: Vec<Cell>,
    zb: Vec<f32>,
}

pub fn cube() -> Box<dyn Effect> {
    Box::new(Cube { col: defaults(&CU_COLORS), ..Default::default() })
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
            let br = 0.35 + 0.65 * quant(1.0 - (z - zr.0) / (zr.1 - zr.0), 8);
            g.cells[i] = Cell::new(ch, scale(col, br), g.cells[i].bg);
        }
    }
}

impl Effect for Cube {
    color_api!(CU_COLORS);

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
                self.bg.push(space(lerp(self.col[3], scale(self.col[3], 0.3), quant(r, 12))));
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
            ([t * 0.31, t * 0.43, t * 0.17], 1.0f32, self.col[0], '●'),
            ([-t * 0.52, t * 0.29, -t * 0.23], 0.48, self.col[1], '•'),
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
                        g.cells[i] = Cell::new(vch, scale(lerp(col, self.col[2], 0.35), br), g.cells[i].bg);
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

const DN_COLORS: [ColorSlot; 5] = [
    slot("shade", "Shadow", 0x4a2a14),
    slot("body", "Color", 0xb86a2c),
    slot("light", "Light", 0xfde2a8),
    slot("glow", "Glow", 0x150d0c),
    slot("bg", "Background", 0x060507),
];

#[derive(Default)]
struct Donut {
    pace: Pace,
    col: [u32; 5],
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
    Box::new(Donut { col: defaults(&DN_COLORS), ..Default::default() })
}

impl Effect for Donut {
    color_api!(DN_COLORS);

    fn init(&mut self, g: &mut Grid, _cx: &mut Ctx) {
        self.pace = Pace::ready();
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
        // liczba próbek ~ obwód na ekranie (dziury dopełnia step)
        let nt = ((k1x * 1.5) as usize).clamp(24, 900);
        let np = ((k1x * 4.2) as usize).clamp(48, 2400);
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
                self.bg.push(space(lerp(self.col[3], self.col[4], quant(smooth(0.2, 1.6, r), 10))));
            }
        }
        let [shade, body, light, _, _] = self.col;
        let stops = [(0.0, shade), (0.45, body), (0.8, lerp(body, light, 0.62)), (1.0, light)];
        self.pal = (0..12).map(|i| Cell::new(DN_CH[i], gradient(&stops, i as f32 / 11.0), 0)).collect();
        g.cells.copy_from_slice(&self.bg);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        if self.pace.due(cx.dt).is_none() {
            return;
        }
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
        // wzory z "donut.c"; składowe zależne tylko od theta liczone raz na okrąg
        for j in 0..self.ct.len() {
            let (ct, st) = (self.ct[j], self.st[j]);
            let hh = ct + 2.0;
            let (ad, bd) = (hh * sa, st * ca + 5.0);
            let (at, bt) = (hh * ca, -st * sa);
            let (hcb, hsb) = (hh * cb, hh * sb);
            let n0 = 8.0 * (st * sa * cb - st * ca);
            let (n1, n2) = (-8.0 * ct * (ca * cb + sa), -8.0 * ct * sb);
            for i in 0..self.cp.len() {
                let (cp, sp) = (self.cp[i], self.sp[i]);
                let d = 1.0 / (sp * ad + bd);
                let tt = sp * at + bt;
                let x = (cxs + k1x * d * (cp * hcb - tt * sb)) as i32;
                let y = (cys + k1y * d * (cp * hsb + tt * cb)) as i32;
                if x < 0 || y < 0 || x >= wi || y >= hi {
                    continue;
                }
                let o = (y * wi + x) as usize;
                if d > self.zb[o] {
                    self.zb[o] = d;
                    self.lum[o] = (n0 + sp * n1 + cp * n2).clamp(0.0, 11.0) as u8;
                }
            }
        }
        for y in y0..y1 {
            for x in x0..x1 {
                let o = y * w + x;
                let mut z = self.zb[o];
                let mut lum = self.lum[o];
                // pojedyncze dziury między próbkami: weź bliższego sąsiada
                if z == 0.0 && x > x0 && x + 1 < x1 && y > y0 && y + 1 < y1 {
                    let (l, r, u, dn) = (self.zb[o - 1], self.zb[o + 1], self.zb[o - w], self.zb[o + w]);
                    if l > 0.0 && r > 0.0 {
                        (z, lum) = if l > r { (l, self.lum[o - 1]) } else { (r, self.lum[o + 1]) };
                    } else if u > 0.0 && dn > 0.0 {
                        (z, lum) = if u > dn { (u, self.lum[o - w]) } else { (dn, self.lum[o + w]) };
                    }
                }
                g.cells[o] = if z > 0.0 {
                    let p = self.pal[lum as usize];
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

const IF_L: usize = 10;

const IF_COLORS: [ColorSlot; 4] = [
    slot("wave", "Waves", 0x16507e),
    slot("bright", "Bright waves", 0x2a96a6),
    slot("crest", "Wave crests", 0x86dcd8),
    slot("bg", "Background", 0x020509),
];

#[derive(Default)]
struct Interf {
    pace: Pace,
    col: [u32; 4],
    lut: Lut,
    dx: Vec<f32>, // [źródło][kolumna] – kwadraty odległości w poziomie
    dy: Vec<f32>, // [źródło][wiersz]
    pal: Vec<Cell>,
}

pub fn interference() -> Box<dyn Effect> {
    Box::new(Interf { col: defaults(&IF_COLORS), ..Default::default() })
}

impl Effect for Interf {
    color_api!(IF_COLORS);

    fn init(&mut self, g: &mut Grid, _cx: &mut Ctx) {
        self.pace = Pace::ready();
        let (w, h) = (g.cols, g.rows);
        self.dx = vec![0.0; 3 * w];
        self.dy = vec![0.0; 3 * h];
        // od doliny (ciemno) do grzbietu fali (jasny turkus)
        const CH: [char; IF_L] = [' ', ' ', ' ', ' ', '.', '·', '~', '*', 'o', 'O'];
        let [wave, bright, crest, bg0] = self.col;
        let fgs = [(0.0, lerp(bg0, wave, 0.42)), (0.45, wave), (0.75, bright), (1.0, crest)];
        let bgs = [(0.0, bg0), (0.5, lerp(bg0, wave, 0.09)), (1.0, lerp(bg0, bright, 0.17))];
        self.pal = (0..IF_L)
            .map(|i| {
                let f = i as f32 / (IF_L - 1) as f32;
                let fg = gradient(&fgs, f);
                let bg = gradient(&bgs, f);
                if CH[i] == ' ' {
                    space(bg)
                } else {
                    Cell::new(CH[i], fg, bg)
                }
            })
            .collect();
        clear(g, bg0);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        if self.pace.due(cx.dt).is_none() {
            return;
        }
        let (w, h) = (g.cols, g.rows);
        if self.dx.len() != 3 * w || self.dy.len() != 3 * h {
            return;
        }
        let t = cx.t;
        let (wf, hv) = (w as f32, h as f32 * ASPECT);
        let lam = wf.max(hv) / 9.0;
        let k = TAU / lam.max(1.0);
        let ph = t * 0.45;
        // trzy źródła krążące po wolnych krzywych Lissajous
        const P: [[f32; 4]; 3] = [[0.071, 0.047, 0.0, 1.3], [0.053, 0.083, 2.1, 0.4], [0.041, 0.061, 4.2, 2.7]];
        for (j, p) in P.iter().enumerate() {
            let sx = wf * (0.5 + 0.36 * (t * p[0] + p[2]).sin());
            let sy = hv * (0.5 + 0.36 * (t * p[1] + p[3]).sin());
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
        // suma -3..3 → poziomy palety (skrajne wartości przycięte)
        let m = IF_L as f32 / 4.6;
        for y in 0..h {
            let (a0, a1, a2) = (self.dy[y], self.dy[h + y], self.dy[2 * h + y]);
            let row = &mut g.cells[y * w..(y + 1) * w];
            for x in 0..w {
                let v = lut.sin((d0[x] + a0).sqrt() * k - ph)
                    + lut.sin((d1[x] + a1).sqrt() * k - ph)
                    + lut.sin((d2[x] + a2).sqrt() * k - ph);
                row[x] = self.pal[(((v + 2.2).max(0.0) * m) as usize).min(IF_L - 1)];
            }
        }
    }
}

// ===========================================================================
// Spirala
// ===========================================================================

const SP_F: usize = 6; // poziomy wygaszania (środek / brzegi)
const SP_S: usize = 3; // podpoziomy w pasie (miękkie brzegi)

const SP_COLORS: [ColorSlot; 3] = [
    slot("band1", "Band 1", 0x9060d8),
    slot("band2", "Band 2", 0x38a8b4),
    slot("bg", "Background", 0x040309),
];

#[derive(Default)]
struct Spiral {
    pace: Pace,
    col: [u32; 3],
    base: Vec<f32>,
    fade: Vec<u8>,
    pal: Vec<Cell>, // [wygaszenie][pas 0/1][podpoziom]
}

pub fn spiral() -> Box<dyn Effect> {
    Box::new(Spiral { col: defaults(&SP_COLORS), ..Default::default() })
}

impl Effect for Spiral {
    color_api!(SP_COLORS);

    fn init(&mut self, g: &mut Grid, _cx: &mut Ctx) {
        self.pace = Pace::ready();
        let (w, h) = (g.cols, g.rows);
        let r0 = 0.5 * (w as f32).min(h as f32 * ASPECT).max(1.0);
        const ARMS: f32 = 2.0;
        const K: f32 = 1.5;
        self.base = Vec::with_capacity(w * h);
        self.fade = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let dx = x as f32 + 0.5 - w as f32 * 0.5;
                let dy = (y as f32 + 0.5 - h as f32 * 0.5) * ASPECT;
                let r = ((dx * dx + dy * dy).sqrt() / r0).max(1e-3);
                // ramiona spirali logarytmicznej: kąt + log(r)
                self.base.push(dy.atan2(dx) / TAU * ARMS + r.ln() * K);
                let f = smooth(0.03, 0.3, r) * (1.0 - 0.6 * smooth(0.8, 2.3, r));
                self.fade.push((f * (SP_F - 1) as f32).round() as u8);
            }
        }
        let [c1, c2, bg] = self.col;
        let cols = [c1, c2];
        const CH: [char; SP_S] = ['░', '▒', '▓'];
        self.pal = Vec::with_capacity(SP_F * 2 * SP_S);
        for f in 0..SP_F {
            let ff = f as f32 / (SP_F - 1) as f32;
            for col in cols {
                for (l, &ch) in CH.iter().enumerate() {
                    let b = ff * (0.45 + 0.55 * l as f32 / (SP_S - 1) as f32);
                    self.pal.push(if f == 0 { space(bg) } else { Cell::new(ch, scale(col, 0.62 * b), lerp(bg, scale(col, 0.1), ff)) });
                }
            }
        }
        clear(g, bg);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        if self.pace.due(cx.dt).is_none() {
            return;
        }
        if self.base.len() != g.cells.len() {
            return;
        }
        let off = cx.t * 0.12;
        for (i, c) in g.cells.iter_mut().enumerate() {
            let f = fract(self.base[i] - off) * 2.0;
            let s = f as usize & 1; // który pas
            let tri = 1.0 - (fract(f) * 2.0 - 1.0).abs(); // 0 na brzegu pasa, 1 w środku
            let l = ((tri * SP_S as f32) as usize).min(SP_S - 1);
            *c = self.pal[(self.fade[i] as usize * 2 + s) * SP_S + l];
        }
    }
}

// ===========================================================================
// Kalejdoskop
// ===========================================================================

const KT: usize = 128; // rozmiar tekstury
const KH: usize = 12; // odcienie
const KV: usize = 8; // jasności

const KA_COLORS: [ColorSlot; 6] = [
    slot("glass1", "Glass 1", 0xff8095),
    slot("glass2", "Glass 2", 0xffd980),
    slot("glass3", "Glass 3", 0x80ffdf),
    slot("glass4", "Glass 4", 0x80bbff),
    slot("glass5", "Glass 5", 0xca80ff),
    slot("bg", "Background", 0x050408),
];

#[derive(Default)]
struct Kaleido {
    pace: Pace,
    col: [u32; 6],
    lut: Lut,
    rad: Vec<f32>,
    ang: Vec<f32>,
    vig: Vec<f32>,
    th: Vec<u8>,
    tv: Vec<u8>,
    pal: Vec<Cell>, // [odcień][jasność]
}

pub fn kaleidoscope() -> Box<dyn Effect> {
    Box::new(Kaleido { col: defaults(&KA_COLORS), ..Default::default() })
}

impl Effect for Kaleido {
    color_api!(KA_COLORS);

    fn init(&mut self, g: &mut Grid, _cx: &mut Ctx) {
        self.pace = Pace::ready();
        let (w, h) = (g.cols, g.rows);
        if self.th.is_empty() {
            // kafelkowana tekstura "szkiełek": komórki Voronoi z losowym odcieniem
            // i jasnością, ciemne szczeliny na granicach
            const NP: usize = 46;
            let kt = KT as f32;
            let pts: Vec<(f32, f32, u32)> = (0..NP as i32)
                .map(|i| {
                    let hs = hash2(i, 977);
                    ((hs & 0xFFFF) as f32 / 65536.0 * kt, (hs >> 16) as f32 / 65536.0 * kt, hash2(i, 31))
                })
                .collect();
            self.th = Vec::with_capacity(KT * KT);
            self.tv = Vec::with_capacity(KT * KT);
            for j in 0..KT {
                for i in 0..KT {
                    let (mut d1, mut d2, mut best) = (f32::MAX, f32::MAX, 0u32);
                    for &(px, py, hs) in &pts {
                        let dx = (i as f32 + 0.5 - px).abs();
                        let dy = (j as f32 + 0.5 - py).abs();
                        let (dx, dy) = (dx.min(kt - dx), dy.min(kt - dy));
                        let d = (dx * dx + dy * dy).sqrt();
                        if d < d1 {
                            d2 = d1;
                            d1 = d;
                            best = hs;
                        } else if d < d2 {
                            d2 = d;
                        }
                    }
                    let base = 3 + (best >> 8) % (KV as u32 - 3); // 3..KV-1
                    let v = if d2 - d1 < 1.5 { 0 } else { (base as f32 * (1.0 - 0.35 * (d1 / 18.0).min(1.0))).round() as u8 };
                    self.tv.push(v.min(KV as u8 - 1));
                    self.th.push((best % KH as u32) as u8);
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
                self.rad.push(r * 48.0);
                self.ang.push(dy.atan2(dx));
                self.vig.push(1.0 - 0.6 * smooth(0.85, 2.0, r));
            }
        }
        let bg = self.col[5];
        const CH: [char; KV] = [' ', '.', '·', ':', '+', '*', '#', '%'];
        self.pal = Vec::with_capacity(KH * KV);
        for hi in 0..KH {
            // KH odcieni szkiełek: cykliczne przejście przez 5 kolorów użytkownika
            let pos = hi as f32 * 5.0 / KH as f32;
            let k = pos as usize;
            let glass = lerp(self.col[k % 5], self.col[(k + 1) % 5], fract(pos));
            for vi in 0..KV {
                let b = vi as f32 / (KV - 1) as f32;
                self.pal.push(if vi == 0 {
                    space(bg)
                } else {
                    Cell::new(CH[vi], scale(glass, 0.28 + 0.57 * b), lerp(bg, scale(glass, 0.05 + 0.13 * b), 0.85))
                });
            }
        }
        clear(g, bg);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        if self.pace.due(cx.dt).is_none() {
            return;
        }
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
    rungs: bool,
}

const DNA_COLORS: [ColorSlot; 6] = [
    slot("strand1", "Strand 1 & letter C", 0x5ea6e8),
    slot("strand2", "Strand 2", 0xc47ad8),
    slot("base_a", "Letter A", 0x6cc47a),
    slot("base_t", "Letter T", 0xe07070),
    slot("base_g", "Letter G", 0xe0c060),
    slot("bg", "Background", 0x040912),
];

#[derive(Default)]
struct Dna {
    pace: Pace,
    col: [u32; 6],
    bg: Vec<Cell>,
    hx: Vec<Hx>,
    ya: Vec<f32>,
}

pub fn dna() -> Box<dyn Effect> {
    Box::new(Dna { col: defaults(&DNA_COLORS), ..Default::default() })
}

const BASES: [(char, char); 4] = [('A', 'T'), ('T', 'A'), ('G', 'C'), ('C', 'G')];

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
        let cl = self.col;
        let (col_a, col_b) = (cl[0], cl[1]);
        // kolory liter (C – rozjaśniony kolor nici 1)
        let bcol = |c: char| match c {
            'A' => cl[2],
            'T' => cl[3],
            'G' => cl[4],
            _ => lerp(col_a, 0xffffff, 0.06),
        };
        const DEP: [char; 5] = ['•', '•', '●', '●', '●'];
        let put = |g: &mut Grid, x: usize, y: i32, ch: char, fg: u32| {
            if y >= 0 && (y as usize) < h {
                let i = y as usize * w + x;
                g.cells[i] = Cell::new(ch, fg, g.cells[i].bg);
            }
        };
        let strand = |g: &mut Grid, x: usize, y0: f32, y1: f32, z: f32, col: u32| {
            let (lo, hi) = (y0.min(y1).round() as i32, y0.max(y1).round() as i32);
            let zi = (((z + 1.0) * 0.5 * 4.0).round() as usize).min(4);
            let br = dim * (0.42 + 0.58 * zi as f32 / 4.0);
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
            if hx.rungs && (s / hx.gap).floor() > ((s - 1.0) / hx.gap).floor() {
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
                        put(g, x, y, if letter { bc } else { '│' }, scale(bcol(bc), br));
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
    color_api!(DNA_COLORS);

    fn init(&mut self, g: &mut Grid, _cx: &mut Ctx) {
        self.pace = Pace::ready();
        let (w, h) = (g.cols, g.rows);
        let hf = h as f32;
        self.bg = Vec::with_capacity(w * h);
        for y in 0..h {
            let bgc = lerp(self.col[5], scale(self.col[5], 1.7), quant(y as f32 / hf.max(1.0), 8));
            let dot = lerp(self.col[5], self.col[0], 0.13);
            for x in 0..w {
                let hs = hash2(x as i32, y as i32 + 7000);
                self.bg.push(if hs % 97 == 0 { Cell::new('·', dot, bgc) } else { space(bgc) });
            }
        }
        self.ya = vec![0.0; w + 1];
        // dwie słabe helisy w tle (bez szczebli) i jedna główna
        let mk = |cy: f32, amp: f32, spin: f32, drift: f32, dim: f32, seed: i32, rungs: bool| {
            let amp = amp.max(1.0);
            let lam = (amp * ASPECT * 2.0 * 1.25).max(8.0);
            Hx { cy, amp, k: TAU / lam, spin, drift, gap: (lam / 10.0).max(2.0), dim, seed, rungs }
        };
        self.hx = vec![
            mk(hf * 0.2, hf * 0.1, -0.35, 0.7, 0.22, 3, false),
            mk(hf * 0.8, hf * 0.1, 0.3, 0.5, 0.22, 5, false),
            mk(hf * 0.5 - 0.5, hf * 0.27, 0.6, 1.6, 1.0, 1, true),
        ];
        g.cells.copy_from_slice(&self.bg);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        if self.pace.due(cx.dt).is_none() {
            return;
        }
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

const SC_COLORS: [ColorSlot; 5] = [
    slot("trace", "Trace", 0x3cb456),
    slot("core", "Trace – brightest", 0x9cf0a4),
    slot("grid", "Grid", 0x174a28),
    slot("text", "Labels", 0x2a6a3a),
    slot("bg", "Background", 0x020604),
];

#[derive(Default)]
struct Scope {
    pace: Pace,
    col: [u32; 5],
    lv: [u32; 8], // kolory poziomów poświaty
    bg: Vec<Cell>,
    inten: Vec<f32>,
    chs: Vec<char>,
    area: [f32; 4], // środek x, środek y, amplituda x, amplituda y
}

pub fn oscilloscope() -> Box<dyn Effect> {
    Box::new(Scope { col: defaults(&SC_COLORS), ..Default::default() })
}

const SC_RATIOS: [(f32, f32); 7] = [(3.0, 2.0), (5.0, 4.0), (1.0, 2.0), (4.0, 3.0), (2.0, 3.0), (3.0, 5.0), (1.0, 3.0)];
impl Effect for Scope {
    color_api!(SC_COLORS);

    fn init(&mut self, g: &mut Grid, _cx: &mut Ctx) {
        self.pace = Pace::ready();
        let (w, h) = (g.cols, g.rows);
        let [trace, core, grid, text, bg] = self.col;
        // poziomy poświaty: tło → ślad → najjaśniejszy
        const F: [f32; 7] = [0.2, 0.33, 0.48, 0.66, 1.0, 0.4, 1.0];
        for (l, &f) in F.iter().enumerate() {
            self.lv[l + 1] = if l < 5 { lerp(bg, trace, f) } else { lerp(trace, core, f) };
        }
        self.lv[0] = bg;
        self.bg = vec![space(bg); w * h];
        self.inten = vec![0.0; w * h];
        self.chs = vec!['·'; w * h];
        // siatka 10×8 działek
        let dw = ((w as i32 - 4) / 10).max(1);
        let dh = ((h as i32 - 4) / 8).max(1);
        let (aw, ah) = (dw * 10, dh * 8);
        let x0 = (w as i32 - aw) / 2;
        let y0 = (h as i32 - ah) / 2 - if h > 12 { 1 } else { 0 };
        self.area = [x0 as f32 + aw as f32 * 0.5, y0 as f32 + ah as f32 * 0.5, aw as f32 * 0.36, ah as f32 * 0.4];
        let mut bgg = Grid { cols: w, rows: h, cells: std::mem::take(&mut self.bg) };
        let (cg, ca, cf) = (lerp(bg, grid, 0.55), grid, lerp(bg, grid, 0.85));
        for gy in 0..=8 {
            for gx in 0..=10 {
                let (x, y) = (x0 + gx * dw, y0 + gy * dh);
                // kropkowane linie siatki
                if gx < 10 {
                    for i in (2..dw).step_by(2) {
                        bgg.set(x + i, y, Cell::new('·', cg, bg));
                    }
                }
                if gy < 8 {
                    for i in 1..dh {
                        bgg.set(x, y + i, Cell::new('·', cg, bg));
                    }
                }
                bgg.set(x, y, Cell::new('+', ca, bg));
            }
        }
        // osie środkowe z drobnymi podziałkami
        let (mx, my) = (x0 + 5 * dw, y0 + 4 * dh);
        for i in 0..aw {
            if i % dw != 0 && (i * 5) % dw < 5 {
                bgg.set(x0 + i, my, Cell::new('+', cg, bg));
            }
        }
        for i in 0..ah {
            if i % dh != 0 {
                bgg.set(mx, y0 + i, Cell::new('+', cg, bg));
            }
        }
        // ramka i opis
        for x in x0..=x0 + aw {
            bgg.set(x, y0 - 1, Cell::new('─', cf, bg));
            bgg.set(x, y0 + ah + 1, Cell::new('─', cf, bg));
        }
        for y in y0..=y0 + ah {
            bgg.set(x0 - 2, y, Cell::new('│', cf, bg));
            bgg.set(x0 + aw + 2, y, Cell::new('│', cf, bg));
        }
        for x in [x0 - 2, x0 + aw + 2] {
            bgg.set(x, y0 - 1, Cell::new('─', cf, bg));
            bgg.set(x, y0 + ah + 1, Cell::new('─', cf, bg));
        }
        bgg.set(x0 - 2, y0 - 1, Cell::new('┌', cf, bg));
        bgg.set(x0 + aw + 2, y0 - 1, Cell::new('┐', cf, bg));
        bgg.set(x0 - 2, y0 + ah + 1, Cell::new('└', cf, bg));
        bgg.set(x0 + aw + 2, y0 + ah + 1, Cell::new('┘', cf, bg));
        let label = "CH1 0.5V/div   CH2 0.5V/div   X-Y   2ms/div";
        if (aw as usize) > label.len() + 4 && h > 12 {
            bgg.put_str(x0, y0 + ah + 2, label, text, bg);
        }
        self.bg = bgg.cells;
        g.cells.copy_from_slice(&self.bg);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let Some(pdt) = self.pace.due(cx.dt) else { return };
        let (w, h) = (g.cols, g.rows);
        if self.bg.len() != w * h {
            return;
        }
        let t = cx.t;
        // poświata fosforu gaśnie wykładniczo
        let decay = (-pdt / 0.35).exp();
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
                self.chs[i] = slope_ch(ax * fa * ca as f32, -ay * fb * cb as f32);
            }
            (ca, sa) = (ca * dca - sa * dsa, sa * dca + ca * dsa);
            (cb, sb) = (cb * dcb - sb * dsb, sb * dcb + cb * dsb);
        }
        let bg = self.col[4];
        for (i, c) in g.cells.iter_mut().enumerate() {
            let l = (self.inten[i] * 7.99) as usize;
            *c = if l == 0 {
                self.bg[i]
            } else {
                Cell::new(if l >= 5 { self.chs[i] } else { '·' }, self.lv[l], bg)
            };
        }
    }
}

// ===========================================================================
// Zbiór Mandelbrota
// ===========================================================================

const MB_X: f64 = -0.743643887037151;
const MB_Y: f64 = 0.13182590420533;
const MB_START: f64 = 2.2; // połowa szerokości kadru na starcie
const MB_END: f64 = 1.5e-12; // tu kończy się precyzja f64 – restart
const MB_RATE: f64 = 0.07; // tempo zoomu (1/s), wolniej gdy obliczenia nie nadążają
const MB_KEY: f64 = 0.92; // skala kolejnej klatki kluczowej względem bieżącej
const MB_P: usize = 48;
const MB_IN: u8 = 255; // komórka wewnątrz zbioru

const MB_COLORS: [ColorSlot; 6] = [
    slot("c1", "Color 1", 0x15346e),
    slot("c2", "Color 2", 0x2a7a9a),
    slot("c3", "Color 3", 0xc8bc94),
    slot("c4", "Color 4", 0xc07a36),
    slot("c5", "Color 5", 0x6a2236),
    slot("bg", "Background", 0x070c22),
];

#[derive(Default)]
struct Mandel {
    col: [u32; 6],
    inside: u32, // kolor wnętrza zbioru
    cur: Vec<u8>, // gotowa klatka kluczowa (indeksy palety) w skali s_cur
    nxt: Vec<u8>, // liczona progresywnie klatka w skali s_nxt
    mx: Vec<u16>, // odwzorowanie kolumn / wierszy ekranu na klatkę kluczową
    my: Vec<u16>,
    s_cur: f64,
    s_nxt: f64,
    s_view: f64,
    pos: usize,
    iters: u32,
    base: f32,   // najmniejsza gładka liczba iteracji poprzedniej klatki (baza kolorów)
    min_mu: f32, // ...i liczonej
    t_now: f32,
    t_begin: f32, // początek liczenia klatki kluczowej
    t_done: f32,  // koniec liczenia (< 0: jeszcze liczona)
    rate: f64,    // bieżące tempo zoomu (wolniejsze, gdy obliczenia nie nadążają)
    pal: Vec<Cell>,
}

pub fn mandelbrot() -> Box<dyn Effect> {
    Box::new(Mandel { col: defaults(&MB_COLORS), ..Default::default() })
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
    fn begin(&mut self, scale: f64) {
        self.s_nxt = scale;
        // limit iteracji rośnie z zoomem i z najmniejszą liczbą iteracji w kadrze
        let depth = (MB_START / scale).log2().max(0.0);
        let by_base = if scale < self.s_cur { 3.0 * self.base as f64 + 300.0 } else { 0.0 };
        self.iters = (96.0 + 52.0 * depth).max(by_base).min(5000.0) as u32;
        self.pos = 0;
        self.min_mu = f32::MAX;
        self.t_begin = self.t_now;
        self.t_done = -1.0;
    }

    /// Liczy kolejne piksele klatki `nxt` do limitu czasu; true = gotowa.
    fn compute(&mut self, w: usize, h: usize, deadline: Option<Instant>) -> bool {
        let total = w * h;
        let px = 2.0 * self.s_nxt / w as f64;
        // tolerancja wykrywania cyklu: drobny ułamek komórki (niewidoczny przy tej rozdzielczości)
        let eps = (px * 0.02).max(1e-17);
        while self.pos < total {
            let (x, y) = (self.pos % w, self.pos / w);
            let cr = MB_X + (x as f64 + 0.5 - w as f64 * 0.5) * px;
            let ci = MB_Y - (y as f64 + 0.5 - h as f64 * 0.5) * px * ASPECT as f64;
            let mu = mandel(cr, ci, self.iters, eps);
            self.nxt[self.pos] = if mu < 0.0 {
                MB_IN
            } else {
                // kolor względem najdalszego punktu kadru: tło ciemne, pasma ku brzegowi zbioru
                self.min_mu = self.min_mu.min(mu);
                (((mu - self.base).max(0.0).ln_1p() * 9.0) as usize % MB_P) as u8
            };
            self.pos += 1;
            if self.pos & 7 == 0 {
                if let Some(d) = deadline {
                    if Instant::now() >= d {
                        break;
                    }
                }
            }
        }
        self.pos >= total
    }

    /// Klatka `nxt` staje się bieżącą; zaczyna się liczenie kolejnej.
    fn swap(&mut self) {
        // tempo zoomu tak, by kolejna klatka kluczowa zdążyła się policzyć
        let took = (self.t_done - self.t_begin).max(0.05) as f64;
        self.rate = MB_RATE.min(-MB_KEY.ln() / took * 0.85);
        std::mem::swap(&mut self.cur, &mut self.nxt);
        self.s_cur = self.s_nxt;
        self.s_view = self.s_cur;
        if self.min_mu < f32::MAX {
            self.base = self.min_mu;
        }
        let s = self.s_cur * MB_KEY;
        self.begin(if s < MB_END { MB_START } else { s });
    }
}

impl Effect for Mandel {
    color_api!(MB_COLORS);

    fn init(&mut self, g: &mut Grid, _cx: &mut Ctx) {
        let (w, h) = (g.cols, g.rows);
        self.cur = vec![MB_IN; w * h];
        self.nxt = vec![MB_IN; w * h];
        self.mx = vec![0; w];
        self.my = vec![0; h];
        // cykliczna paleta: tło (ciemny granat) → niebieski → turkus → krem → bursztyn → bordo → tło
        let [c1, c2, c3, c4, c5, bg] = self.col;
        let stops = [(0.0, bg), (0.18, c1), (0.36, c2), (0.5, lerp(c2, c3, 0.5)), (0.58, c3), (0.7, c4), (0.84, c5), (1.0, bg)];
        self.inside = scale(bg, 0.15);
        const CH: [char; 8] = ['.', '.', ':', ';', '+', '*', '%', '#'];
        self.pal = (0..MB_P)
            .map(|i| {
                let fg = scale(gradient(&stops, i as f32 / MB_P as f32), 0.88);
                let l = color::luminance(fg);
                let ch = CH[((l * 1.5 * 7.0) as usize).min(7)];
                Cell::new(ch, fg, scale(fg, 0.15))
            })
            .collect();
        // pierwsza klatka od razu w całości (dwa razy: drugi raz z ustaloną bazą kolorów)
        self.base = 0.0;
        self.s_cur = MB_START;
        self.t_now = 0.0;
        self.begin(MB_START);
        self.compute(w, h, None);
        self.base = self.min_mu.min(1e6);
        self.begin(MB_START);
        self.compute(w, h, None);
        self.t_done = 0.0;
        self.swap();
        self.rate = MB_RATE;
        self.step_view(g);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (w, h) = (g.cols, g.rows);
        if self.cur.len() != w * h || self.mx.len() != w || self.my.len() != h {
            return;
        }
        self.t_now = cx.t;
        // obliczenia kolejnej klatki kluczowej w limicie czasu na klatkę
        let budget = (cx.dt * 4200.0).clamp(25.0, 1000.0) as u64;
        let done = self.compute(w, h, Some(Instant::now() + Duration::from_micros(budget)));
        if done && self.t_done < 0.0 {
            self.t_done = self.t_now;
        }
        // płynny zoom; czeka na klatkę kluczową, jeśli obliczenia nie nadążają
        let restart = self.s_nxt > self.s_cur;
        let target = self.s_view * (-self.rate * cx.dt as f64).exp();
        if done && (restart || target <= self.s_nxt) {
            self.swap();
        } else if !restart {
            self.s_view = target.max(self.s_nxt);
        }
        self.step_view(g);
    }
}

impl Mandel {
    /// Bieżąca klatka kluczowa przeskalowana do skali widoku (najbliższy sąsiad).
    fn step_view(&mut self, g: &mut Grid) {
        let (w, h) = (g.cols, g.rows);
        let k = (self.s_view / self.s_cur).min(1.0);
        let (cx, cy) = (w as f64 * 0.5, h as f64 * 0.5);
        for (x, m) in self.mx.iter_mut().enumerate() {
            *m = ((cx + (x as f64 + 0.5 - cx) * k) as usize).min(w - 1) as u16;
        }
        for (y, m) in self.my.iter_mut().enumerate() {
            *m = ((cy + (y as f64 + 0.5 - cy) * k) as usize).min(h - 1) as u16;
        }
        let inside = space(self.inside);
        for y in 0..h {
            let src = &self.cur[self.my[y] as usize * w..][..w];
            let row = &mut g.cells[y * w..(y + 1) * w];
            for (c, &m) in row.iter_mut().zip(&self.mx) {
                let i = src[m as usize];
                *c = if i == MB_IN { inside } else { self.pal[i as usize] };
            }
        }
    }
}

// ===========================================================================
// Synthwave
// ===========================================================================

const SW_M: u32 = 1 << 24; // znacznik subpiksela gór (zasłaniają słońce)

const SW_COLORS: [ColorSlot; 6] = [
    slot("sun_top", "Sun – top", 0xffe08a),
    slot("sun_bottom", "Sun – bottom", 0xe0408c),
    slot("mountains", "Mountains", 0x8a2a86),
    slot("grid", "Grid", 0xd04aa8),
    slot("stars", "Stars", 0xc8c0e0),
    slot("bg", "Background", 0x04020c),
];

#[derive(Default)]
struct Synth {
    col: [u32; 6],
    bg: Vec<Cell>,
    pix: Vec<u32>, // subpiksele nieba i gór: w × 2·hz
    cov: Vec<u8>,  // pokrycie subpiksela tarczą słońca 0..4 (wygładzone brzegi)
    sunc: Vec<u32>, // kolor słońca w każdym wierszu subpikseli
    hz: usize,
    sun: [f32; 3],
    sbox: [usize; 4],
    stars: Vec<(usize, f32, f32, u32)>,
    hc: f32,
}

pub fn synthwave() -> Box<dyn Effect> {
    Box::new(Synth { col: defaults(&SW_COLORS), ..Default::default() })
}

impl Effect for Synth {
    color_api!(SW_COLORS);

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
        let [sun_t, sun_b, mnt, grid, star, bg] = self.col;
        // słońce: gradient góra → dół (v = -1 … 0,35), pokrycie tarczy liczone raz
        let sun_stops = [(0.0, sun_t), (0.4, vivid_mix(sun_t, sun_b, 0.4, 0.6)), (0.75, vivid_mix(sun_t, sun_b, 0.75, 0.6)), (1.0, sun_b)];
        self.sunc = (0..ph).map(|py| scale(gradient(&sun_stops, ((py as f32 + 0.5 - scy) / r + 1.0) / 1.35), 0.9)).collect();
        self.cov = (0..w * ph)
            .map(|i| {
                let (dx, dy) = ((i % w) as f32 + 0.5 - scx, (i / w) as f32 + 0.5 - scy);
                (quant((r - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0), 5) * 4.0).round() as u8
            })
            .collect();
        let sky_stops = [(0.0, bg), (0.5, lerp(bg, grid, 0.06)), (0.82, lerp(bg, grid, 0.16)), (1.0, lerp(bg, grid, 0.27))];
        let glow_c = lerp(bg, sun_b, 0.45);
        let (mb_fill, mb_ridge, mf_fill) = (lerp(bg, mnt, 0.14), lerp(bg, mnt, 0.42), lerp(bg, mnt, 0.06));
        // góry: wyższe po bokach, niższe na środku (słońce widoczne)
        let ridge = |x: f32, seed: i32, f: f32| {
            let mut s = 0.0;
            let mut a = 1.0;
            let mut fr = f;
            for o in 0..4 {
                let r = 1.0 - (noise2(x * fr, 0.5, seed + o) * 2.0 - 1.0).abs();
                s += a * r * r;
                a *= 0.45;
                fr *= 2.3;
            }
            s / 1.7
        };
        let mut hb = vec![0.0f32; w];
        let mut hfr = vec![0.0f32; w];
        for x in 0..w {
            let side = ((x as f32 + 0.5 - scx).abs() / (wf * 0.5)).min(1.0);
            hb[x] = phf * (0.04 + 0.34 * side.powf(1.3)) * (0.3 + 0.7 * ridge(x as f32 * 140.0 / wf.max(1.0), 31, 0.06));
            hfr[x] = phf * (0.02 + 0.2 * side.powf(1.7)) * (0.3 + 0.7 * ridge(x as f32 * 140.0 / wf.max(1.0), 57, 0.09));
        }
        self.pix = vec![0; w * ph];
        for py in 0..ph {
            let sky = gradient(&sky_stops, py as f32 / phf);
            let hgt = phf - py as f32 - 0.5;
            for x in 0..w {
                let dx = x as f32 + 0.5 - scx;
                let dy = py as f32 + 0.5 - scy;
                let d = (dx * dx + dy * dy).sqrt();
                // poświata wokół słońca
                let glow = 0.35 * (-(d - r).max(0.0) / (r * 0.6)).exp();
                let c = if hgt <= hfr[x] {
                    SW_M | if hgt > hfr[x] - 1.0 { mnt } else { mf_fill }
                } else if hgt <= hb[x] {
                    SW_M | if hgt > hb[x] - 1.0 { mb_ridge } else { mb_fill }
                } else {
                    lerp(sky, glow_c, glow)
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
                    let col = cx.rng.pick(&[star, lerp(star, sun_b, 0.25), lerp(star, 0x8090ff, 0.25)]);
                    self.stars.push((i, cx.rng.range(0.5, 2.0), cx.rng.range(0.0, TAU), col));
                }
            }
        }
        // podłoga: tło, odbicie słońca, linie zbiegające się w punkcie zbiegu
        let d = (h - hz).max(1) as f32;
        self.hc = d * 1.6;
        for y in hz..h {
            let dy = (y - hz) as f32 + 0.5;
            let base = lerp(lerp(bg, grid, 0.12), lerp(bg, grid, 0.02), (dy / d).sqrt());
            for x in 0..w {
                let ax = ((x as f32 + 0.5 - scx).abs() / (r * 0.9)).min(1.0);
                let refl = 0.35 * (1.0 - ax).powf(1.5) * (1.0 - dy / d).max(0.0).powi(3);
                self.bg[y * w + x] = space(lerp(base, glow_c, quant(refl, 8)));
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
                // przy horyzoncie co druga / co czwarta linia (mniej bałaganu)
                let sp = gap * dy / d;
                if (sp < 3.0 && kk % 2 != 0) || (sp < 1.5 && kk % 4 != 0) {
                    continue;
                }
                let xa = scx + m * dy;
                let xb = scx + m * (dy + 1.0);
                let (lo, hi) = (xa.min(xb).round() as i32, (xa.max(xb).round() as i32 - 1).max(xa.min(xb).round() as i32));
                let br = 0.2 + 0.8 * quant((dy / d).powf(0.9), 6);
                for x in lo..=hi {
                    if x >= 0 && (x as usize) < w {
                        let i = y * w + x as usize;
                        self.bg[i] = Cell::new(ch, scale(grid, br * 0.95), self.bg[i].bg);
                    }
                }
            }
        }
        for x in 0..w {
            let i = hz * w + x;
            if hz < h {
                self.bg[i] = Cell::new('─', lerp(grid, 0xffffff, 0.06), self.bg[i].bg);
            }
        }
        g.cells.copy_from_slice(&self.bg);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (w, h) = (g.cols, g.rows);
        if self.bg.len() != w * h || self.pix.len() != w * 2 * self.hz || self.cov.len() != self.pix.len() {
            return;
        }
        let t = cx.t;
        // 1) słońce z pasami przesuwającymi się w dół
        let [_, scy, r] = self.sun;
        let [x0, x1, y0, y1] = self.sbox;
        let band = t * 0.035;
        for y in y0..y1 {
            // przerwy między pasami: zależą tylko od wiersza subpikseli
            let mut lit = [false; 2];
            for (k, l) in lit.iter_mut().enumerate() {
                let v = ((2 * y + k) as f32 + 0.5 - scy) / r;
                let gapw = if v < -0.3 { 0.0 } else { 0.12 + 0.45 * ((v + 0.3) / 0.65).min(1.0) };
                *l = fract(v / 0.16 - band) >= gapw;
            }
            for x in x0..x1 {
                let mut sub = [0u32; 2];
                let mut hit = false;
                for (k, s) in sub.iter_mut().enumerate() {
                    let o = (2 * y + k) * w + x;
                    let p = self.pix[o];
                    let c = self.cov[o];
                    *s = p & 0xFFFFFF;
                    if p & SW_M == 0 && c > 0 && lit[k] {
                        let sc = self.sunc[2 * y + k];
                        *s = if c >= 4 { sc } else { lerp(p, sc, c as f32 * 0.25) };
                        hit = true;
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
            let col = scale(self.col[3], quant(br, 8));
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

const LV_COLORS: [ColorSlot; 5] = [
    slot("edge", "Blob edges", 0x922634),
    slot("hot", "Blob interior", 0xbc4a2a),
    slot("core", "Core", 0xd48a34),
    slot("glow", "Glow", 0x1e0722),
    slot("bg", "Background", 0x0c0412),
];

#[derive(Default)]
struct Lava {
    pace: Pace,
    col: [u32; 5],
    blobs: Vec<[f32; 6]>, // x, promień, okres, faza, kołysanie, amplituda
    dx: Vec<f32>,
    dy: Vec<f32>,
    r2: Vec<f32>,
    pool_x: Vec<f32>, // "kałuża" lawy na dnie: siła na kolumnę
    pool_y: Vec<f32>, // i zanik w górę na wiersz
    acc: Vec<f32>,
    pal: Vec<Cell>,
}

pub fn lava_lamp() -> Box<dyn Effect> {
    Box::new(Lava { col: defaults(&LV_COLORS), ..Default::default() })
}

impl Effect for Lava {
    color_api!(LV_COLORS);

    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        self.pace = Pace::ready();
        let (w, h) = (g.cols, g.rows);
        let n = 7;
        self.blobs = (0..n)
            .map(|i| {
                [
                    (i as f32 + 0.5) / n as f32 + cx.rng.range(-0.04, 0.04),
                    cx.rng.range(0.055, 0.09),
                    cx.rng.range(30.0, 56.0),
                    cx.rng.range(0.0, TAU),
                    cx.rng.range(0.015, 0.04),
                    cx.rng.range(0.22, 0.4),
                ]
            })
            .collect();
        self.dx = vec![0.0; n * w];
        self.dy = vec![0.0; n * h];
        self.r2 = vec![0.0; n];
        self.pool_x = vec![0.0; w];
        self.pool_y = (0..h)
            .map(|y| {
                let up = (h - y) as f32 * ASPECT; // odległość od dna
                let k = 1.0 / (up + 1.0);
                k * k * k
            })
            .collect();
        self.acc = vec![0.0; w];
        let [edge, hot, core, glow, bg] = self.col;
        // g = √pole: 1 na brzegu plamy; poświata → brzeg → gorące wnętrze
        self.pal = (0..LV_P)
            .map(|i| {
                let f = (i as f32 + 0.5) / 10.0;
                if f < 0.55 {
                    space(lerp(bg, glow, quant(f / 0.55, 4)))
                } else if f < 0.8 {
                    Cell::new('·', lerp(glow, edge, 0.55), glow)
                } else if f < 1.0 {
                    Cell::new('░', scale(edge, 0.95), lerp(glow, edge, 0.04))
                } else if f < 1.4 {
                    Cell::new('▒', lerp(edge, hot, 0.45), lerp(glow, edge, 0.17))
                } else if f < 2.0 {
                    Cell::new('▓', hot, lerp(glow, hot, 0.3))
                } else if f < 2.7 {
                    Cell::new('▓', lerp(hot, core, 0.33), lerp(glow, hot, 0.5))
                } else if f < 3.4 {
                    Cell::new('▓', lerp(hot, core, 0.66), lerp(glow, hot, 0.65))
                } else {
                    Cell::new('▓', core, lerp(glow, hot, 0.8))
                }
            })
            .collect();
        clear(g, bg);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        if self.pace.due(cx.dt).is_none() {
            return;
        }
        let (w, h) = (g.cols, g.rows);
        let n = self.blobs.len();
        if self.dx.len() != n * w || self.dy.len() != n * h || self.pool_y.len() != h {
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
                // plamy lekko wydłużone w pionie
                let d = ((y as f32 + 0.5) * ASPECT - by) * 0.78;
                self.dy[j * h + y] = d * d + 0.5;
            }
        }
        // falujący poziom kałuży na dnie
        let pr = hv * 0.08;
        for x in 0..w {
            let p = pr * (1.0 + 0.35 * (x as f32 * 0.045 + t * 0.21).sin() + 0.2 * (x as f32 * 0.11 - t * 0.13).sin());
            self.pool_x[x] = p * p * p;
        }
        for y in 0..h {
            let py = self.pool_y[y];
            for (a, &p) in self.acc.iter_mut().zip(&self.pool_x) {
                *a = p * py;
            }
            for j in 0..n {
                let (dyj, r2) = (self.dy[j * h + y], self.r2[j]);
                let dx = &self.dx[j * w..(j + 1) * w];
                for (a, &d) in self.acc.iter_mut().zip(dx) {
                    // pole ~ (r/d)^4: plamy łączą się tylko blisko siebie
                    let q = r2 / (d + dyj);
                    *a += q * q;
                }
            }
            let row = &mut g.cells[y * w..(y + 1) * w];
            for (c, &f) in row.iter_mut().zip(&self.acc) {
                *c = self.pal[((f.sqrt() * 10.0) as usize).min(LV_P - 1)];
            }
        }
    }
}
