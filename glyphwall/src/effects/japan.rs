//! Tapety: Sakura i Japonia.
//!
//! Wspólny schemat: scenerię statyczną rysujemy raz w `init` (często
//! w "pikselach" pół komórki – znak ▀ z kolorem górnym i dolnym), a w `step`
//! przywracamy i rysujemy tylko to, co się rusza (`Stage`). Wszystkie kolory
//! są wyliczane ze slotów użytkownika (interpolacja między slotami i tłem).

use super::*;
use std::f32::consts::{PI, TAU};

pub fn sakura_tree() -> Box<dyn Effect> {
    Box::new(SakuraTree::new())
}

pub fn sakura_moon() -> Box<dyn Effect> {
    Box::new(SakuraMoon::new())
}

pub fn katana_flowers() -> Box<dyn Effect> {
    Box::new(Katana::new())
}

pub fn koi_pond() -> Box<dyn Effect> {
    Box::new(KoiPond::new())
}

pub fn bamboo() -> Box<dyn Effect> {
    Box::new(Bamboo::new())
}

pub fn lanterns() -> Box<dyn Effect> {
    Box::new(Lanterns::new())
}

pub fn torii_mist() -> Box<dyn Effect> {
    Box::new(ToriiMist::new())
}

pub fn paper_cranes() -> Box<dyn Effect> {
    Box::new(Cranes::new())
}

// ===========================================================================
// Narzędzia wspólne
// ===========================================================================

/// Pusta komórka w kolorze `c`.
#[inline]
fn sp(c: u32) -> Cell {
    Cell::new(' ', c, c)
}

/// Komórka z dwóch "pikseli": górna połowa `top`, dolna `bot`.
#[inline]
fn hb(top: u32, bot: u32) -> Cell {
    if top == bot {
        sp(top)
    } else {
        Cell::new('▀', top, bot)
    }
}

/// Kolory górnej i dolnej połowy komórki (dla zwykłych znaków – tło).
#[inline]
fn halves(c: Cell) -> (u32, u32) {
    match c.ch {
        '▀' => (c.fg, c.bg),
        '▄' => (c.bg, c.fg),
        '█' => (c.fg, c.fg),
        _ => (c.bg, c.bg),
    }
}

/// Kolor tła pod znakiem nakładanym na komórkę.
#[inline]
fn under(c: Cell) -> u32 {
    match c.ch {
        '▀' | '▄' => color::lerp(c.fg, c.bg, 0.5),
        '█' => c.fg,
        _ => c.bg,
    }
}

/// Dodaje światło `l` z siłą `a` (mieszanie addytywne – poświata nie szarzeje).
#[inline]
fn add(c: u32, l: u32, a: f32) -> u32 {
    let (r, g, b) = color::to_f(c);
    let (lr, lg, lb) = color::to_f(l);
    color::rgbf(r + lr * a, g + lg * a, b + lb * a)
}

/// Całą komórkę (znak i tło) przesuwa w stronę koloru `to`.
#[inline]
fn tint(c: Cell, to: u32, a: f32) -> Cell {
    Cell::new(c.ch, color::lerp(c.fg, to, a), color::lerp(c.bg, to, a))
}

#[inline]
fn sstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn lerpf(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Paleta N odcieni od `a` do `b`.
fn pal<const N: usize>(a: u32, b: u32) -> [u32; N] {
    let mut p = [0u32; N];
    for (i, c) in p.iter_mut().enumerate() {
        *c = color::lerp(a, b, i as f32 / (N - 1) as f32);
    }
    p
}

/// Indeks w palecie długości `n` dla wartości 0..1.
#[inline]
fn lvl(v: f32, n: usize) -> usize {
    ((v.clamp(0.0, 1.0) * (n - 1) as f32) + 0.5) as usize
}

/// Kopiuje kolory użytkownika do tablicy efektu.
fn copy_colors(dst: &mut [u32], src: &[u32]) {
    for (d, s) in dst.iter_mut().zip(src.iter()) {
        *d = *s;
    }
}

/// Domyślne kolory ze slotów.
fn defaults<const N: usize>(slots: &[ColorSlot]) -> [u32; N] {
    let mut c = [0u32; N];
    for (d, s) in c.iter_mut().zip(slots.iter()) {
        *d = s.default;
    }
    c
}

/// Losowy znak "wirującego" płatka zależny od fazy obrotu.
#[inline]
fn petal_ch(ph: f32, big: bool) -> char {
    let c = ph.sin().abs();
    if c > 0.75 {
        if big {
            '•'
        } else {
            '∙'
        }
    } else if c > 0.35 {
        '∙'
    } else if ph.cos() > 0.0 {
        '·'
    } else {
        ','
    }
}

/// Kształt kwiatu w punkcie (dx, dy) względem środka (piksele):
/// (pokrycie 0..1, r/promień, odległość od osi płatka 0..1).
/// `pointed` – płatki szpiczaste (lilia), inaczej okrągłe z wcięciem (wiśnia).
fn flower_shape(dx: f32, dy: f32, rad: f32, rot: f32, tilt: f32, n: f32, pointed: bool) -> (f32, f32, f32) {
    let dy = dy / tilt;
    let r = (dx * dx + dy * dy).sqrt();
    let th = dy.atan2(dx) - rot;
    let a = (th / (TAU / n) + 0.5).rem_euclid(1.0) - 0.5;
    let side = a.abs() * 2.0;
    let edge = if pointed {
        rad * (0.25 + 0.75 * (1.0 - side).powf(0.45))
    } else {
        rad * (0.42 + 0.58 * (1.0 - side * side).max(0.0).sqrt()) * (1.0 - 0.2 * (-(a * a) / 0.003).exp())
    };
    (sstep(edge + 0.6, edge - 0.6, r), r / rad, side)
}

// ---------------------------------------------------------------------------
// Scena: statyczne tło + ruchome elementy
// ---------------------------------------------------------------------------

/// Statyczne tło `base` i lista komórek narysowanych w poprzedniej klatce.
/// Na początku klatki przywracamy tylko je; renderer i tak rysuje tylko
/// komórki, które naprawdę się zmieniły.
struct Stage {
    cols: usize,
    rows: usize,
    base: Vec<Cell>,
    prev: Vec<u32>,
    cur: Vec<u32>,
    stamp: Vec<u32>,
    frame: u32,
}

impl Stage {
    fn new() -> Stage {
        Stage { cols: 0, rows: 0, base: Vec::new(), prev: Vec::new(), cur: Vec::new(), stamp: Vec::new(), frame: 1 }
    }

    fn reset(&mut self, cols: usize, rows: usize, fill: Cell) {
        let n = cols * rows;
        self.cols = cols;
        self.rows = rows;
        self.base = vec![fill; n];
        self.prev = Vec::with_capacity(n);
        self.cur = Vec::with_capacity(n);
        self.stamp = vec![0; n];
        self.frame = 1;
    }

    #[inline]
    fn idx(&self, x: i32, y: i32) -> Option<usize> {
        if x >= 0 && y >= 0 && (x as usize) < self.cols && (y as usize) < self.rows {
            Some(y as usize * self.cols + x as usize)
        } else {
            None
        }
    }

    /// Całe tło na ekran (koniec `init`).
    fn show(&mut self, g: &mut Grid) {
        g.cells.copy_from_slice(&self.base);
        self.prev.clear();
        self.cur.clear();
    }

    /// Początek klatki: przywraca komórki zajęte w poprzedniej.
    fn begin(&mut self, g: &mut Grid) {
        for &k in &self.prev {
            g.cells[k as usize] = self.base[k as usize];
        }
        self.frame = self.frame.wrapping_add(1).max(1);
        self.cur.clear();
    }

    fn end(&mut self) {
        std::mem::swap(&mut self.prev, &mut self.cur);
    }

    #[inline]
    fn touch(&mut self, k: usize) {
        if self.stamp[k] != self.frame {
            self.stamp[k] = self.frame;
            self.cur.push(k as u32);
        }
    }

    /// Znak na tle bieżącej komórki.
    #[inline]
    fn ch(&mut self, g: &mut Grid, x: i32, y: i32, ch: char, fg: u32) {
        if let Some(k) = self.idx(x, y) {
            self.touch(k);
            let bg = under(g.cells[k]);
            g.cells[k] = Cell::new(ch, fg, bg);
        }
    }

    /// Piksel pół komórki; `py` liczone w połówkach wierszy.
    #[inline]
    fn px(&mut self, g: &mut Grid, x: i32, py: i32, col: u32) {
        if let Some(k) = self.idx(x, py.div_euclid(2)) {
            self.touch(k);
            let (mut t, mut b) = halves(g.cells[k]);
            if py & 1 == 0 {
                t = col;
            } else {
                b = col;
            }
            g.cells[k] = hb(t, b);
        }
    }

    /// Bieżący kolor piksela (do przyciemniania / mieszania).
    #[inline]
    fn px_get(&self, g: &Grid, x: i32, py: i32) -> Option<u32> {
        let k = self.idx(x, py.div_euclid(2))?;
        let (t, b) = halves(g.cells[k]);
        Some(if py & 1 == 0 { t } else { b })
    }

    /// Poświata: dodaje światło do całej komórki (znak i tło).
    #[inline]
    fn glow(&mut self, g: &mut Grid, x: i32, y: i32, l: u32, a: f32) {
        if let Some(k) = self.idx(x, y) {
            self.touch(k);
            let c = g.cells[k];
            g.cells[k] = Cell::new(c.ch, add(c.fg, l, a), add(c.bg, l, a));
        }
    }

    /// Zmiana statycznego tła (np. migocząca gwiazda).
    #[inline]
    fn set_base(&mut self, g: &mut Grid, k: usize, c: Cell) {
        self.base[k] = c;
        if self.stamp[k] != self.frame {
            g.cells[k] = c;
        }
    }
}

/// Obraz w pikselach pół komórki (szer. = kolumny, wys. = 2 × wiersze).
struct Img {
    w: usize,
    h: usize,
    c: Vec<u32>,
}

impl Img {
    fn new(w: usize, h: usize, fill: u32) -> Img {
        Img { w, h, c: vec![fill; w * h] }
    }

    #[inline]
    fn ok(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h
    }

    #[inline]
    fn set(&mut self, x: i32, y: i32, c: u32) {
        if self.ok(x, y) {
            self.c[y as usize * self.w + x as usize] = c;
        }
    }

    /// Komórka (x, y) złożona z dwóch pikseli.
    #[inline]
    fn cell(&self, x: usize, y: usize) -> Cell {
        hb(self.c[2 * y * self.w + x], self.c[(2 * y + 1) * self.w + x])
    }
}

/// Szum wartości zawijany co `px`×`py` oczek.
fn pnoise(x: f32, y: f32, px: i32, py: i32, seed: i32) -> f32 {
    let (xi, yi) = (x.floor() as i32, y.floor() as i32);
    let (u, v) = (x - xi as f32, y - yi as f32);
    let (u, v) = (u * u * (3.0 - 2.0 * u), v * v * (3.0 - 2.0 * v));
    let (px, py) = (px.max(1), py.max(1));
    let h = |a: i32, b: i32| (hash2(a.rem_euclid(px).wrapping_add(seed.wrapping_mul(7919)), b.rem_euclid(py)) & 0xFFFF) as f32 / 65535.0;
    let a = h(xi, yi) + (h(xi + 1, yi) - h(xi, yi)) * u;
    let b = h(xi, yi + 1) + (h(xi + 1, yi + 1) - h(xi, yi + 1)) * u;
    a + (b - a) * v
}

/// Kafelkowana tekstura szumu (mgła, chmury, wiatr) – w `step` tylko odczyt.
struct Tex {
    w: usize,
    h: usize,
    v: Vec<f32>,
}

impl Tex {
    fn empty() -> Tex {
        Tex { w: 1, h: 1, v: vec![0.5] }
    }

    /// `nx`×`ny` oczek szumu na całą teksturę, `oct` oktaw; wynik rozciągnięty do 0..1.
    fn new(w: usize, h: usize, nx: i32, ny: i32, oct: u32, seed: i32) -> Tex {
        let mut v = vec![0.0f32; w * h];
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for y in 0..h {
            for x in 0..w {
                let (fx, fy) = (x as f32 / w as f32, y as f32 / h as f32);
                let (mut s, mut a, mut f) = (0.0, 0.5, 1i32);
                for o in 0..oct {
                    s += a * pnoise(fx * (nx * f) as f32, fy * (ny * f) as f32, nx * f, ny * f, seed + o as i32);
                    a *= 0.5;
                    f *= 2;
                }
                v[y * w + x] = s;
                lo = lo.min(s);
                hi = hi.max(s);
            }
        }
        let d = (hi - lo).max(1e-6);
        v.iter_mut().for_each(|s| *s = (*s - lo) / d);
        Tex { w, h, v }
    }

    /// Wartość dwuliniowa w punkcie (x, y) w pikselach tekstury (zawijane).
    #[inline]
    fn at(&self, x: f32, y: f32) -> f32 {
        let (w, h) = (self.w as i32, self.h as i32);
        let (xf, yf) = (x.floor(), y.floor());
        let (u, v) = (x - xf, y - yf);
        let x0 = (xf as i32).rem_euclid(w) as usize;
        let y0 = (yf as i32).rem_euclid(h) as usize;
        let x1 = (x0 + 1) % self.w;
        let y1 = (y0 + 1) % self.h;
        let a = self.v[y0 * self.w + x0];
        let b = self.v[y0 * self.w + x1];
        let c = self.v[y1 * self.w + x0];
        let d = self.v[y1 * self.w + x1];
        let ab = a + (b - a) * u;
        let cd = c + (d - c) * u;
        ab + (cd - ab) * v
    }
}

// ---------------------------------------------------------------------------
// Migoczące gwiazdy
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Star {
    k: u32,
    bg: u32,
    ph: f32,
    sp: f32,
    amp: f32,
    big: bool,
    lvl: u8,
}

/// Gwiazdy na statycznym tle; w klatce zmienia się tylko kilka komórek.
struct Stars {
    v: Vec<Star>,
    col: u32,
}

impl Stars {
    fn new() -> Stars {
        Stars { v: Vec::new(), col: 0xFFFFFF }
    }

    /// Losuje `n` gwiazd w komórkach, dla których `ok(x, y)` zwraca jasność (0 = brak).
    fn init(&mut self, st: &mut Stage, rng: &mut Rng, n: usize, col: u32, ok: impl Fn(usize, usize) -> f32) {
        self.v.clear();
        self.col = col;
        if st.cols == 0 || st.rows == 0 {
            return;
        }
        let mut tries = 0;
        while self.v.len() < n && tries < n * 20 {
            tries += 1;
            let (x, y) = (rng.below(st.cols), rng.below(st.rows));
            let a = ok(x, y);
            if a <= 0.0 || rng.f32() > a {
                continue;
            }
            let k = y * st.cols + x;
            let s = Star {
                k: k as u32,
                bg: under(st.base[k]),
                ph: rng.range(0.0, TAU),
                sp: rng.range(0.4, 1.6),
                amp: rng.range(0.25, 1.0) * a.min(1.0),
                big: rng.chance(0.06),
                lvl: 255,
            };
            st.base[k] = Self::cell(&s, self.col, 2);
            self.v.push(s);
        }
    }

    fn cell(s: &Star, col: u32, l: u8) -> Cell {
        let v = s.amp * (0.25 + 0.25 * l as f32);
        let ch = match (l, s.big) {
            (3, true) => '✦',
            (2..=3, true) => '+',
            (3, false) if s.amp > 0.8 => '•',
            (2..=3, false) if s.amp > 0.6 => '∙',
            _ => '·',
        };
        Cell::new(ch, color::lerp(s.bg, col, v), s.bg)
    }

    fn step(&mut self, st: &mut Stage, g: &mut Grid, t: f32) {
        for s in self.v.iter_mut() {
            let w = (t * s.sp + s.ph).sin() + 0.5 * (t * s.sp * 2.7 + s.ph * 1.3).sin();
            let l = ((w + 1.5) / 3.0 * 3.99).clamp(0.0, 3.0) as u8;
            if l != s.lvl {
                s.lvl = l;
                let c = Self::cell(s, self.col, l);
                st.set_base(g, s.k as usize, c);
            }
        }
    }
}

// ===========================================================================
// Drzewo sakury
// ===========================================================================

const ST_SLOTS: &[ColorSlot] = &[
    ColorSlot { id: "blossom", name: "Blossoms", default: 0xB8909F },
    ColorSlot { id: "wood", name: "Trunk & branches", default: 0x1A1619 },
    ColorSlot { id: "dusk", name: "Horizon haze", default: 0x17141D },
    ColorSlot { id: "ground", name: "Ground", default: 0x0B0A0D },
    ColorSlot { id: "bg", name: "Background", default: 0x040406 },
];

/// Komórka korony: gęstość kwiatów, światło, tło pod spodem.
#[derive(Clone, Copy)]
struct Crown {
    k: u32,
    l: f32,
    bg: u32,
    lvl: u8,
    acc: bool,
    h: u8,
}

#[derive(Clone, Copy, Default)]
struct Petal {
    x: f32,
    y: f32,
    vy: f32,
    ph: f32,
    spin: f32,
    z: f32,
    land: f32,
}

struct SakuraTree {
    col: [u32; 5],
    st: Stage,
    stars: Stars,
    crown: Vec<Crown>,
    clusters: Vec<(f32, f32, f32)>,
    petals: Vec<Petal>,
    pile: Vec<u8>,
    pile_n: u32,
    ground: usize,
    tex: Tex,
    bl: [u32; 16],
    bl_bg: [u32; 8],
    pile_c: [u32; 6],
    sky_top: u32,
}

impl SakuraTree {
    fn new() -> SakuraTree {
        SakuraTree {
            col: defaults(ST_SLOTS),
            st: Stage::new(),
            stars: Stars::new(),
            crown: Vec::new(),
            clusters: Vec::new(),
            petals: Vec::new(),
            pile: Vec::new(),
            pile_n: 0,
            ground: 0,
            tex: Tex::empty(),
            bl: [0; 16],
            bl_bg: [0; 8],
            pile_c: [0; 6],
            sky_top: 0,
        }
    }

    /// Kolor nieba w wierszu pikseli `py` (0 = góra).
    fn sky(&self, py: f32, hp: f32) -> u32 {
        let [_, _, dusk, _, bg] = self.col;
        let t = (py / hp).clamp(0.0, 1.0);
        gradient(&[(0.0, bg), (0.55, color::lerp(bg, dusk, 0.25)), (1.0, dusk)], t * t)
    }

    fn spawn(&mut self, p: &mut Petal, rng: &mut Rng, fresh: bool) {
        let cols = self.st.cols as f32;
        let gy = self.ground as f32;
        if !self.clusters.is_empty() && rng.chance(0.82) {
            let (cx, cy, r) = self.clusters[rng.below(self.clusters.len())];
            let a = rng.range(0.0, TAU);
            let d = r * rng.f32().sqrt() * 0.8;
            p.x = cx + a.cos() * d;
            p.y = (cy + a.sin() * d) * 0.5;
        } else {
            // płatki przywiane z daleka (zza lewej krawędzi)
            p.x = rng.range(-6.0, -1.0);
            p.y = rng.range(0.0, gy * 0.8);
        }
        if fresh {
            // start w losowym miejscu trasy
            p.x += rng.range(0.0, cols * 0.4);
            p.y += rng.range(0.0, (gy - p.y).max(0.0));
        }
        p.z = rng.f32();
        p.vy = rng.range(0.9, 1.7) * (0.7 + 0.5 * p.z);
        p.ph = rng.range(0.0, TAU);
        p.spin = rng.range(1.2, 3.4) * if rng.chance(0.5) { 1.0 } else { -1.0 };
        let gr = (self.st.rows - self.ground).max(1) as f32;
        p.land = gy + rng.f32().powf(1.6) * gr;
    }

    /// Kropka płatków na ziemi (poziom 0..5).
    fn pile_cell(&self, k: usize, n: u8) -> Cell {
        let bg = self.st.base[k].bg;
        const CH: [char; 6] = [' ', '.', '·', '∙', '•', '●'];
        if n == 0 {
            return Cell::new(' ', bg, bg);
        }
        Cell::new(CH[n as usize], self.pile_c[n as usize], bg)
    }
}

impl Effect for SakuraTree {
    fn colors(&self) -> &'static [ColorSlot] {
        ST_SLOTS
    }

    fn set_colors(&mut self, c: &[u32]) {
        copy_colors(&mut self.col, c);
    }

    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (cols, rows) = (g.cols, g.rows);
        let [blossom, wood, dusk, groundc, bg] = self.col;
        let (w, hp) = (cols, rows * 2);
        let (wf, hpf) = (w as f32, hp as f32);
        self.ground = (rows as f32 * 0.86).round().clamp(1.0, rows as f32 - 1.0) as usize;
        let gy = self.ground * 2;
        self.st.reset(cols, rows, sp(bg));
        self.tex = Tex::new(128, 64, 8, 4, 3, 77);

        // Palety
        let deep = color::lerp(bg, blossom, 0.42);
        self.bl = pal(color::lerp(bg, blossom, 0.28), color::lerp(blossom, 0xFFFFFF, 0.12));
        self.bl_bg = pal(color::lerp(bg, deep, 0.1), color::lerp(bg, deep, 0.55));
        for i in 0..6 {
            self.pile_c[i] = color::lerp(groundc, blossom, 0.12 + 0.08 * i as f32);
        }
        self.sky_top = bg;

        // 1. Niebo i wzgórza (piksele)
        let mut img = Img::new(w, hp, bg);
        for y in 0..gy.min(hp) {
            let c = self.sky(y as f32, gy as f32);
            for x in 0..w {
                img.c[y * w + x] = c;
            }
        }
        let far = color::lerp(dusk, bg, 0.35);
        let near = color::lerp(dusk, bg, 0.75);
        for x in 0..w {
            let fx = x as f32;
            let h1 = (0.06 + 0.10 * fbm(fx * 0.012, 3.1, 3, 11)) * hpf;
            let h2 = (0.03 + 0.07 * fbm(fx * 0.02, 7.7, 3, 12)) * hpf;
            for y in 0..gy {
                let yf = (gy - y) as f32;
                if yf < h2 {
                    img.c[y * w + x] = near;
                } else if yf < h1 {
                    img.c[y * w + x] = far;
                }
            }
        }
        // Ziemia
        for y in gy..hp {
            let t = (y - gy) as f32 / (hp - gy).max(1) as f32;
            let c = color::lerp(groundc, bg, t * 0.6);
            for x in 0..w {
                img.c[y * w + x] = c;
            }
        }

        // 2. Drzewo: gałęzie rysowane "dyskami" w buforze cieniowania
        let mut shade = vec![-1.0f32; w * hp];
        let mut front = vec![false; w * hp];
        self.clusters.clear();
        let mut rng = Rng::new(3);
        let s = (wf * 0.9).min(hpf * 1.55);
        let x0 = wf * 0.57;
        let top = hpf * 0.07;
        let avail = gy as f32 - top;
        let trunk_len = avail * 0.30;
        let trunk_th = (s * 0.06).max(1.5);
        let maxd = 7u32;
        let mut stack: Vec<(f32, f32, f32, f32, f32, u32)> = vec![(x0, gy as f32 + 1.0, -PI / 2.0 + 0.04, trunk_len, trunk_th, 0)];
        let stamp = |shade: &mut Vec<f32>, front: &mut Vec<bool>, x: f32, y: f32, r: f32, fr: bool| {
            let r = r.max(0.45);
            let (x0, x1) = ((x - r).floor() as i32, (x + r).ceil() as i32);
            let (y0, y1) = ((y - r).floor() as i32, (y + r).ceil() as i32);
            for py in y0..=y1 {
                for px in x0..=x1 {
                    if px < 0 || py < 0 || px as usize >= w || py as usize >= hp {
                        continue;
                    }
                    let (dx, dy) = (px as f32 + 0.5 - x, py as f32 + 0.5 - y);
                    let d2 = dx * dx + dy * dy;
                    if d2 > r * r {
                        continue;
                    }
                    let k = py as usize * w + px as usize;
                    // światło z lewej-góry + faktura kory
                    let n = (-dx * 0.75 - dy * 0.35) / r;
                    let bark = noise2(px as f32 * 0.9, py as f32 * 0.22, 5) - 0.5;
                    shade[k] = (0.42 + 0.45 * n + 0.35 * bark).clamp(0.0, 1.0);
                    front[k] = fr;
                }
            }
        };
        while let Some((mut x, mut y, mut a, len, th, d)) = stack.pop() {
            let step = 0.6;
            let n = (len / step).ceil().max(1.0) as usize;
            let curv = if d == 0 { 0.0 } else { rng.range(-0.35, 0.35) / len.max(4.0) };
            let fr = d <= 2 && rng.chance(0.5);
            let wob = rng.range(0.0, 100.0);
            for i in 0..n {
                let t = i as f32 / n as f32;
                let r = th * (1.0 - 0.3 * t) * 0.5;
                // korzenie: poszerzenie pnia przy ziemi
                let flare = if d == 0 { 1.0 + 0.35 * (1.0 - t * 8.0).max(0.0) } else { 1.0 };
                stamp(&mut shade, &mut front, x, y, r * flare, fr);
                // gałęzie wyginają się na boki (kształt parasola), a przy górze ekranu poziomo
                if d >= 1 {
                    let target = if a.cos() >= 0.0 { -0.25 } else { -PI + 0.25 };
                    let k = 0.010 * d as f32 + if y < top * 2.0 { 0.06 } else { 0.0 };
                    a += (target - a) * k;
                }
                a += curv * step + (noise2(wob + i as f32 * 0.08, 0.5, 9) - 0.5) * 0.06;
                x += a.cos() * step;
                y += a.sin() * step;
            }
            let tip_r = s * rng.range(0.035, 0.055);
            if d >= 3 {
                // grona wzdłuż gałęzi
                for f in [0.3f32, 0.65] {
                    if rng.chance(0.55) {
                        let (ox, oy) = (rng.range(-1.0, 1.0) * tip_r * 0.5, rng.range(-1.0, 0.3) * tip_r * 0.5);
                        self.clusters.push((x - a.cos() * len * f + ox, y - a.sin() * len * f + oy, tip_r * rng.range(0.6, 0.9)));
                    }
                }
            }
            if d < maxd && th > 1.1 {
                let k = if d == 0 { 3 } else if rng.chance(0.3) { 3 } else { 2 };
                for j in 0..k {
                    let spread = if d == 0 { 0.8 } else { rng.range(0.35, 0.7) };
                    let base = if k == 2 { if j == 0 { -spread } else { spread } } else { (j as f32 - 1.0) * spread };
                    let da = base + rng.range(-0.1, 0.1);
                    let lf = if d == 0 { rng.range(0.75, 0.9) } else { rng.range(0.64, 0.78) };
                    let tf = if d == 0 { 0.6 } else { rng.range(0.6, 0.72) };
                    stack.push((x, y, a + da, len * lf, th * tf, d + 1));
                }
            } else {
                self.clusters.push((x, y, tip_r));
            }
        }

        // korzenie przy ziemi
        for (side, len) in [(-1.0f32, 1.5f32), (1.0, 1.2), (-0.4, 0.8)] {
            let n = (trunk_th * len / 0.5).ceil() as usize;
            for i in 0..n {
                let t = i as f32 / n as f32;
                let (x, y) = (x0 + side * i as f32 * 0.5, gy as f32 + 0.5 + t * 2.0);
                stamp(&mut shade, &mut front, x, y, trunk_th * 0.42 * (1.0 - t), false);
            }
        }

        // 3. Korona: grona to kule (z-bufor) oświetlone z lewej-góry; dół korony w cieniu
        let mut dens = vec![0.0f32; w * hp];
        let mut lit = vec![0.0f32; w * hp];
        let mut zb = vec![f32::MIN; w * hp];
        let (mut cy_min, mut cy_max) = (f32::MAX, f32::MIN);
        for &(_, cy0, _) in &self.clusters {
            cy_min = cy_min.min(cy0);
            cy_max = cy_max.max(cy0);
        }
        let (lx, ly, lz) = (-0.45f32, -0.7f32, 0.55f32);
        for (ci, &(cx0, cy0, r)) in self.clusters.iter().enumerate() {
            let zc = (hash2(ci as i32, 31) % 1000) as f32 / 1000.0 * r * 0.8;
            let rr = r * 1.3;
            for py in ((cy0 - rr).floor() as i32).max(0)..=((cy0 + rr).ceil() as i32).min(hp as i32 - 1) {
                for px in ((cx0 - rr).floor() as i32).max(0)..=((cx0 + rr).ceil() as i32).min(w as i32 - 1) {
                    let (dx, dy) = (px as f32 + 0.5 - cx0, py as f32 + 0.5 - cy0);
                    let dd = (dx * dx + dy * dy).sqrt() / r;
                    let e = 1.0 + 0.5 * (noise2(px as f32 * 0.3, py as f32 * 0.3, 21) - 0.5);
                    if dd >= e {
                        continue;
                    }
                    let nz = (1.0 - (dd / e).powi(2)).max(0.0).sqrt();
                    let h = nz * r + zc;
                    let k = py as usize * w + px as usize;
                    let a = 1.0 - sstep(e * 0.82, e, dd);
                    if h > zb[k] {
                        zb[k] = h;
                        let (nx, ny) = (dx / (r * e), dy / (r * e));
                        let l = (nx * lx + ny * ly + nz * lz).max(0.0);
                        let gv = 1.0 - 0.5 * ((py as f32 - cy_min) / (cy_max - cy_min).max(1.0)).clamp(0.0, 1.0);
                        lit[k] = (0.15 + 0.85 * l) * gv;
                    }
                    dens[k] = dens[k].max(a);
                }
            }
        }

        // 4. Złożenie: drewno i korona w pikselach
        let wd = color::lerp(bg, wood, 0.6);
        let wl = color::lerp(wood, blossom, 0.13);
        for k in 0..w * hp {
            if shade[k] >= 0.0 {
                img.c[k] = color::lerp(wd, wl, quant(shade[k], 8));
            }
        }
        let mut inside = vec![false; w * hp];
        for k in 0..w * hp {
            let a = sstep(0.12, 0.55, dens[k]);
            if a <= 0.0 || (shade[k] >= 0.0 && front[k] && dens[k] < 0.9) {
                continue;
            }
            let c = self.crown_col(quant(lit[k], 12));
            img.c[k] = color::lerp(img.c[k], c, a);
            inside[k] = a >= 0.99;
        }
        for y in 0..rows {
            for x in 0..cols {
                self.st.base[y * cols + x] = img.cell(x, y);
            }
        }
        // Wnętrze korony: komórki z kwiatkami (półton), migoczące na wietrze
        self.crown.clear();
        for y in 0..rows.min(self.ground) {
            for x in 0..cols {
                let (k0, k1) = (2 * y * w + x, (2 * y + 1) * w + x);
                if !(inside[k0] && inside[k1]) {
                    continue;
                }
                let l = (lit[k0] + lit[k1]) * 0.5;
                let k = y * cols + x;
                let h = hash2(x as i32, y as i32 + 999);
                let bgc = color::lerp(img.c[k0], img.c[k1], 0.5);
                self.crown.push(Crown { k: k as u32, l, bg: bgc, lvl: 255, acc: h % 41 == 0, h: (h >> 8) as u8 });
            }
        }

        // 5. Trawa
        for x in 0..cols {
            let h = hash2(x as i32, 4242);
            if h % 5 == 0 {
                let y = self.ground as i32 + (h >> 8) as i32 % 2;
                if let Some(k) = self.st.idx(x as i32, y) {
                    let bgc = self.st.base[k].bg;
                    let ch = ['\'', '"', ',', '`'][(h >> 12) as usize % 4];
                    self.st.base[k] = Cell::new(ch, color::lerp(bgc, dusk, 0.35), bgc);
                }
            }
        }

        // 6. Płatki na ziemi (początkowo pod drzewem)
        let gr = rows - self.ground;
        self.pile = vec![0; cols * gr];
        self.pile_n = 0;
        let spread = wf * 0.28;
        for _ in 0..(cols * gr / 4) {
            let x = (x0 + (cx.rng.f32() + cx.rng.f32() + cx.rng.f32() - 1.5) * spread).round() as i32;
            let y = cx.rng.below(gr);
            if x >= 0 && (x as usize) < cols {
                let i = y * cols + x as usize;
                if self.pile[i] < 5 {
                    self.pile[i] += 1;
                    self.pile_n += 1;
                }
            }
        }
        for i in 0..self.pile.len() {
            if self.pile[i] > 0 {
                let k = (self.ground + i / cols) * cols + i % cols;
                self.st.base[k] = self.pile_cell(k, self.pile[i]);
            }
        }

        // 7. Gwiazdy (tylko w czystym niebie: bez drzewa, korony i wzgórz)
        let mut free = vec![false; cols * rows];
        for y in 0..self.ground {
            for x in 0..cols {
                let (k0, k1) = (2 * y * w + x, (2 * y + 1) * w + x);
                free[y * cols + x] = img.c[k0] == self.sky(2.0 * y as f32, gy as f32) && img.c[k1] == self.sky(2.0 * y as f32 + 1.0, gy as f32);
            }
        }
        for c in &self.crown {
            free[c.k as usize] = false;
        }
        let groundr = self.ground;
        let n = (cols * rows / 70).max(3);
        let starc = color::lerp(dusk, 0xFFFFFF, 0.55);
        self.stars.init(&mut self.st, &mut cx.rng, n, starc, |x, y| {
            if !free[y * cols + x] {
                return 0.0;
            }
            1.0 - (y as f32 / groundr as f32).powf(1.2)
        });

        // 8. Płatki w powietrzu
        let np = ((cols * rows) as f32 / 190.0).clamp(4.0, 200.0) as usize;
        self.petals = vec![Petal::default(); np];
        let mut ps = std::mem::take(&mut self.petals);
        for p in ps.iter_mut() {
            self.spawn(p, &mut cx.rng, true);
        }
        self.petals = ps;

        self.st.show(g);
        // pierwszy rysunek korony
        self.draw_crown(g, cx.t, true);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        if g.cols != self.st.cols || g.rows != self.st.rows {
            self.init(g, cx);
            return;
        }
        let (t, dt) = (cx.t, cx.dt);
        self.st.begin(g);
        self.stars.step(&mut self.st, g, t);
        self.draw_crown(g, t, false);

        // Płatki na ziemi powoli znikają (wiatr je rozwiewa)
        let cols = self.st.cols;
        let mut ev = self.pile_n as f32 * 0.012 * dt;
        while ev > 0.0 && !self.pile.is_empty() {
            if ev < 1.0 && !cx.rng.chance(ev) {
                break;
            }
            ev -= 1.0;
            for _ in 0..12 {
                let i = cx.rng.below(self.pile.len());
                if self.pile[i] > 0 {
                    self.pile[i] -= 1;
                    self.pile_n -= 1;
                    let k = (self.ground + i / cols) * cols + i % cols;
                    let c = self.pile_cell(k, self.pile[i]);
                    self.st.set_base(g, k, c);
                    break;
                }
            }
        }

        // Płatki w powietrzu
        let wind = 1.7 + 1.2 * (t * 0.11).sin() + 2.2 * (noise2(t * 0.22, 0.5, 3) - 0.4);
        let mut ps = std::mem::take(&mut self.petals);
        let [blossom, _, _, _, _] = self.col;
        for p in ps.iter_mut() {
            p.ph += p.spin * dt;
            p.x += (wind * (0.55 + 0.7 * p.z) + p.ph.sin() * 0.9) * dt;
            p.y += (p.vy + p.ph.cos() * 0.35) * dt;
            if p.y >= p.land {
                let (x, y) = (p.x.round() as i32, p.land as i32);
                if x >= 0 && (x as usize) < cols && y >= self.ground as i32 && (y as usize) < self.st.rows {
                    let i = (y as usize - self.ground) * cols + x as usize;
                    if self.pile[i] < 5 {
                        self.pile[i] += 1;
                        self.pile_n += 1;
                        let k = y as usize * cols + x as usize;
                        let c = self.pile_cell(k, self.pile[i]);
                        self.st.set_base(g, k, c);
                    }
                }
                self.spawn(p, &mut cx.rng, false);
                continue;
            }
            if p.x > cols as f32 + 2.0 || p.x < -8.0 {
                self.spawn(p, &mut cx.rng, false);
                continue;
            }
            let ch = petal_ch(p.ph, p.z > 0.4);
            let fg = color::lerp(color::lerp(self.sky_top, blossom, 0.35), blossom, quant(p.z, 4));
            self.st.ch(g, p.x.round() as i32, p.y.round() as i32, ch, fg);
        }
        self.petals = ps;
        self.st.end();
    }
}

impl SakuraTree {
    /// Kolor korony dla oświetlenia 0..1.
    fn crown_col(&self, l: f32) -> u32 {
        let [blossom, _, dusk, _, bg] = self.col;
        let sh = color::lerp(color::lerp(bg, dusk, 0.5), blossom, 0.05);
        gradient(&[(0.0, sh), (0.5, color::lerp(bg, blossom, 0.2)), (0.85, color::lerp(bg, blossom, 0.42)), (1.0, color::lerp(bg, blossom, 0.6))], l)
    }

    /// Kwiatki we wnętrzu korony z wolną falą światła (wiatr w gałęziach).
    fn draw_crown(&mut self, g: &mut Grid, t: f32, all: bool) {
        let cols = self.st.cols;
        for i in 0..self.crown.len() {
            let c = self.crown[i];
            let (x, y) = ((c.k as usize % cols) as f32, (c.k as usize / cols) as f32);
            let wv = self.tex.at(x * 0.45 - t * 2.2, y * 0.7 + t * 0.15);
            let v = (c.l * (0.75 + 0.5 * wv) + (c.h as f32 / 255.0 - 0.5) * 0.2).clamp(0.0, 1.0);
            let l = (v * 8.0).round() as u8;
            if l == c.lvl && !all {
                continue;
            }
            self.crown[i].lvl = l;
            let v = l as f32 / 8.0;
            // raster pod kątem 45° (szachownica komórek)
            let odd = (x as usize + y as usize) % 2 == 1;
            let ch = if c.acc && v > 0.55 {
                '✿'
            } else if odd {
                if v > 0.75 {
                    '·'
                } else {
                    ' '
                }
            } else if v < 0.12 {
                ' '
            } else if v < 0.3 {
                '·'
            } else if v < 0.48 {
                '∙'
            } else if v < 0.68 {
                '•'
            } else {
                '●'
            };
            let fg = self.bl[lvl(v * 0.85 + 0.15, 16)];
            self.st.set_base(g, c.k as usize, Cell::new(ch, fg, c.bg));
        }
    }
}

// ===========================================================================
// Sakura w pełni księżyca
// ===========================================================================

const SM_SLOTS: &[ColorSlot] = &[
    ColorSlot { id: "moon", name: "Moon", default: 0xDCD6C6 },
    ColorSlot { id: "blossom", name: "Blossoms", default: 0xB78F9D },
    ColorSlot { id: "branch", name: "Branch", default: 0x151116 },
    ColorSlot { id: "cloud", name: "Clouds", default: 0x23252E },
    ColorSlot { id: "sky", name: "Sky", default: 0x0A0C14 },
    ColorSlot { id: "bg", name: "Background", default: 0x030305 },
];

/// Brak koloru (piksel przezroczysty).
const NONE: u32 = u32::MAX;

/// Komórka w pasie chmur.
#[derive(Clone, Copy)]
struct CloudCell {
    k: u32,
    x: f32,
    y: f32,
    band: f32,
    sp: f32,
    lvl: u8,
}

struct SakuraMoon {
    col: [u32; 6],
    tick: u32,
    st: Stage,
    stars: Stars,
    /// Tło bez chmur (księżyc, niebo, gwiazdy).
    back: Vec<Cell>,
    /// Kolor chmury nad komórką (podświetlonej przez księżyc).
    ctint: Vec<u32>,
    /// Pierwszy plan w pikselach (gałąź, kwiaty); `NONE` = przezroczysty.
    front: Vec<u32>,
    clouds: Vec<CloudCell>,
    tex: Tex,
    flowers: Vec<(f32, f32)>,
    petals: Vec<Petal>,
}

impl SakuraMoon {
    fn new() -> SakuraMoon {
        SakuraMoon {
            col: defaults(SM_SLOTS),
            tick: 0,
            st: Stage::new(),
            stars: Stars::new(),
            back: Vec::new(),
            ctint: Vec::new(),
            front: Vec::new(),
            clouds: Vec::new(),
            tex: Tex::empty(),
            flowers: Vec::new(),
            petals: Vec::new(),
        }
    }

    /// Komórka tła przykryta chmurą o gęstości `lvl` (0..8) + pierwszy plan.
    fn compose(&self, k: usize, lvl: u8) -> Cell {
        let b = self.back[k];
        let d = lvl as f32 / 8.0 * 0.92;
        let mut c = if d > 0.0 { tint(b, self.ctint[k], d) } else { b };
        if d > 0.45 && c.ch != '▀' {
            c = sp(c.bg);
        }
        let cols = self.st.cols;
        let (x, y) = (k % cols, k / cols);
        let (ft, fb) = (self.front[2 * y * cols + x], self.front[(2 * y + 1) * cols + x]);
        if ft == NONE && fb == NONE {
            return c;
        }
        let (bt, bb) = halves(c);
        hb(if ft == NONE { bt } else { ft }, if fb == NONE { bb } else { fb })
    }

    fn spawn(&self, p: &mut Petal, rng: &mut Rng, fresh: bool) {
        let (w, h) = (self.st.cols as f32, self.st.rows as f32);
        if !self.flowers.is_empty() && rng.chance(0.75) {
            let (fx, fy) = self.flowers[rng.below(self.flowers.len())];
            p.x = fx;
            p.y = fy * 0.5;
        } else {
            p.x = rng.range(-8.0, w * 0.3);
            p.y = -1.0;
        }
        if fresh {
            p.x += rng.range(0.0, w * 0.5);
            p.y += rng.range(0.0, h);
        }
        p.z = rng.f32();
        p.vy = rng.range(0.5, 1.1) * (0.6 + 0.6 * p.z);
        p.ph = rng.range(0.0, TAU);
        p.spin = rng.range(1.0, 3.0) * if rng.chance(0.5) { 1.0 } else { -1.0 };
        p.land = h + 1.0;
    }

    /// Chmury płyną w prawo; przerysowujemy tylko komórki, w których zmieniła się gęstość.
    fn step_clouds(&mut self, g: &mut Grid, t: f32, all: bool) {
        self.tick = self.tick.wrapping_add(1);
        let par = self.tick & 1;
        for i in 0..self.clouds.len() {
            let c = self.clouds[i];
            // co klatkę połowa wierszy (chmury płyną wolno)
            if !all && (c.y as u32 & 1) != par {
                continue;
            }
            let v = self.tex.at(c.x * 0.55 - t * c.sp * 0.55, c.y * 1.1);
            let d = sstep(0.42, 0.8, v) * c.band;
            let l = (d * 8.0).round() as u8;
            if l == c.lvl && !all {
                continue;
            }
            self.clouds[i].lvl = l;
            let cell = self.compose(c.k as usize, l);
            self.st.set_base(g, c.k as usize, cell);
        }
    }
}

impl Effect for SakuraMoon {
    fn colors(&self) -> &'static [ColorSlot] {
        SM_SLOTS
    }

    fn set_colors(&mut self, c: &[u32]) {
        copy_colors(&mut self.col, c);
    }

    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (cols, rows) = (g.cols, g.rows);
        let [moon, blossom, branch, cloud, sky, bg] = self.col;
        let (w, hp) = (cols, rows * 2);
        let (wf, hpf) = (w as f32, hp as f32);
        self.st.reset(cols, rows, sp(bg));
        self.tex = Tex::new(256, 48, 12, 3, 4, 41);

        // Księżyc: środek i promień w pikselach (piksel ≈ kwadrat)
        let (mx, my) = (wf * 0.64, hpf * 0.45);
        let rad = (hpf * 0.35).min(wf * 0.25).max(2.0);
        let mut rng = Rng::new(0x300D);
        let craters: Vec<(f32, f32, f32)> = (0..16)
            .map(|_| {
                let a = rng.range(0.0, TAU);
                let d = rng.f32().sqrt() * 0.85;
                (a.cos() * d, a.sin() * d, rng.range(0.035, 0.11))
            })
            .collect();
        // jasność tarczy w punkcie (u, v) – v w dół; < 0 poza tarczą
        let tone = |u: f32, v: f32| -> f32 {
            let r2 = u * u + v * v;
            if r2 >= 1.0 {
                return -1.0;
            }
            let z = (1.0 - r2).sqrt();
            let mut b = 0.5 + 0.5 * z.powf(0.55);
            let m = fbm(u * 1.7 + 3.2, v * 1.7 + 1.1, 4, 5);
            b *= 1.0 - 0.36 * sstep(0.5, 0.66, m);
            for &(cu, cv, cr) in &craters {
                let (du, dv) = (u - cu, v - cv);
                let d = (du * du + dv * dv).sqrt() / cr;
                if d < 1.25 {
                    if d < 0.85 {
                        b *= 0.86;
                    } else {
                        // brzeg krateru: jasny od lewej-góry, ciemny po drugiej stronie
                        let s = (-du * 0.7 - dv * 0.7) / (cr * d).max(1e-4);
                        b *= 1.0 + 0.12 * s;
                    }
                }
            }
            (b + (noise2(u * 40.0, v * 40.0, 3) - 0.5) * 0.06).clamp(0.0, 1.0)
        };
        let skyc = |px: f32, py: f32| -> u32 {
            // prawie czarne niebo, lekko jaśniejsze tylko wokół księżyca (winieta)
            let d = ((px - mx).powi(2) + (py - my).powi(2)).sqrt() / (wf.max(hpf));
            color::lerp(sky, bg, sstep(0.15, 0.75, d))
        };
        let glow = |px: f32, py: f32| -> f32 {
            let r = ((px - mx).powi(2) + (py - my).powi(2)).sqrt() / rad;
            if r < 1.0 {
                1.0
            } else {
                0.13 * (-(r - 1.0) * 4.5).exp()
            }
        };
        // tarcza: przygaszone tło + jasne kropki półtonu
        let body: [u32; 16] = pal(color::lerp(sky, moon, 0.04), color::lerp(sky, moon, 0.2));
        let dots: [u32; 16] = pal(color::lerp(sky, moon, 0.3), moon);
        let back_px = |px: f32, py: f32| -> u32 {
            let (u, v) = ((px - mx) / rad, (py - my) / rad);
            let b = tone(u, v);
            if b >= 0.0 {
                return body[lvl(b, 16)];
            }
            color::lerp(skyc(px, py), moon, glow(px, py))
        };
        self.back = vec![sp(bg); cols * rows];
        self.ctint = vec![cloud; cols * rows];
        for y in 0..rows {
            for x in 0..cols {
                let k = y * cols + x;
                let (pxc, py0, py1) = (x as f32 + 0.5, 2.0 * y as f32 + 0.5, 2.0 * y as f32 + 1.5);
                let (u0, v0) = ((pxc - mx) / rad, (py0 - my) / rad);
                let (u1, v1) = ((pxc - mx) / rad, (py1 - my) / rad);
                let in0 = u0 * u0 + v0 * v0 < 1.0;
                let in1 = u1 * u1 + v1 * v1 < 1.0;
                let cell = if in0 && in1 {
                    // wnętrze tarczy: półton – im jaśniej, tym większa kropka
                    let (u, v) = ((pxc - mx) / rad, (2.0 * y as f32 + 1.0 - my) / rad);
                    let b = tone(u, v).max(0.0);
                    let bgc = body[lvl(b, 16)];
                    // raster pod kątem 45° (szachownica komórek), jak w druku
                    let ch = if (x + y) % 2 == 1 {
                        if b > 0.9 {
                            '·'
                        } else {
                            ' '
                        }
                    } else if b > 0.8 {
                        '●'
                    } else if b > 0.64 {
                        '•'
                    } else if b > 0.48 {
                        '∙'
                    } else if b > 0.3 {
                        '·'
                    } else {
                        ' '
                    };
                    Cell::new(ch, dots[lvl(b * b, 16)], bgc)
                } else {
                    hb(back_px(pxc, py0), back_px(pxc, py1))
                };
                self.back[k] = cell;
                let gl = glow(pxc, 2.0 * y as f32 + 1.0).min(1.0);
                self.ctint[k] = color::lerp(color::lerp(bg, cloud, 0.85), color::lerp(cloud, moon, 0.22), gl.powf(0.6));
            }
        }

        // Gałąź i kwiaty (pierwszy plan, piksele)
        self.front = vec![NONE; w * hp];
        self.flowers.clear();
        let mut wood = vec![-1.0f32; w * hp];
        let s = rad / 50.0;
        let mut stack: Vec<(f32, f32, f32, f32, f32, u32)> = vec![
            (-3.0, hpf * 0.3, 0.1, wf * 0.66, (9.0 * s).max(1.4), 0),
            (wf * 0.27, -3.0, 1.15, hpf * 0.34, (4.5 * s).max(1.0), 1),
        ];
        let mut tips: Vec<(f32, f32, f32)> = Vec::new();
        while let Some((mut x, mut y, mut a, len, th, d)) = stack.pop() {
            let step = 0.5;
            let n = (len / step).ceil().max(1.0) as usize;
            let every = ((len / step) / rng.range(3.5, 5.5)).max(3.0) as usize;
            let mut side = if rng.chance(0.5) { 1.0 } else { -1.0 };
            for i in 0..n {
                let t = i as f32 / n as f32;
                let r = (th * (1.0 - 0.55 * t) * 0.5).max(0.45);
                let (x0, x1) = ((x - r).floor() as i32, (x + r).ceil() as i32);
                let (y0, y1) = ((y - r).floor() as i32, (y + r).ceil() as i32);
                // kierunek do księżyca – poświata na krawędzi
                let (lx, ly) = (mx - x, my - y);
                let ll = (lx * lx + ly * ly).sqrt().max(1e-3);
                for py in y0..=y1 {
                    for px in x0..=x1 {
                        if px < 0 || py < 0 || px as usize >= w || py as usize >= hp {
                            continue;
                        }
                        let (dx, dy) = (px as f32 + 0.5 - x, py as f32 + 0.5 - y);
                        if dx * dx + dy * dy > r * r {
                            continue;
                        }
                        let rim = ((dx * lx + dy * ly) / (r * ll)).max(0.0).powi(3);
                        wood[py as usize * w + px as usize] = rim;
                    }
                }
                if d < 3 && i > n / 6 && i % every == 0 && i + 4 < n {
                    // pęd boczny; gałąź łamie się lekko w drugą stronę (zygzak wiśni)
                    let da = side * rng.range(0.45, 0.95);
                    stack.push((x, y, a + da, len * rng.range(0.22, 0.42), th * 0.55, d + 1));
                    a -= side * 0.12;
                    side = -side;
                }
                if d >= 1 && rng.chance(0.015) {
                    tips.push((x, y, 0.75));
                }
                a += (noise2(i as f32 * 0.05, d as f32 * 7.0 + x * 0.01, 17) - 0.5) * 0.014 + if d == 0 { 0.0004 } else { 0.002 };
                x += a.cos() * step;
                y += a.sin() * step;
            }
            tips.push((x, y, 1.0));
        }
        let wcol = |rim: f32| color::lerp(branch, color::lerp(branch, moon, 0.38), quant(rim, 5));
        for k in 0..w * hp {
            if wood[k] >= 0.0 {
                self.front[k] = wcol(wood[k]);
            }
        }
        // Kwiaty: grona przy końcach pędów
        let fr = (5.8 * s).max(1.6);
        // kwiaty pod światło: ciemne wnętrze, delikatnie świecące brzegi płatków
        let center = color::lerp(branch, blossom, 0.2);
        let petal_in = color::lerp(branch, blossom, 0.3);
        let petal_out = color::lerp(branch, blossom, 0.62);
        let edge = color::lerp(branch, blossom, 0.75);
        for &(tx, ty, sz) in &tips {
            let n = if sz < 1.0 { 1 } else { 1 + rng.below(3) };
            for j in 0..n {
                let (ox, oy) = if j == 0 { (0.0, 0.0) } else { (rng.range(-1.6, 1.6) * fr, rng.range(-1.2, 1.4) * fr) };
                let (fx, fy) = (tx + ox, ty + oy);
                let r = fr * sz * rng.range(0.7, 1.15);
                if rng.chance(0.18) {
                    // pąk
                    let rb = r * 0.38;
                    for py in (fy - rb).floor() as i32..=(fy + rb).ceil() as i32 {
                        for px in (fx - rb).floor() as i32..=(fx + rb).ceil() as i32 {
                            let (dx, dy) = (px as f32 + 0.5 - fx, py as f32 + 0.5 - fy);
                            if dx * dx + dy * dy * 0.7 <= rb * rb && px >= 0 && py >= 0 && (px as usize) < w && (py as usize) < hp {
                                self.front[py as usize * w + px as usize] = color::lerp(blossom, branch, 0.3 - 0.3 * (-dy / rb).max(0.0));
                            }
                        }
                    }
                    continue;
                }
                let (rot, tilt) = (rng.range(0.0, TAU), rng.range(0.6, 1.0));
                self.flowers.push((fx, fy));
                let rr = r * 1.1;
                for py in (fy - rr).floor() as i32..=(fy + rr).ceil() as i32 {
                    for px in (fx - rr).floor() as i32..=(fx + rr).ceil() as i32 {
                        if px < 0 || py < 0 || px as usize >= w || py as usize >= hp {
                            continue;
                        }
                        let (cov, rn, side) = flower_shape(px as f32 + 0.5 - fx, py as f32 + 0.5 - fy, r, rot, tilt, 5.0, false);
                        if cov < 0.35 {
                            continue;
                        }
                        let c = if rn < 0.22 {
                            center
                        } else if cov < 0.75 {
                            edge
                        } else {
                            let t = quant(((rn - 0.2) / 0.8).clamp(0.0, 1.0) * (1.0 - 0.35 * side), 6);
                            color::lerp(petal_in, petal_out, t)
                        };
                        self.front[py as usize * w + px as usize] = c;
                    }
                }
            }
        }

        // Pasy chmur (komórki całkiem zakryte gałęzią pomijamy)
        self.clouds.clear();
        let bands = [(0.27f32, 0.07f32, 0.9f32), (0.64, 0.085, 1.25), (0.9, 0.07, 0.7)];
        for y in 0..rows {
            for x in 0..cols {
                let yf = (y as f32 + 0.5) / rows as f32;
                let (mut bw, mut spd) = (0.0f32, 0.0f32);
                for &(c, hw, v) in &bands {
                    let e = (-((yf - c) / hw).powi(2)).exp();
                    if e > bw {
                        bw = e;
                        spd = v;
                    }
                }
                if bw < 0.08 {
                    continue;
                }
                let k = y * cols + x;
                if self.front[2 * y * cols + x] != NONE && self.front[(2 * y + 1) * cols + x] != NONE {
                    continue;
                }
                self.clouds.push(CloudCell { k: k as u32, x: x as f32, y: y as f32, band: bw, sp: spd, lvl: 0 });
            }
        }

        // Gwiazdy tylko poza chmurami, poświatą i gałęzią
        let mut free = vec![true; cols * rows];
        for c in &self.clouds {
            free[c.k as usize] = false;
        }
        for y in 0..rows {
            for x in 0..cols {
                if self.front[2 * y * cols + x] != NONE || self.front[(2 * y + 1) * cols + x] != NONE {
                    free[y * cols + x] = false;
                }
            }
        }
        self.st.base.copy_from_slice(&self.back);
        let n = (cols * rows / 80).max(3);
        let starc = color::lerp(sky, moon, 0.6);
        self.stars.init(&mut self.st, &mut cx.rng, n, starc, |x, y| {
            if !free[y * cols + x] || glow(x as f32 + 0.5, 2.0 * y as f32 + 1.0) > 0.05 {
                return 0.0;
            }
            1.0 - 0.6 * (y as f32 / rows as f32)
        });
        // gwiazdy są w `base` – przenieś je do `back`, potem złożenie z pierwszym planem
        self.back.copy_from_slice(&self.st.base);
        for k in 0..cols * rows {
            self.st.base[k] = self.compose(k, 0);
        }

        let np = ((cols * rows) as f32 / 420.0).clamp(3.0, 120.0) as usize;
        self.petals = vec![Petal::default(); np];
        let mut ps = std::mem::take(&mut self.petals);
        for p in ps.iter_mut() {
            self.spawn(p, &mut cx.rng, true);
        }
        self.petals = ps;
        self.st.show(g);
        self.step_clouds(g, cx.t, true);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        if g.cols != self.st.cols || g.rows != self.st.rows {
            self.init(g, cx);
            return;
        }
        let (t, dt) = (cx.t, cx.dt);
        self.st.begin(g);
        self.stars.step(&mut self.st, g, t);
        self.step_clouds(g, t, false);

        let [moon, blossom, ..] = self.col;
        let (w, h) = (self.st.cols as f32, self.st.rows as f32);
        let wind = 1.3 + 0.8 * (t * 0.09).sin() + 1.2 * (noise2(t * 0.2, 2.5, 8) - 0.4);
        let mut ps = std::mem::take(&mut self.petals);
        for p in ps.iter_mut() {
            p.ph += p.spin * dt;
            p.x += (wind * (0.5 + 0.7 * p.z) + p.ph.sin() * 0.7) * dt;
            p.y += (p.vy + p.ph.cos() * 0.3) * dt;
            if p.y > h + 1.0 || p.x > w + 2.0 {
                self.spawn(p, &mut cx.rng, false);
                continue;
            }
            let ch = petal_ch(p.ph, p.z > 0.45);
            let fg = color::lerp(color::lerp(bg_sky(&self.col), blossom, 0.45), color::lerp(blossom, moon, 0.35), quant(p.z, 4));
            self.st.ch(g, p.x.round() as i32, p.y.round() as i32, ch, fg);
        }
        self.petals = ps;
        self.st.end();
    }
}

/// Kolor nieba (do przygaszania płatków).
fn bg_sky(col: &[u32; 6]) -> u32 {
    col[4]
}

// ===========================================================================
// Ostrze w kwiatach
// ===========================================================================

const KF_SLOTS: &[ColorSlot] = &[
    ColorSlot { id: "flowers", name: "Flowers", default: 0xE6EAF2 },
    ColorSlot { id: "glow", name: "Glow", default: 0x7486AE },
    ColorSlot { id: "blade", name: "Blade", default: 0xAEB6C2 },
    ColorSlot { id: "hilt", name: "Hilt wrap", default: 0x6E141C },
    ColorSlot { id: "water", name: "Water", default: 0x060910 },
    ColorSlot { id: "bg", name: "Background", default: 0x020204 },
];

#[derive(Clone, Copy, Default)]
struct Mote {
    x: f32,
    y: f32,
    vy: f32,
    ph: f32,
    age: f32,
    life: f32,
}

struct Katana {
    col: [u32; 6],
    st: Stage,
    stars: Stars,
    /// Statyczny obraz w pikselach (bez odbicia).
    px: Vec<u32>,
    /// Źródło odbicia: kolor i krycie pierwszego planu nad wodą.
    src: Vec<u32>,
    src_a: Vec<f32>,
    /// Zakres kolumn odbicia i linia wody (w pikselach, parzysta).
    rx0: usize,
    rx1: usize,
    yw: usize,
    /// Piksele ostrza: (x, py, s – położenie wzdłuż klingi 0..1).
    blade: Vec<(i16, i16, f32)>,
    /// Oś miecza: punkt u wody, kierunek do góry, długość klingi.
    ax: (f32, f32, f32, f32, f32),
    /// Zaczep sznura (piksele) i jego długość.
    cord: (f32, f32, f32),
    flowers: Vec<(f32, f32, f32)>,
    motes: Vec<Mote>,
    ripples: [f32; 3],
    next_ripple: f32,
}

impl Katana {
    fn new() -> Katana {
        Katana {
            col: defaults(KF_SLOTS),
            st: Stage::new(),
            stars: Stars::new(),
            px: Vec::new(),
            src: Vec::new(),
            src_a: Vec::new(),
            rx0: 0,
            rx1: 0,
            yw: 0,
            blade: Vec::new(),
            ax: (0.0, 0.0, 0.0, -1.0, 1.0),
            cord: (0.0, 0.0, 1.0),
            flowers: Vec::new(),
            motes: Vec::new(),
            ripples: [-100.0; 3],
            next_ripple: 0.0,
        }
    }

    fn spawn_mote(&self, m: &mut Mote, rng: &mut Rng) {
        if self.flowers.is_empty() {
            return;
        }
        let (fx, fy, r) = self.flowers[rng.below(self.flowers.len())];
        m.x = fx + rng.range(-r, r);
        m.y = (fy + rng.range(-r, r) * 0.5) * 0.5;
        m.vy = rng.range(0.25, 0.8);
        m.ph = rng.range(0.0, TAU);
        m.age = 0.0;
        m.life = rng.range(5.0, 12.0);
    }
}

impl Effect for Katana {
    fn colors(&self) -> &'static [ColorSlot] {
        KF_SLOTS
    }

    fn set_colors(&mut self, c: &[u32]) {
        copy_colors(&mut self.col, c);
    }

    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (cols, rows) = (g.cols, g.rows);
        let [flower, glowc, bladec, hilt, water, bg] = self.col;
        let (w, hp) = (cols, rows * 2);
        let (wf, hpf) = (w as f32, hp as f32);
        self.st.reset(cols, rows, sp(bg));
        let yw = (2 * ((rows as f32 * 0.7).round() as usize)).clamp(2, hp.max(2));
        self.yw = yw;
        let ywf = yw as f32;
        let sc = (hpf / 130.0).min(wf / 240.0 * 1.2).max(0.08);

        // 1. Tło: czarne niebo z delikatną winietą, ciemna woda
        let (kx, ky) = (wf * 0.56, ywf);
        let mut px = vec![bg; w * hp];
        for y in 0..hp {
            for x in 0..w {
                let (dx, dy) = ((x as f32 - kx) / wf, (y as f32 - ky) / hpf);
                let v = (1.0 - (dx * dx * 2.5 + dy * dy * 1.5).sqrt() * 1.4).max(0.0);
                px[y * w + x] = if y < yw {
                    color::lerp(bg, glowc, 0.035 * v)
                } else {
                    let d = (y - yw) as f32 / (hp - yw).max(1) as f32;
                    color::lerp(color::lerp(water, glowc, 0.04 * v), bg, d * 0.6)
                };
            }
        }

        // 2. Pierwszy plan: kolor + krycie (do odbicia też)
        let mut fc = vec![0u32; w * hp];
        let mut fa = vec![0.0f32; w * hp];
        // poświata kwiatów (zapisywana jako krycie koloru poświaty)
        self.flowers.clear();
        let fl: [(f32, f32, f32, f32, bool); 8] = [
            (-8.5, -9.0, 6.2, 0.3, false),
            (-2.5, -17.0, 6.8, 1.1, true),
            (6.0, -11.0, 5.4, 2.0, false),
            (-14.5, -3.0, 5.0, 0.7, false),
            (2.0, -3.5, 5.0, 2.6, false),
            (10.5, -4.0, 4.0, 1.6, true),
            (-11.0, -21.5, 4.2, 0.2, true),
            (-19.0, -11.0, 3.4, 1.9, true),
        ];
        for &(ox, oy, r, _, _) in &fl {
            self.flowers.push((kx + ox * sc * 1.25, ky + oy * sc * 1.1, r * sc * 1.25));
        }
        for y in 0..yw {
            for x in 0..w {
                let mut gsum = 0.0;
                for &(fx, fy, r) in &self.flowers {
                    let (dx, dy) = (x as f32 + 0.5 - fx, y as f32 + 0.5 - fy);
                    let d2 = (dx * dx + dy * dy) / (r * r * 9.0);
                    gsum += (-d2).exp();
                }
                let a = 0.3 * (1.0 - (-gsum * 0.8).exp());
                if a > 0.004 {
                    let k = y * w + x;
                    fc[k] = glowc;
                    fa[k] = a;
                }
            }
        }
        // ogólna poświata u nasady miecza na wodzie
        for y in yw..hp {
            for x in 0..w {
                let (dx, dy) = ((x as f32 - kx) / (18.0 * sc).max(1.0), (y - yw) as f32 / (2.5 * sc).max(0.5));
                let a = (-(dx * dx + dy * dy)).exp() * 0.35;
                let k = y * w + x;
                px[k] = color::lerp(px[k], glowc, a);
            }
        }
        let blend = |fc: &mut Vec<u32>, fa: &mut Vec<f32>, k: usize, c: u32, a: f32| {
            if fa[k] <= 0.0 {
                fc[k] = c;
                fa[k] = a;
            } else {
                let na = a + fa[k] * (1.0 - a);
                fc[k] = color::lerp(fc[k], c, a / na.max(1e-4));
                fa[k] = na;
            }
        };

        // Miecz: oś od wody w górę, lekko pochylona; klinga lekko wygięta
        let lean = 0.1f32;
        let ll = (1.0 + lean * lean).sqrt();
        let (dxa, dya) = (lean / ll, -1.0 / ll);
        let (nxa, nya) = (-dya, dxa);
        let lb = ywf * 0.56;
        let lh = ywf * 0.22;
        let bw = (2.8 * sc).max(0.9);
        self.ax = (kx, ky, dxa, dya, lb);
        let sori = lb * 0.025;
        let tsuba_s = lb + 1.4 * sc;
        let top_s = tsuba_s + 1.2 * sc + lh;
        self.blade.clear();
        let shadow_steel = color::lerp(bg, bladec, 0.28);
        let mid_steel = color::lerp(bg, bladec, 0.55);
        let edge_steel = color::lerp(bladec, flower, 0.5);
        let ito = hilt;
        let ito_dark = color::lerp(bg, hilt, 0.45);
        let same = color::lerp(bg, flower, 0.32);
        let metal = color::lerp(bg, bladec, 0.35);
        let metal_hi = color::lerp(bg, bladec, 0.7);
        let gold = color::lerp(color::lerp(bladec, hilt, 0.25), flower, 0.2);
        let reach = (top_s + 4.0) as i32;
        let (x0, x1) = ((kx - 12.0 * sc - 4.0) as i32, (kx + lean * top_s + 12.0 * sc + 4.0) as i32);
        for py in ((ky - reach as f32) as i32).max(0)..(yw as i32) {
            for px_ in x0.max(0)..x1.min(w as i32) {
                // 4 podpróbki w poziomie, 2 w pionie – wygładzone krawędzie
                let mut acc = [0.0f32; 5];
                let mut cacc = [0u32; 5];
                let mut nhit = 0;
                for sy in 0..2 {
                    for sx in 0..4 {
                        let (fx, fy) = (px_ as f32 + (sx as f32 + 0.5) / 4.0, py as f32 + (sy as f32 + 0.5) / 2.0);
                        let (rx, ry) = (fx - kx, fy - ky);
                        let s = rx * dxa + ry * dya;
                        let mut t = rx * nxa + ry * nya;
                        if s < -1.0 || s > top_s + 1.5 * sc {
                            continue;
                        }
                        let col;
                        if s <= lb {
                            // klinga: ostrze po lewej (jasne), grzbiet po prawej
                            let sb = (s / lb).clamp(0.0, 1.0);
                            t -= sori * (PI * sb).sin();
                            let half = bw * 0.5 * (1.0 - 0.12 * sb);
                            if t.abs() > half {
                                continue;
                            }
                            let u = (t / half + 1.0) * 0.5; // 0 = ostrze, 1 = grzbiet
                            let hamon = 0.3 + 0.06 * (s * 1.3 / sc.max(0.2)).sin();
                            col = if u < 0.12 {
                                edge_steel
                            } else if u < hamon {
                                color::lerp(bladec, edge_steel, 0.3)
                            } else if u < 0.62 {
                                mid_steel
                            } else if u < 0.7 {
                                color::lerp(mid_steel, bladec, 0.6)
                            } else {
                                shadow_steel
                            };
                            acc[0] += 1.0;
                            cacc[0] = col;
                        } else if s <= tsuba_s - 0.5 * sc {
                            // habaki
                            if t.abs() > bw * 0.62 {
                                continue;
                            }
                            col = gold;
                            acc[1] += 1.0;
                            cacc[1] = col;
                        } else if s <= tsuba_s + 0.9 * sc {
                            // tsuba (widziana z boku)
                            let tt = t / (bw * 2.0);
                            if tt.abs() > 1.0 {
                                continue;
                            }
                            col = if tt.abs() > 0.85 || s > tsuba_s + 0.6 * sc { metal_hi } else { metal };
                            acc[2] += 1.0;
                            cacc[2] = col;
                        } else if s <= top_s {
                            // rękojeść z oplotem w romby
                            let hs = s - tsuba_s - 0.7 * sc;
                            let half = bw * 0.62 * (1.0 + 0.06 * (PI * hs / lh).sin());
                            if t.abs() > half {
                                continue;
                            }
                            let per = 2.6 * sc.max(0.5);
                            let v = (hs / per).fract();
                            let u = t / half;
                            let diamond = (v - 0.5).abs() * 2.0 + u.abs() * 0.85;
                            col = if s > top_s - 1.1 * sc {
                                metal_hi
                            } else if diamond < 0.55 {
                                same
                            } else if u > 0.4 {
                                ito_dark
                            } else {
                                ito
                            };
                            acc[3] += 1.0;
                            cacc[3] = col;
                        } else {
                            continue;
                        }
                        nhit += 1;
                    }
                }
                if nhit == 0 {
                    continue;
                }
                // kolor: dominująca część, krycie = pokrycie podpróbek
                let (mut bi, mut bv) = (0, -1.0);
                for i in 0..4 {
                    if acc[i] > bv {
                        bv = acc[i];
                        bi = i;
                    }
                }
                let a = nhit as f32 / 8.0;
                let k = py as usize * w + px_ as usize;
                blend(&mut fc, &mut fa, k, cacc[bi], a);
                if bi == 0 {
                    let (rx, ry) = (px_ as f32 + 0.5 - kx, py as f32 + 0.5 - ky);
                    let s = rx * dxa + ry * dya;
                    self.blade.push((px_ as i16, py as i16, (s / lb).clamp(0.0, 1.0)));
                }
            }
        }
        // zaczep sznura (sageo) przy główce rękojeści, po prawej
        let cs = top_s - 2.0 * sc;
        self.cord = (kx + dxa * cs + nxa * bw * 0.7, ky + dya * cs + nya * bw * 0.7, lh * 0.42);

        // 3. Kwiaty (białe, szpiczaste płatki) z delikatnym cieniowaniem
        let fdark = color::lerp(glowc, flower, 0.35);
        let fcore = color::lerp(flower, glowc, 0.55);
        for (i, &(fx, fy, r)) in self.flowers.clone().iter().enumerate() {
            let (rot, behind) = (fl[i].3, fl[i].4);
            let tilt = 0.75 + 0.2 * ((i * 37 % 10) as f32 / 10.0);
            let rr = r * 1.1;
            for py in ((fy - rr).floor() as i32).max(0)..=((fy + rr).ceil() as i32).min(yw as i32 - 1) {
                for px_ in ((fx - rr).floor() as i32).max(0)..=((fx + rr).ceil() as i32).min(w as i32 - 1) {
                    let (dx, dy) = (px_ as f32 + 0.5 - fx, py as f32 + 0.5 - fy);
                    let (c1, rn, s1) = flower_shape(dx, dy, r, rot, tilt, 5.0, true);
                    let (c2, _, s2) = flower_shape(dx, dy, r * 0.62, rot + PI / 5.0, tilt, 5.0, true);
                    let (cov, side) = if c2 > 0.5 { (c2.max(c1), s2 * 0.6) } else { (c1, s1) };
                    if cov <= 0.05 {
                        continue;
                    }
                    let k = py as usize * w + px_ as usize;
                    // kwiaty "za" mieczem nie zakrywają klingi
                    if behind && fa[k] > 0.9 && fc[k] != glowc {
                        continue;
                    }
                    let c = if rn < 0.14 {
                        fcore
                    } else if side > 0.86 && rn > 0.3 {
                        color::lerp(fdark, glowc, 0.4)
                    } else {
                        color::lerp(flower, fdark, quant((side.powf(1.5) * 0.75 + rn * 0.2).min(1.0), 6))
                    };
                    blend(&mut fc, &mut fa, k, c, cov);
                }
            }
        }

        // 4. Złożenie nad wodą + źródło odbicia
        for k in 0..yw * w {
            if fa[k] > 0.0 {
                px[k] = color::lerp(px[k], fc[k], fa[k].min(1.0));
            }
        }
        self.src = fc;
        self.src_a = fa;
        self.px = px;
        self.rx0 = ((kx - 42.0 * sc).floor().max(0.0)) as usize;
        self.rx1 = ((kx + 42.0 * sc).ceil() as usize).min(w);
        for y in 0..rows {
            for x in 0..cols {
                self.st.base[y * cols + x] = hb(self.px[2 * y * w + x], self.px[(2 * y + 1) * w + x]);
            }
        }
        // drobne zmarszczki na wodzie
        let wr = yw / 2;
        for y in wr..rows {
            for x in 0..cols {
                let h = hash2(x as i32, y as i32 * 7 + 3);
                if h % 23 == 0 && (x < self.rx0 || x >= self.rx1) {
                    let k = y * cols + x;
                    let b = under(self.st.base[k]);
                    let ch = if h % 3 == 0 { '─' } else { '-' };
                    self.st.base[k] = Cell::new(ch, color::lerp(b, glowc, 0.1), b);
                }
            }
        }

        // 5. Gwiazdy w czystym niebie
        let free: Vec<bool> = (0..cols * rows).map(|k| k / cols < wr.saturating_sub(1) && self.st.base[k].ch == ' ' && {
            let (x, y) = (k % cols, k / cols);
            self.src_a[2 * y * w + x] < 0.02
        }).collect();
        let n = (cols * rows / 55).max(3);
        let starc = color::lerp(glowc, flower, 0.5);
        self.stars.init(&mut self.st, &mut cx.rng, n, starc, |x, y| if free[y * cols + x] { 1.0 } else { 0.0 });

        // 6. Drobinki światła
        let nm = ((cols * rows) as f32 / 900.0).clamp(3.0, 60.0) as usize;
        self.motes = vec![Mote::default(); nm];
        let mut ms = std::mem::take(&mut self.motes);
        for m in ms.iter_mut() {
            self.spawn_mote(m, &mut cx.rng);
            m.age = cx.rng.range(0.0, m.life);
        }
        self.motes = ms;
        self.ripples = [-100.0; 3];
        self.next_ripple = cx.t + 1.0;
        self.st.show(g);
        self.step_reflection(g, cx.t);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        if g.cols != self.st.cols || g.rows != self.st.rows {
            self.init(g, cx);
            return;
        }
        let (t, dt) = (cx.t, cx.dt);
        let [flower, glowc, _, hilt, _, bg] = self.col;
        self.st.begin(g);
        self.stars.step(&mut self.st, g, t);
        self.step_reflection(g, t);
        let (w, hp) = (self.st.cols, self.st.rows * 2);
        let sc = (hp as f32 / 130.0).min(w as f32 / 240.0 * 1.2).max(0.08);
        let (kx, ky, dxa, dya, lb) = self.ax;

        // Kręgi na wodzie wokół klingi
        if t >= self.next_ripple {
            self.next_ripple = t + cx.rng.range(3.5, 6.5);
            let i = (0..3).min_by(|&a, &b| self.ripples[a].partial_cmp(&self.ripples[b]).unwrap_or(std::cmp::Ordering::Equal)).unwrap_or(0);
            self.ripples[i] = t;
        }
        for &t0 in &self.ripples {
            let age = t - t0;
            if !(0.0..7.0).contains(&age) {
                continue;
            }
            let rx = (3.0 + age * 4.2) * sc.max(0.3);
            let ry = rx * 0.11;
            let a = (1.0 - age / 7.0).powf(1.5) * 0.5;
            let c = color::lerp(bg, glowc, quant(a, 8));
            let n = (rx * 4.0) as i32 + 8;
            for j in 0..n {
                let th = j as f32 / n as f32 * TAU;
                let (x, py) = (kx + th.cos() * rx, ky + 1.0 + ry * 2.0 + th.sin() * ry * 2.0);
                let y = (py / 2.0).floor() as i32;
                if (x - kx).abs() < 1.6 * sc.max(0.6) && th.sin() < 0.0 {
                    continue;
                }
                let ch = if th.sin().abs() > 0.5 { '─' } else { '-' };
                self.st.ch(g, x.round() as i32, y, ch, c);
            }
        }

        // Odblask przesuwający się wzdłuż klingi + pozioma smuga
        let period = 11.0;
        let ph = (t % period) / 3.2;
        if ph < 1.0 {
            let env = (ph * PI).sin();
            let sg = 1.0 - ph; // od gardy w dół
            for &(x, py, s) in &self.blade {
                let d = (s - sg).abs() * lb / (3.0 * sc.max(0.4));
                if d < 1.0 {
                    let a = (1.0 - d) * env;
                    if let Some(c0) = self.st.px_get(g, x as i32, py as i32) {
                        let c = color::lerp(c0, flower, quant(a, 6));
                        self.st.px(g, x as i32, py as i32, c);
                    }
                }
            }
            let s = sg * lb;
            let (gx, gpy) = (kx + dxa * s, ky + dya * s);
            let gy = (gpy / 2.0) as i32;
            let len = w as f32 * 0.24;
            let gxi = gx.round() as i32;
            for x in (gx - len) as i32..=(gx + len) as i32 {
                let dx = (x as f32 - gx).abs();
                if dx < 1.5 * sc.max(0.6) {
                    continue;
                }
                let a = env * (-dx / (len * 0.28)).exp();
                if a < 0.05 {
                    continue;
                }
                let c = color::lerp(bg, color::lerp(glowc, flower, 0.6), quant(a, 8));
                self.st.ch(g, x, gy, '─', c);
            }
            if env > 0.35 {
                self.st.ch(g, gxi, gy, '✦', color::lerp(glowc, flower, env));
            }
        }

        // Sznur z chwostem kołyszący się przy rękojeści
        let (cx0, cy0, cl) = self.cord;
        let sway = (t * 0.55).sin() * 1.3 * sc.max(0.4) + (t * 1.3).sin() * 0.3 * sc.max(0.4);
        let n = (cl * 2.5) as i32 + 2;
        let cdark = color::lerp(bg, hilt, 0.75);
        let mut end = (cx0, cy0);
        for j in 0..=n {
            let u = j as f32 / n as f32;
            let x = cx0 + 0.6 * sc + 1.2 * sc * (u * PI * 0.5).sin() + sway * u * u;
            let y = cy0 + cl * u;
            self.st.px(g, x.round() as i32, y.round() as i32, if j % 3 == 0 { cdark } else { hilt });
            end = (x, y);
        }
        for i in -1..=1 {
            for j in 0..(3.0 * sc).max(2.0) as i32 {
                let x = end.0 + i as f32 * (0.4 + j as f32 * 0.15) * sc.max(0.5);
                self.st.px(g, x.round() as i32, end.1.round() as i32 + 1 + j, if i == 0 { hilt } else { cdark });
            }
        }

        // Drobinki światła unoszące się znad kwiatów
        let mut ms = std::mem::take(&mut self.motes);
        for m in ms.iter_mut() {
            m.age += dt;
            if m.age > m.life {
                self.spawn_mote(m, &mut cx.rng);
            }
            m.ph += dt * 0.9;
            m.y -= m.vy * dt;
            m.x += m.ph.sin() * 0.6 * dt;
            let f = (m.age / m.life * PI).sin();
            let fl = 0.7 + 0.3 * (m.ph * 3.0).sin();
            let b = quant(f * fl, 6);
            if b < 0.1 {
                continue;
            }
            let ch = if b > 0.75 { '•' } else if b > 0.45 { '∙' } else { '·' };
            self.st.ch(g, m.x.round() as i32, m.y.round() as i32, ch, color::lerp(bg, color::lerp(glowc, flower, 0.6), b));
        }
        self.motes = ms;
        self.st.end();
    }
}

impl Katana {
    /// Falujące odbicie miecza i kwiatów (tylko pas kolumn wokół klingi).
    fn step_reflection(&mut self, g: &mut Grid, t: f32) {
        let [_, _, _, _, water, _] = self.col;
        let (w, hp, yw) = (self.st.cols, self.st.rows * 2, self.yw);
        if yw + 1 >= hp {
            return;
        }
        let depth = (hp - yw) as f32;
        for y in (yw / 2)..self.st.rows {
            for x in self.rx0..self.rx1 {
                let mut pair = [0u32; 2];
                for (i, p) in pair.iter_mut().enumerate() {
                    let py = 2 * y + i;
                    let d = (py - yw) as f32;
                    let base = self.px[py * w + x];
                    let sy = yw as i32 - 1 - d as i32;
                    if sy < 0 {
                        *p = base;
                        continue;
                    }
                    let amp = 0.35 + d * 0.07;
                    let shift = (amp * ((d * 0.75 + t * 1.2).sin() + 0.5 * (d * 0.31 - t * 0.7).sin())).round() as i32;
                    let sx = x as i32 - shift;
                    if sx < 0 || sx as usize >= w {
                        *p = base;
                        continue;
                    }
                    let k = sy as usize * w + sx as usize;
                    let a = self.src_a[k];
                    if a <= 0.01 {
                        *p = base;
                        continue;
                    }
                    let fade = (-d / (depth * 0.45)).exp();
                    let stripe = 0.55 + 0.45 * (d * 1.9 + t * 0.9 + (d * 0.37).sin() * 2.0).sin();
                    let v = quant((a.min(1.0) * fade * stripe * 0.5).min(1.0), 10);
                    *p = color::lerp(base, color::lerp(water, self.src[k], 0.85), v);
                }
                let c = hb(pair[0], pair[1]);
                let k = y * w + x;
                if self.st.base[k] != c {
                    self.st.set_base(g, k, c);
                }
            }
        }
    }
}

// ===========================================================================
// Staw z karpiami koi
// ===========================================================================

const KO_SLOTS: &[ColorSlot] = &[
    ColorSlot { id: "white", name: "Koi white", default: 0xBDB9B0 },
    ColorSlot { id: "red", name: "Koi red", default: 0x962B1C },
    ColorSlot { id: "gold", name: "Koi gold", default: 0xA86A2A },
    ColorSlot { id: "lily", name: "Lily pads", default: 0x1A3322 },
    ColorSlot { id: "water", name: "Water", default: 0x0A1C22 },
    ColorSlot { id: "bg", name: "Background", default: 0x020507 },
];

#[derive(Clone, Copy, Default)]
struct Koi {
    x: f32,
    y: f32,
    th: f32,
    v: f32,
    om: f32,
    ph: f32,
    len: f32,
    kind: u8,
    seed: f32,
    kiss: f32,
}

#[derive(Clone, Copy, Default)]
struct Ripple {
    x: f32,
    y: f32,
    t0: f32,
    on: bool,
}

struct KoiPond {
    col: [u32; 6],
    st: Stage,
    /// Liście lilii (maska pikseli) – ryby pływają pod nimi.
    pad: Vec<bool>,
    pst: Vec<u32>,
    frame: u32,
    fish: Vec<Koi>,
    ripples: [Ripple; 10],
    next_rip: f32,
    petals: Vec<Petal>,
    glints: Vec<Star>,
    sc: f32,
}

impl KoiPond {
    fn new() -> KoiPond {
        KoiPond {
            col: defaults(KO_SLOTS),
            st: Stage::new(),
            pad: Vec::new(),
            pst: Vec::new(),
            frame: 1,
            fish: Vec::new(),
            ripples: [Ripple::default(); 10],
            next_rip: 0.0,
            petals: Vec::new(),
            glints: Vec::new(),
            sc: 1.0,
        }
    }

    /// Kolor piksela tła (bez ruchomych elementów).
    #[inline]
    fn base_px(&self, x: i32, py: i32) -> Option<u32> {
        let k = self.st.idx(x, py.div_euclid(2))?;
        let (t, b) = halves(self.st.base[k]);
        Some(if py & 1 == 0 { t } else { b })
    }

    fn ripple(&mut self, x: f32, y: f32, t: f32) {
        let mut best = 0;
        for i in 0..self.ripples.len() {
            if !self.ripples[i].on {
                best = i;
                break;
            }
            if self.ripples[i].t0 < self.ripples[best].t0 {
                best = i;
            }
        }
        self.ripples[best] = Ripple { x, y, t0: t, on: true };
    }

    /// Kolor łusek w punkcie ciała (s = 0 głowa .. 1 ogon, u = -1..1 w poprzek).
    fn skin(&self, f: &Koi, s: f32, u: f32) -> u32 {
        let [white, red, gold, _, water, bg] = self.col;
        let n = noise2(s * 4.5 + f.seed, u * 1.6 + f.seed * 0.7, 61);
        let ink = color::lerp(bg, water, 0.4);
        let base = match f.kind {
            // kohaku: białe z czerwonymi plamami
            0 => {
                if n > 0.52 {
                    red
                } else {
                    white
                }
            }
            // sanke: jak kohaku + czarne kropki
            1 => {
                let m = noise2(s * 9.0 + f.seed * 3.0, u * 3.0, 62);
                if m > 0.74 {
                    ink
                } else if n > 0.55 {
                    red
                } else {
                    white
                }
            }
            // ogon: całe złote, jaśniejszy grzbiet
            2 => color::lerp(gold, white, 0.25 * (1.0 - u.abs())),
            // tancho: biały z czerwonym kołem na głowie
            3 => {
                let (dx, dy) = ((s - 0.12) * 4.0, u * 0.9);
                if dx * dx + dy * dy < 0.25 {
                    red
                } else {
                    white
                }
            }
            // biało-złoty
            4 => {
                if n > 0.5 {
                    gold
                } else {
                    white
                }
            }
            // showa: ciemny z czerwienią i bielą
            _ => {
                if n > 0.6 {
                    red
                } else if n < 0.36 {
                    white
                } else {
                    ink
                }
            }
        };
        // cieniowanie: walec, jaśniejszy grzbiet
        let sh = 0.5 + 0.38 * (1.0 - u * u).max(0.0).sqrt();
        color::lerp(water, base, quant(sh, 6))
    }
}

impl Effect for KoiPond {
    fn colors(&self) -> &'static [ColorSlot] {
        KO_SLOTS
    }

    fn set_colors(&mut self, c: &[u32]) {
        copy_colors(&mut self.col, c);
    }

    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (cols, rows) = (g.cols, g.rows);
        let [white, red, gold, lily, water, bg] = self.col;
        let (w, hp) = (cols, rows * 2);
        let (wf, hpf) = (w as f32, hp as f32);
        self.st.reset(cols, rows, sp(bg));
        let sc = (wf / 240.0).min(hpf / 130.0 * 1.2).max(0.1);
        self.sc = sc;

        // 1. Woda: ciemna, głębsza przy brzegach, delikatne plamy światła
        let mut img = Img::new(w, hp, bg);
        let (mx, my) = (wf * 0.78, hpf * 0.24);
        for y in 0..hp {
            for x in 0..w {
                let (fx, fy) = (x as f32, y as f32);
                let n = fbm(fx * 0.03, fy * 0.03, 3, 51);
                let (ex, ey) = ((fx / wf - 0.5) * 2.0, (fy / hpf - 0.5) * 2.0);
                let vig = (1.0 - (ex * ex * 0.6 + ey * ey * 0.8)).clamp(0.0, 1.0);
                let mut c = color::lerp(bg, water, quant((0.25 + 0.75 * n) * vig, 10));
                // odbicie księżyca: miękka jasna plama
                let (dx, dy) = ((fx - mx) / (16.0 * sc), (fy - my) / (13.0 * sc));
                let m = (-(dx * dx + dy * dy)).exp();
                c = color::lerp(c, color::lerp(water, white, 0.5), m * 0.18);
                img.c[y * w + x] = c;
            }
        }

        // 2. Liście lilii (koła z wcięciem, żyłki) i kwiaty lotosu
        self.pad = vec![false; w * hp];
        let mut rng = Rng::new(0x1111);
        let groups = [(0.16f32, 0.72f32, 4usize), (0.86, 0.78, 3), (0.62, 0.12, 2), (0.08, 0.15, 2), (0.42, 0.9, 1)];
        let pad_hi = color::lerp(lily, white, 0.08);
        let pad_lo = color::lerp(bg, lily, 0.45);
        let mut lotus: Vec<(f32, f32, f32)> = Vec::new();
        for &(gx, gy, n) in &groups {
            for i in 0..n {
                let r = rng.range(6.0, 11.5) * sc;
                let (px0, py0) = (gx * wf + rng.range(-1.0, 1.0) * 14.0 * sc * i as f32, gy * hpf + rng.range(-1.0, 1.0) * 10.0 * sc * i as f32);
                let notch = rng.range(0.0, TAU);
                if i == 0 && rng.chance(0.75) {
                    lotus.push((px0 + r * 0.15, py0 - r * 0.1, r * 0.55));
                }
                for py in ((py0 - r - 1.0) as i32).max(0)..=((py0 + r + 1.0) as i32).min(hp as i32 - 1) {
                    for px in ((px0 - r - 1.0) as i32).max(0)..=((px0 + r + 1.0) as i32).min(w as i32 - 1) {
                        let (dx, dy) = (px as f32 + 0.5 - px0, py as f32 + 0.5 - py0);
                        let d = (dx * dx + dy * dy).sqrt();
                        let rr = r * (1.0 + 0.04 * (noise2(dx * 0.3, dy * 0.3, 7) - 0.5));
                        if d > rr {
                            continue;
                        }
                        let a = dy.atan2(dx);
                        let da = ((a - notch + PI).rem_euclid(TAU) - PI).abs();
                        if da < 0.22 && d > r * 0.08 {
                            continue;
                        }
                        let k = py as usize * w + px as usize;
                        // żyłki promieniste + jaśniejszy brzeg
                        let vein = ((a - notch) * 7.0).sin().abs() < 0.12 && d > r * 0.2;
                        let rim = d > rr - 1.0;
                        let l = 0.45 + 0.35 * (-dx - dy) / r * 0.5 + 0.15 * noise2(px as f32 * 0.4, py as f32 * 0.4, 9);
                        let c = if rim {
                            pad_hi
                        } else if vein {
                            pad_lo
                        } else {
                            color::lerp(pad_lo, lily, quant(l, 6))
                        };
                        img.c[k] = c;
                        self.pad[k] = true;
                    }
                }
            }
        }
        let lotus_in = color::lerp(red, white, 0.45);
        for &(lx, ly, r) in &lotus {
            for layer in 0..3 {
                let rl = r * (1.0 - layer as f32 * 0.28);
                let rot = layer as f32 * 0.4;
                for py in ((ly - rl - 1.0) as i32).max(0)..=((ly + rl + 1.0) as i32).min(hp as i32 - 1) {
                    for px in ((lx - rl - 1.0) as i32).max(0)..=((lx + rl + 1.0) as i32).min(w as i32 - 1) {
                        let (dx, dy) = (px as f32 + 0.5 - lx, py as f32 + 0.5 - ly);
                        let (cov, rn, side) = flower_shape(dx, dy, rl, rot, 1.0, 8.0, true);
                        if cov < 0.5 {
                            continue;
                        }
                        let k = py as usize * w + px as usize;
                        img.c[k] = if layer == 2 && rn < 0.45 {
                            color::lerp(gold, white, 0.2)
                        } else {
                            color::lerp(color::lerp(bg, lotus_in, 0.85), color::lerp(white, lotus_in, 0.3), quant((1.0 - side) * (0.4 + 0.6 * rn), 5))
                        };
                        self.pad[k] = true;
                    }
                }
            }
        }
        for y in 0..rows {
            for x in 0..cols {
                self.st.base[y * cols + x] = img.cell(x, y);
            }
        }

        // 3. Migotanie odbicia księżyca (krótkie kreski)
        self.glints.clear();
        let gl = color::lerp(water, white, 0.7);
        for i in 0..(40.0 * sc.max(0.2)) as usize {
            let x = (mx + (hash2(i as i32, 5) % 1000) as f32 / 1000.0 * 34.0 * sc - 17.0 * sc).round() as i32;
            let y = ((my + (hash2(i as i32, 6) % 1000) as f32 / 1000.0 * 22.0 * sc - 11.0 * sc) / 2.0).round() as i32;
            if let Some(k) = self.st.idx(x, y) {
                if self.pad[2 * (k / cols) * w + k % cols] {
                    continue;
                }
                let bgc = under(self.st.base[k]);
                self.glints.push(Star { k: k as u32, bg: bgc, ph: cx.rng.range(0.0, TAU), sp: cx.rng.range(0.5, 1.5), amp: 0.6, big: false, lvl: 255 });
                self.st.base[k] = Cell::new('─', color::lerp(bgc, gl, 0.2), bgc);
            }
        }

        // 4. Karpie
        let n = ((wf * hpf) / 6500.0).round().clamp(1.0, 9.0) as usize;
        self.fish = (0..n)
            .map(|i| Koi {
                x: cx.rng.range(0.15, 0.85) * wf,
                y: cx.rng.range(0.2, 0.8) * hpf,
                th: cx.rng.range(0.0, TAU),
                v: 0.0,
                om: 0.0,
                ph: cx.rng.range(0.0, TAU),
                len: (28.0 * sc * cx.rng.range(0.8, 1.2)).max(4.0),
                kind: (i % 6) as u8,
                seed: cx.rng.range(0.0, 100.0),
                kiss: cx.rng.range(3.0, 12.0),
            })
            .collect();
        self.pst = vec![0; w * hp];
        self.frame = 1;
        self.ripples = [Ripple::default(); 10];
        self.next_rip = cx.t + 0.5;

        // 5. Płatki na wodzie
        let np = ((wf * hpf) / 2500.0).clamp(2.0, 40.0) as usize;
        self.petals = (0..np)
            .map(|_| Petal { x: cx.rng.range(0.0, wf), y: cx.rng.range(0.0, rows as f32), vy: cx.rng.range(-0.1, 0.1), ph: cx.rng.range(0.0, TAU), spin: cx.rng.range(0.2, 0.6), z: cx.rng.f32(), land: 0.0 })
            .collect();
        self.st.show(g);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        if g.cols != self.st.cols || g.rows != self.st.rows {
            self.init(g, cx);
            return;
        }
        let (t, dt) = (cx.t, cx.dt);
        let [white, red, _, _, water, bg] = self.col;
        let (w, hp) = (self.st.cols, self.st.rows * 2);
        let (wf, hpf) = (w as f32, hp as f32);
        let sc = self.sc;
        self.st.begin(g);
        self.frame = self.frame.wrapping_add(1).max(1);

        // Migotanie odbicia
        let gl = color::lerp(water, white, 0.7);
        for s in self.glints.iter_mut() {
            let v = ((t * s.sp + s.ph).sin() * 0.5 + 0.5).powi(3);
            let l = (v * 4.0).round() as u8;
            if l != s.lvl {
                s.lvl = l;
                let ch = if l >= 3 { '─' } else if l >= 1 { '-' } else { ' ' };
                let c = Cell::new(ch, color::lerp(s.bg, gl, 0.15 + 0.2 * l as f32), s.bg);
                self.st.set_base(g, s.k as usize, c);
            }
        }

        // Ruch ryb: błądzenie + omijanie brzegów
        let mut fish = std::mem::take(&mut self.fish);
        for (i, f) in fish.iter_mut().enumerate() {
            let fi = i as f32 * 13.7;
            let target_v = f.len * (0.09 + 0.09 * noise2(t * 0.05, fi, 71));
            f.v += (target_v - f.v) * (dt * 0.8).min(1.0);
            let mut om = (noise2(t * 0.08, fi + 5.0, 72) - 0.5) * 1.3;
            let m = f.len * 1.2;
            let (dx, dy) = (f.th.cos(), f.th.sin());
            let (cxp, cyp) = (wf * 0.5 - f.x, hpf * 0.5 - f.y);
            let near = ((m - f.x).max(0.0) + (f.x - (wf - m)).max(0.0) + (m - f.y).max(0.0) + (f.y - (hpf - m)).max(0.0)) / m;
            if near > 0.0 {
                let cr = dx * cyp - dy * cxp;
                om += cr.signum() * near.min(1.5) * 1.1;
            }
            f.om += (om - f.om) * (dt * 1.5).min(1.0);
            f.th += f.om * dt;
            f.x += f.th.cos() * f.v * dt;
            f.y += f.th.sin() * f.v * dt;
            f.ph += dt * (1.4 + f.v / f.len * 5.0);
            f.kiss -= dt;
            if f.kiss < 0.0 {
                f.kiss = cx.rng.range(6.0, 16.0);
                let (hx, hy) = (f.x, f.y);
                self.ripple(hx, hy / 2.0, t);
            }
        }

        // Cienie (na dnie), potem ryby
        let shade = color::lerp(bg, water, 0.15);
        for pass in 0..2 {
            for f in fish.iter() {
                self.draw_koi(g, f, pass == 0, shade, sc);
            }
        }
        self.fish = fish;

        // Kręgi na wodzie
        if t >= self.next_rip {
            self.next_rip = t + cx.rng.range(2.5, 5.0);
            let (x, y) = (cx.rng.range(0.0, wf), cx.rng.range(0.0, hpf * 0.5));
            self.ripple(x, y, t);
        }
        let rc = color::lerp(water, white, 0.5);
        for i in 0..self.ripples.len() {
            let r = self.ripples[i];
            if !r.on {
                continue;
            }
            let age = t - r.t0;
            if age > 6.0 {
                self.ripples[i].on = false;
                continue;
            }
            for ring in 0..2 {
                let a = age - ring as f32 * 0.9;
                if a <= 0.0 {
                    continue;
                }
                let rad = (1.0 + a * 3.5) * sc.max(0.35);
                let fade = (1.0 - age / 6.0).powi(2) * if ring == 0 { 0.8 } else { 0.4 };
                let c = color::lerp(water, rc, quant(fade * 0.7, 6));
                let n = ((rad * 3.2) as i32).max(8);
                for j in 0..n {
                    let th = j as f32 / n as f32 * TAU;
                    let (x, y) = (r.x + th.cos() * rad, r.y + th.sin() * rad / ASPECT);
                    let (xi, yi) = (x.round() as i32, y.round() as i32);
                    if let Some(k) = self.st.idx(xi, yi) {
                        if self.pad[2 * yi as usize * w + xi as usize] || g.cells[k] != self.st.base[k] && g.cells[k].ch == '▀' {
                            continue;
                        }
                    }
                    let (sx, sy) = (th.sin(), th.cos());
                    let ch = if sx.abs() > 0.92 {
                        '-'
                    } else if sy.abs() > 0.8 {
                        if sy > 0.0 {
                            ')'
                        } else {
                            '('
                        }
                    } else if (sx > 0.0) == (sy > 0.0) {
                        '\\'
                    } else {
                        '/'
                    };
                    self.st.ch(g, xi, yi, ch, c);
                }
            }
        }

        // Płatki dryfujące po powierzchni
        let pc = color::lerp(color::lerp(red, white, 0.55), water, 0.35);
        let rows = self.st.rows as f32;
        for p in self.petals.iter_mut() {
            p.ph += p.spin * dt;
            p.x += (0.35 + 0.15 * p.ph.sin()) * dt;
            p.y += p.vy * dt;
            if p.x > wf + 1.0 {
                p.x = -1.0;
            }
            if p.y < 0.0 {
                p.y += rows;
            } else if p.y >= rows {
                p.y -= rows;
            }
            let (xi, yi) = (p.x.round() as i32, p.y.round() as i32);
            if self.st.idx(xi, yi).is_some() && self.pad[2 * yi as usize * w + xi as usize] {
                continue;
            }
            let ch = if p.ph.sin() > 0.3 { '∙' } else { '·' };
            self.st.ch(g, xi, yi, ch, color::lerp(pc, bg, 0.3 * (1.0 - p.z)));
        }
        self.st.end();
    }
}

impl KoiPond {
    /// Rysuje karpia (albo jego cień) "stemplując" przekroje ciała wzdłuż kręgosłupa.
    fn draw_koi(&mut self, g: &mut Grid, f: &Koi, shadow: bool, shade: u32, sc: f32) {
        let w = self.st.cols;
        let hp = self.st.rows * 2;
        let len = f.len;
        let wd = len * 0.12;
        let bend = (f.om / f.v.max(0.5)).clamp(-0.08, 0.08);
        let (ox, oy) = if shadow { (2.5 * sc, 3.5 * sc) } else { (0.0, 0.0) };
        let step = 0.45f32;
        let n = (len * 1.3 / step) as usize;
        let (mut x, mut y) = (f.x + ox, f.y + oy);
        let fin = color::lerp(self.col[4], self.col[0], 0.5);
        for i in 0..n {
            let s = i as f32 * step;
            let sn = s / len;
            // kąt w danym miejscu ciała: skręt + falowanie rosnące ku ogonowi
            let a = f.th + bend * s + 0.55 * sn * sn * (f.ph - sn * 5.0).sin();
            let (dx, dy) = (a.cos(), a.sin());
            let (nx, ny) = (-dy, dx);
            // profil szerokości: zaokrąglona głowa, najszerzej ~0.3, wąska nasada ogona, płetwa
            let (half, tail) = if sn <= 1.0 {
                let p = if sn < 0.3 { (sn / 0.3).powf(0.5) } else { 1.0 - ((sn - 0.3) / 0.7).powf(1.6) * 0.85 };
                (wd * p, false)
            } else {
                (wd * (0.15 + (sn - 1.0) / 0.3 * 0.95), true)
            };
            let tn = (half / 0.45).ceil() as i32;
            for j in -tn..=tn {
                let tt = j as f32 * 0.45;
                if tt.abs() > half {
                    continue;
                }
                let (px, py) = ((x + nx * tt).floor() as i32, (y + ny * tt).floor() as i32);
                if px < 0 || py < 0 || px as usize >= w || py as usize >= hp {
                    continue;
                }
                let pk = py as usize * w + px as usize;
                if self.pad[pk] {
                    continue;
                }
                let u = tt / half.max(0.01);
                if shadow {
                    if tail || self.pst[pk] == self.frame {
                        continue;
                    }
                    self.pst[pk] = self.frame;
                    if let Some(b) = self.base_px(px, py) {
                        self.st.px(g, px, py, color::lerp(b, shade, 0.5));
                    }
                    continue;
                }
                let c = if tail {
                    // płetwa ogonowa: półprzezroczysta, z promieniami, rozwidlona na końcu
                    let fork = ((sn - 1.12) / 0.18).max(0.0) * 0.7;
                    if u.abs() < fork {
                        continue;
                    }
                    let ray = ((u * 5.0).sin().abs() * 0.5 + 0.5) * (1.0 - (sn - 1.0) / 0.3 * 0.5);
                    let b = self.st.px_get(g, px, py).unwrap_or(fin);
                    color::lerp(b, fin, quant(ray * 0.4, 4))
                } else if sn > 0.05 && sn < 0.1 && u.abs() > 0.35 && u.abs() < 0.7 {
                    color::lerp(self.col[5], self.col[4], 0.3)
                } else {
                    self.skin(f, sn, u)
                };
                self.st.px(g, px, py, c);
            }
            // płetwy piersiowe
            if !shadow && (sn - 0.22).abs() < step / len * 0.5 {
                let flap = 0.7 + 0.3 * (f.ph * 0.5).sin();
                for side in [-1.0f32, 1.0] {
                    for m in 0..(wd * 2.2 * flap / 0.45) as i32 {
                        let r = wd * 0.8 + m as f32 * 0.45;
                        let back = m as f32 * 0.3;
                        let (px, py) = ((x + nx * r * side - dx * back).floor() as i32, (y + ny * r * side - dy * back).floor() as i32);
                        for q in 0..2 {
                            let (qx, qy) = (px - (dx * q as f32).round() as i32, py - (dy * q as f32).round() as i32);
                            if qx < 0 || qy < 0 || qx as usize >= w || qy as usize >= hp || self.pad[qy as usize * w + qx as usize] {
                                continue;
                            }
                            let b = self.st.px_get(g, qx, qy).unwrap_or(fin);
                            self.st.px(g, qx, qy, color::lerp(b, fin, 0.4));
                        }
                    }
                }
            }
            x -= dx * step;
            y -= dy * step;
        }
    }
}

// ===========================================================================
// Bambusowy las
// ===========================================================================

const BB_SLOTS: &[ColorSlot] = &[
    ColorSlot { id: "near", name: "Near bamboo", default: 0x2C4426 },
    ColorSlot { id: "far", name: "Distant bamboo", default: 0x111C15 },
    ColorSlot { id: "leaves", name: "Leaves", default: 0x34502C },
    ColorSlot { id: "light", name: "Moonlight", default: 0x9AA8BC },
    ColorSlot { id: "bg", name: "Background", default: 0x020403 },
];

#[derive(Clone, Copy, Default)]
struct Stalk {
    x: f32,
    w: f32,
    z: u8,
    lean: f32,
    amp: f32,
    ph: f32,
    node: f32,
    noff: f32,
    col: u32,
    rim: u32,
    dark: u32,
}

#[derive(Clone, Copy, Default)]
struct Leaf {
    /// Indeks pędu, wysokość zaczepienia (wiersz), kierunek (-1/1), kąt, długość.
    stalk: u16,
    y: f32,
    dir: f32,
    ang: f32,
    len: f32,
    ph: f32,
}

#[derive(Clone, Copy, Default)]
struct Fall {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    ph: f32,
    spin: f32,
}

struct Bamboo {
    col: [u32; 5],
    st: Stage,
    stalks: Vec<Stalk>,
    leaves: Vec<Leaf>,
    falls: Vec<Fall>,
    motes: Vec<Mote>,
    ground: usize,
    leaf_c: [u32; 3],
}

impl Bamboo {
    fn new() -> Bamboo {
        Bamboo { col: defaults(BB_SLOTS), st: Stage::new(), stalks: Vec::new(), leaves: Vec::new(), falls: Vec::new(), motes: Vec::new(), ground: 0, leaf_c: [0; 3] }
    }

    /// Przesunięcie pędu w wierszu `y` (kołysanie rośnie ku górze).
    #[inline]
    fn sway(&self, s: &Stalk, y: f32, t: f32, gust: f32) -> f32 {
        let h = ((self.ground as f32 - y) / self.ground.max(1) as f32).clamp(0.0, 1.3);
        let base = s.x + s.lean * h * self.ground as f32;
        if s.amp == 0.0 {
            return base;
        }
        let w = (t * 0.85 + s.ph).sin() + 0.35 * (t * 1.9 + s.ph * 1.7).sin();
        base + (s.amp * w + gust * s.amp * 1.5) * h.powf(1.6)
    }

    /// Jeden wiersz pędu: ▐ █ ▌ z dokładnością do pół komórki, kolanka co `node` wierszy.
    fn row(st: &mut Stage, g: &mut Grid, s: &Stalk, y: i32, xc: f32, to_base: bool) {
        let nodef = ((y as f32 + s.noff) / s.node).fract();
        let is_node = nodef < 1.0 / s.node;
        let below = !is_node && nodef < 2.0 / s.node;
        let half = s.w * 0.5 + if is_node { 0.3 } else { 0.0 };
        let (xl, xr) = (xc - half, xc + half);
        for i in xl.floor() as i32..xr.ceil() as i32 {
            let cov = xr.min(i as f32 + 1.0) - xl.max(i as f32);
            if cov < 0.3 {
                continue;
            }
            let Some(k) = st.idx(i, y) else { continue };
            let u = ((i as f32 + 0.5 - xl) / (xr - xl)).clamp(0.0, 1.0);
            // walec oświetlony z prawej: ciemny lewy brzeg, jasna krawędź po prawej
            let c = if u > 0.78 {
                s.rim
            } else if u < 0.2 {
                s.dark
            } else if below {
                color::lerp(s.col, s.rim, 0.25)
            } else {
                s.col
            };
            let under_c = under(if to_base { st.base[k] } else { g.cells[k] });
            let cell = if cov >= 0.7 {
                if is_node {
                    Cell::new('▄', s.dark, c)
                } else {
                    Cell::new('█', c, c)
                }
            } else if xr < i as f32 + 0.8 {
                Cell::new('▌', c, under_c)
            } else {
                Cell::new('▐', c, under_c)
            };
            if to_base {
                st.base[k] = cell;
            } else {
                st.touch(k);
                g.cells[k] = cell;
            }
        }
    }

    /// Liść: wąski, zwisający pasek pikseli (grubszy w środku).
    fn leaf(st: &mut Stage, g: &mut Grid, x0: f32, py0: f32, dir: f32, ang: f32, len: f32, c: [u32; 3], to_base: bool) {
        // cienka kreska: 1 piksel na końcach, 2 w środku (spód liścia ciemniejszy)
        let n = (len / 0.5) as i32;
        let (mut x, mut py) = (x0, py0);
        for i in 0..=n {
            let s = i as f32 / n.max(1) as f32;
            let a = ang + s * s * 0.6;
            let (dx, dy) = (dir * a.cos(), a.sin());
            x += dx * len / n.max(1) as f32;
            py += dy * len / n.max(1) as f32;
            let thick = s > 0.15 && s < 0.7;
            for j in 0..=(thick as i32) {
                let (px, pyy) = if dy.abs() < 0.7 { (x.round() as i32, py.round() as i32 + j) } else { (x.round() as i32 + j * dir.signum() as i32, py.round() as i32) };
                let col = if j == 1 { c[0] } else if s > 0.8 { c[0] } else if s < 0.4 { c[2] } else { c[1] };
                if to_base {
                    if let Some(k) = st.idx(px, pyy.div_euclid(2)) {
                        let (mut t, mut b) = halves(st.base[k]);
                        if pyy & 1 == 0 {
                            t = col;
                        } else {
                            b = col;
                        }
                        st.base[k] = hb(t, b);
                    }
                } else {
                    st.px(g, px, pyy, col);
                }
            }
        }
    }
}

impl Effect for Bamboo {
    fn colors(&self) -> &'static [ColorSlot] {
        BB_SLOTS
    }

    fn set_colors(&mut self, c: &[u32]) {
        copy_colors(&mut self.col, c);
    }

    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (cols, rows) = (g.cols, g.rows);
        let [near, far, leaves, lightc, bg] = self.col;
        let (wf, hf) = (cols as f32, rows as f32);
        self.st.reset(cols, rows, sp(bg));
        self.ground = ((hf * 0.93) as usize).clamp(1, rows);
        let sc = (wf / 240.0).max(0.15);

        // 1. Tło: ciemność, smugi księżycowego światła po skosie, mgiełka przy ziemi
        for y in 0..rows {
            for x in 0..cols {
                let (fx, fy) = (x as f32, y as f32 * ASPECT);
                let band = ((fx * 0.8 + fy * 0.55) / (wf * 0.045)).sin() * 0.5 + 0.5;
                let n = noise2(fx * 0.015 + fy * 0.01, 0.5, 81);
                let ray = (band.powi(6) * sstep(0.45, 0.85, n)) * (1.0 - y as f32 / hf * 0.6);
                let mist = sstep(0.6, 1.0, y as f32 / hf) * 0.05;
                // poświata księżyca zza bambusów (prawa góra)
                let (gx, gy) = ((fx - wf * 0.68) / (wf * 0.32), (fy - hf * ASPECT * 0.12) / (wf * 0.25));
                let moon = (-(gx * gx + gy * gy)).exp() * 0.16;
                let c = color::lerp(bg, lightc, ray * 0.07 + mist + moon);
                self.st.base[y * cols + x] = sp(c);
            }
        }
        // ziemia
        for y in self.ground..rows {
            for x in 0..cols {
                let k = y * cols + x;
                let c = color::lerp(bg, far, 0.35 + 0.1 * noise2(x as f32 * 0.2, y as f32, 3));
                let h = hash2(x as i32, y as i32 + 77);
                self.st.base[k] = if h % 4 == 0 { Cell::new(['\'', ',', '"', '`'][(h >> 8) as usize % 4], color::lerp(c, leaves, 0.35), c) } else { sp(c) };
            }
        }

        // 2. Pędy w czterech warstwach głębi
        self.stalks.clear();
        let mut rng = Rng::new(0xBA4B00);
        let layers = [(0u8, 34.0f32, 0.55f32, 0.9f32), (1, 18.0, 1.3, 2.0), (2, 9.0, 2.4, 3.4), (3, 5.0, 4.2, 6.0)];
        for &(z, cnt, w0, w1) in &layers {
            let n = (cnt * wf / 240.0).round().max(1.0) as usize;
            for i in 0..n {
                let x = (i as f32 + rng.range(0.15, 0.85)) / n as f32 * (wf + 8.0) - 4.0;
                let w = rng.range(w0, w1) * sc.max(0.4);
                let d = z as f32 / 3.0;
                let colz = match z {
                    0 => color::lerp(bg, far, 0.45),
                    1 => color::lerp(bg, far, 0.9),
                    2 => color::lerp(far, near, 0.45),
                    _ => near,
                };
                let rimz = color::lerp(colz, lightc, 0.12 + 0.25 * d);
                let darkz = color::lerp(bg, colz, 0.55);
                self.stalks.push(Stalk {
                    x,
                    w,
                    z,
                    lean: rng.range(-0.04, 0.04),
                    amp: if z >= 3 { rng.range(0.7, 1.2) } else { 0.0 },
                    ph: rng.range(0.0, TAU),
                    node: rng.range(7.0, 11.0) * (0.6 + 0.4 * d) * (hf / 65.0).max(0.4),
                    noff: rng.range(0.0, 10.0),
                    col: colz,
                    rim: rimz,
                    dark: darkz,
                });
            }
        }
        // statyczne warstwy dalekie do tła
        for i in 0..self.stalks.len() {
            let s = self.stalks[i];
            if s.z >= 2 {
                continue;
            }
            for y in 0..self.ground as i32 {
                let xc = self.sway(&s, y as f32, 0.0, 0.0);
                Self::row(&mut self.st, g, &s, y, xc, true);
            }
        }
        // liście: dalekie w tle, bliskie ruchome
        self.leaf_c = [color::lerp(bg, leaves, 0.55), leaves, color::lerp(leaves, lightc, 0.2)];
        self.leaves.clear();
        for (si, s) in self.stalks.iter().enumerate() {
            if s.z == 0 {
                continue;
            }
            let nl = match s.z {
                1 => 2,
                2 => 4,
                _ => 6,
            };
            for _ in 0..nl {
                let y = rng.range(0.03, 0.5) * self.ground as f32;
                let dir = if rng.chance(0.5) { -1.0 } else { 1.0 };
                let cnt = 2 + rng.below(2);
                for j in 0..cnt {
                    self.leaves.push(Leaf {
                        stalk: si as u16,
                        y: y + j as f32 * 0.4,
                        dir,
                        ang: rng.range(0.05, 0.35) + j as f32 * 0.28,
                        len: rng.range(10.0, 17.0) * sc.max(0.4) * (0.5 + 0.2 * s.z as f32),
                        ph: rng.range(0.0, TAU),
                    });
                }
            }
        }
        // pędy i liście warstw 1–2 są nieruchome: rysujemy je raz, warstwa po warstwie
        for z in 1..=2u8 {
            if z == 2 {
                for i in 0..self.stalks.len() {
                    let s = self.stalks[i];
                    if s.z == 2 {
                        for y in 0..self.ground as i32 {
                            let xc = self.sway(&s, y as f32, 0.0, 0.0);
                            Self::row(&mut self.st, g, &s, y, xc, true);
                        }
                    }
                }
            }
            for l in self.leaves.clone() {
                let s = self.stalks[l.stalk as usize];
                if s.z != z {
                    continue;
                }
                let xc = self.sway(&s, l.y, 0.0, 0.0);
                let dim = if z == 1 {
                    [color::lerp(bg, far, 0.6), color::lerp(bg, far, 1.0), color::lerp(far, lightc, 0.1)]
                } else {
                    [color::lerp(far, leaves, 0.3), color::lerp(far, leaves, 0.55), color::lerp(color::lerp(far, leaves, 0.55), lightc, 0.12)]
                };
                Self::leaf(&mut self.st, g, xc + l.dir * s.w * 0.5, l.y * 2.0, l.dir, l.ang, l.len * if z == 1 { 0.8 } else { 1.0 }, dim, true);
            }
        }

        // 3. Spadające liście i drobinki światła
        let nf = ((cols * rows) as f32 / 2600.0).clamp(1.0, 12.0) as usize;
        self.falls = (0..nf).map(|_| Fall { x: cx.rng.range(0.0, wf), y: cx.rng.range(-hf, hf), vx: cx.rng.range(0.3, 1.2), vy: cx.rng.range(0.8, 1.6), ph: cx.rng.range(0.0, TAU), spin: cx.rng.range(1.0, 2.5) }).collect();
        let nm = ((cols * rows) as f32 / 1100.0).clamp(2.0, 30.0) as usize;
        self.motes = (0..nm)
            .map(|_| Mote { x: cx.rng.range(0.0, wf), y: cx.rng.range(0.0, hf), vy: cx.rng.range(-0.15, 0.15), ph: cx.rng.range(0.0, TAU), age: 0.0, life: cx.rng.range(0.4, 1.0) })
            .collect();
        self.st.show(g);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        if g.cols != self.st.cols || g.rows != self.st.rows {
            self.init(g, cx);
            return;
        }
        let (t, dt) = (cx.t, cx.dt);
        let [_, _, leaves, lightc, bg] = self.col;
        let (wf, hf) = (self.st.cols as f32, self.st.rows as f32);
        self.st.begin(g);
        let gust = (noise2(t * 0.15, 1.5, 83) - 0.45) * 1.2;

        // Bliskie pędy kołyszą się; rysowane od dalszych
        for z in 3..=3u8 {
            for i in 0..self.stalks.len() {
                let s = self.stalks[i];
                if s.z != z {
                    continue;
                }
                for y in 0..self.ground as i32 {
                    let xc = self.sway(&s, y as f32, t, gust);
                    Self::row(&mut self.st, g, &s, y, xc, false);
                }
            }
            for li in 0..self.leaves.len() {
                let l = self.leaves[li];
                let s = self.stalks[l.stalk as usize];
                if s.z != z {
                    continue;
                }
                let xc = self.sway(&s, l.y, t, gust);
                let flutter = 0.06 * (t * 1.7 + l.ph).sin() + gust * 0.1 * l.dir;
                let c = self.leaf_c;
                Self::leaf(&mut self.st, g, xc + l.dir * s.w * 0.5, l.y * 2.0, l.dir, l.ang + flutter, l.len, c, false);
            }
        }

        // Spadające liście (obracają się w locie)
        let fc = color::lerp(bg, leaves, 0.7);
        for f in self.falls.iter_mut() {
            f.ph += f.spin * dt;
            f.x += (f.vx + f.ph.sin() * 0.8 + gust) * dt;
            f.y += (f.vy + f.ph.cos() * 0.3) * dt;
            if f.y > hf || f.x > wf + 2.0 {
                f.x = cx.rng.range(-5.0, wf * 0.9);
                f.y = -1.0;
            }
            const CH: [char; 4] = ['-', '\\', '|', '/'];
            let ch = CH[((f.ph / (PI / 4.0)).rem_euclid(4.0)) as usize % 4];
            self.st.ch(g, f.x.round() as i32, f.y.round() as i32, ch, fc);
        }

        // Drobinki w świetle księżyca
        for m in self.motes.iter_mut() {
            m.ph += dt * 0.5;
            m.x += (0.25 + 0.3 * m.ph.sin()) * dt;
            m.y += m.vy * dt + (m.ph * 1.3).cos() * 0.1 * dt;
            if m.x > wf + 1.0 {
                m.x = -1.0;
            }
            if m.y < 0.0 || m.y > hf {
                m.y = cx.rng.range(0.0, hf);
            }
            let b = quant(m.life * (0.5 + 0.5 * (t * 0.8 + m.ph * 3.0).sin()), 5);
            if b < 0.15 {
                continue;
            }
            let ch = if b > 0.7 { '∙' } else { '·' };
            self.st.ch(g, m.x.round() as i32, m.y.round() as i32, ch, color::lerp(bg, lightc, b * 0.7));
        }
        self.st.end();
    }
}

// ===========================================================================
// Lampiony na wodzie
// ===========================================================================

const LN_SLOTS: &[ColorSlot] = &[
    ColorSlot { id: "lantern", name: "Lanterns", default: 0xD8742A },
    ColorSlot { id: "flame", name: "Flame", default: 0xFFD486 },
    ColorSlot { id: "sky", name: "Sky", default: 0x0C1024 },
    ColorSlot { id: "water", name: "Water", default: 0x04070E },
    ColorSlot { id: "shore", name: "Shore", default: 0x07080D },
    ColorSlot { id: "bg", name: "Background", default: 0x020306 },
];

#[derive(Clone, Copy, Default)]
struct Lantern {
    x: f32,
    z: f32,
    /// Wysokość nad wodą (piksele); dla pływających 0.
    alt: f32,
    vx: f32,
    vy: f32,
    ph: f32,
    float: bool,
}

struct Lanterns {
    col: [u32; 6],
    st: Stage,
    stars: Stars,
    v: Vec<Lantern>,
    hor: f32,
    sc: f32,
    pal: [u32; 12],
}

impl Lanterns {
    fn new() -> Lanterns {
        Lanterns { col: defaults(LN_SLOTS), st: Stage::new(), stars: Stars::new(), v: Vec::new(), hor: 0.0, sc: 1.0, pal: [0; 12] }
    }

    /// Wiersz (w pikselach) punktu na wodzie dla głębi z (0 – horyzont, 1 – przód).
    #[inline]
    fn water_py(&self, z: f32) -> f32 {
        let hp = (self.st.rows * 2) as f32;
        self.hor + (hp - self.hor) * (0.04 + 0.96 * z.powf(1.4))
    }

    #[inline]
    fn size(&self, z: f32) -> f32 {
        (1.4 + 10.0 * z.powf(1.3)) * self.sc
    }

    fn spawn(&self, l: &mut Lantern, rng: &mut Rng, fresh: bool) {
        let w = self.st.cols as f32;
        l.z = if l.float { rng.range(0.15, 1.0) } else { rng.f32().powf(1.6) };
        l.x = rng.range(-4.0, w + 4.0);
        l.ph = rng.range(0.0, 100.0);
        if l.float {
            l.alt = 0.0;
            l.vx = (0.25 + 0.9 * l.z) * self.sc.max(0.3);
            l.vy = 0.0;
            if !fresh {
                l.x = -self.size(l.z) - 2.0;
            }
        } else {
            l.vx = rng.range(-0.15, 0.25);
            l.vy = (0.7 + 2.6 * l.z) * self.sc.max(0.3);
            l.alt = if fresh { rng.range(0.0, self.water_py(l.z)) } else { 0.0 };
        }
    }
}

impl Effect for Lanterns {
    fn colors(&self) -> &'static [ColorSlot] {
        LN_SLOTS
    }

    fn set_colors(&mut self, c: &[u32]) {
        copy_colors(&mut self.col, c);
    }

    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (cols, rows) = (g.cols, g.rows);
        let [lantern, flame, sky, water, shore, bg] = self.col;
        let (w, hp) = (cols, rows * 2);
        let (wf, hpf) = (w as f32, hp as f32);
        self.st.reset(cols, rows, sp(bg));
        self.sc = (wf / 240.0).min(hpf / 130.0 * 1.2).max(0.1);
        let sc = self.sc;
        let hor = (hpf * 0.58).round();
        self.hor = hor;
        self.pal = pal(color::lerp(bg, lantern, 0.3), color::lerp(lantern, flame, 0.55));

        // 1. Niebo, brzeg z pagodą, woda
        let mut img = Img::new(w, hp, bg);
        for y in 0..hp {
            let fy = y as f32;
            let c = if fy < hor {
                color::lerp(bg, sky, (fy / hor).powf(2.2))
            } else {
                color::lerp(color::lerp(water, sky, 0.25), water, ((fy - hor) / (hpf - hor).max(1.0)).powf(0.5))
            };
            for x in 0..w {
                img.c[y * w + x] = c;
            }
        }
        let hill = |x: f32| (1.5 + 7.0 * fbm(x * 0.025, 1.7, 3, 91) + 5.0 * sstep(0.55, 0.95, x / wf)) * sc;
        let px0 = wf * 0.2;
        let lights = color::lerp(bg, lantern, 0.55);
        // pagoda: 5 kondygnacji z wysuniętymi dachami (test piksela)
        let pagoda = |dx: f32, hy: f32| -> bool {
            let dx = dx.abs();
            if hy < 0.0 {
                return false;
            }
            if dx < 0.5 * sc.max(1.0) && hy < 29.0 * sc {
                return true;
            }
            for tier in 0..5 {
                let tw = (9.5 - tier as f32 * 1.5) * sc;
                let y0 = (3.5 + tier as f32 * 4.3) * sc;
                // dach: cienki, lekko wznoszący się ku środkowi i podwinięty na końcach
                let roof = 1.1 * sc + (1.0 - dx / tw).max(0.0) * 1.3 * sc;
                let lift = if dx > tw * 0.8 { (dx - tw * 0.8) / (tw * 0.2) * 0.7 * sc } else { 0.0 };
                if dx < tw && hy >= y0 + lift && hy < y0 + lift + roof {
                    return true;
                }
                // ściana pod dachem
                let wall0 = if tier == 0 { 0.0 } else { (3.5 + (tier - 1) as f32 * 4.3) * sc + 1.0 * sc };
                if dx < tw * 0.58 && hy >= wall0 && hy < y0 {
                    return true;
                }
            }
            false
        };
        for x in 0..w {
            let fx = x as f32;
            let h = hill(fx);
            for y in 0..(hor as usize).min(hp) {
                let hy = hor - y as f32 - 0.5;
                if hy < h || pagoda(fx + 0.5 - px0, hy) {
                    img.c[y * w + x] = shore;
                    // odbicie brzegu w wodzie (ciemniejsze)
                    let ry = (2.0 * hor - y as f32 - 1.0) as usize;
                    if ry < hp {
                        img.c[ry * w + x] = color::lerp(img.c[ry * w + x], shore, 0.6);
                    }
                }
            }
        }
        // okienka pagody i domów
        let mut rng = Rng::new(0x1A47);
        for tier in 0..4 {
            let y = (hor - (1.8 + tier as f32 * 4.3) * sc) as i32;
            for k in -1..=1 {
                if rng.chance(0.35) {
                    img.set((px0 + k as f32 * 2.0 * sc).round() as i32, y, lights);
                }
            }
        }
        for _ in 0..(6.0 * wf / 240.0) as usize {
            let x = rng.range(0.35, 0.95) * wf;
            let y = hor - rng.range(1.0, hill(x) * 0.6);
            img.set(x as i32, y as i32, color::lerp(bg, lantern, 0.35));
        }
        for y in 0..rows {
            for x in 0..cols {
                self.st.base[y * cols + x] = img.cell(x, y);
            }
        }
        // drobne zmarszczki na wodzie
        let wr = (hor / 2.0).ceil() as usize;
        for y in wr..rows {
            for x in 0..cols {
                let h = hash2(x as i32, y as i32 * 3 + 1);
                if h % 19 == 0 {
                    let k = y * cols + x;
                    let b = under(self.st.base[k]);
                    self.st.base[k] = Cell::new(if h % 2 == 0 { '─' } else { '-' }, color::lerp(b, sky, 0.6), b);
                }
            }
        }
        let n = (cols * rows / 70).max(3);
        let starc = color::lerp(sky, flame, 0.55);
        let horr = wr as f32;
        self.stars.init(&mut self.st, &mut cx.rng, n, starc, |_, y| if (y as f32) < horr - 3.0 { 1.0 - y as f32 / horr * 0.7 } else { 0.0 });

        // 2. Lampiony: unoszące się w niebo i płynące po wodzie
        let area = (wf * hpf / (240.0 * 130.0)).sqrt();
        let ns = (17.0 * area).clamp(2.0, 60.0) as usize;
        let nf = (8.0 * area).clamp(1.0, 30.0) as usize;
        let mut v: Vec<Lantern> = (0..ns + nf).map(|i| Lantern { float: i >= ns, ..Default::default() }).collect();
        for l in v.iter_mut() {
            self.spawn(l, &mut cx.rng, true);
        }
        // od najdalszych do najbliższych (stała kolejność rysowania)
        v.sort_by(|a, b| a.z.partial_cmp(&b.z).unwrap_or(std::cmp::Ordering::Equal));
        self.v = v;
        self.st.show(g);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        if g.cols != self.st.cols || g.rows != self.st.rows {
            self.init(g, cx);
            return;
        }
        let (t, dt) = (cx.t, cx.dt);
        let [lantern, flame, _, water, _, bg] = self.col;
        let (w, hp) = (self.st.cols, self.st.rows * 2);
        let (wf, hpf) = (w as f32, hp as f32);
        self.st.begin(g);
        self.stars.step(&mut self.st, g, t);

        let mut v = std::mem::take(&mut self.v);
        for l in v.iter_mut() {
            l.x += (l.vx + if l.float { 0.0 } else { (t * 0.3 + l.ph).sin() * 0.12 }) * dt;
            l.alt += l.vy * dt;
            let s = self.size(l.z);
            let top = self.water_py(l.z) - l.alt - s;
            if top < -s - 2.0 || l.x > wf + s + 4.0 || l.x < -s - 6.0 {
                let z = l.z;
                self.spawn(l, &mut cx.rng, false);
                if !l.float {
                    l.z = z;
                    l.vy = (0.7 + 2.6 * z) * self.sc.max(0.3);
                }
            }
        }

        // 1. Odbicia w wodzie (pionowe, rozedrgane smugi)
        for l in v.iter() {
            let s = self.size(l.z);
            let wy = self.water_py(l.z);
            let fl = 0.8 + 0.2 * noise2(t * 2.0, l.ph, 95);
            let ry0 = wy + l.alt + if l.float { 0.0 } else { s * 0.3 };
            let len = (s * 1.6 + 2.0).min(hpf - ry0);
            let n = (len / 2.0) as i32;
            for i in 0..n.max(0) {
                let py = ry0 + i as f32 * 2.0;
                if py < self.hor + 1.0 || py >= hpf {
                    continue;
                }
                let y = (py / 2.0) as i32;
                let fade = (1.0 - i as f32 / n.max(1) as f32).powf(0.7) * fl * (0.45 + 0.45 * l.z);
                let wob = (t * 1.6 + py * 0.9 + l.ph).sin() * (0.4 + 0.12 * i as f32) * s.min(6.0) * 0.25;
                let half = (s * 0.32 * (1.0 - 0.4 * i as f32 / n.max(1) as f32)).max(0.5);
                let c = color::lerp(water, color::lerp(lantern, flame, 0.3), quant(fade, 8));
                for x in (l.x + wob - half).round() as i32..=(l.x + wob + half).round() as i32 {
                    if (hash2(x, y + (t * 3.0) as i32) & 3) == 0 {
                        continue;
                    }
                    self.st.ch(g, x, y, if i % 2 == 0 { '─' } else { '~' }, c);
                }
            }
        }

        // 2. Poświata wokół lampionów
        let glow_c = color::lerp(lantern, flame, 0.45);
        for l in v.iter() {
            let s = self.size(l.z);
            if s < 2.5 {
                continue;
            }
            let (cxp, cyp) = (l.x, self.water_py(l.z) - l.alt - s * 0.45);
            let fl = 0.85 + 0.15 * noise2(t * 2.0, l.ph, 95);
            let rg = s * 1.7;
            let (y0, y1) = (((cyp - rg) / 2.0).floor() as i32, ((cyp + rg) / 2.0).ceil() as i32);
            let (x0, x1) = ((cxp - rg).floor() as i32, (cxp + rg).ceil() as i32);
            for y in y0..=y1 {
                for x in x0..=x1 {
                    let (dx, dy) = ((x as f32 + 0.5 - cxp) / rg, (y as f32 * 2.0 + 1.0 - cyp) / rg);
                    let d2 = dx * dx + dy * dy;
                    if d2 > 1.0 {
                        continue;
                    }
                    // drobne stopnie przy słabym świetle – bez wyraźnej krawędzi
                    let a = quant((-d2 * 4.0).exp() * fl * (0.5 + 0.5 * l.z), 16) * 0.22;
                    if a > 0.0 {
                        self.st.glow(g, x, y, glow_c, a);
                    }
                }
            }
        }

        // 3. Lampiony
        for l in v.iter() {
            let s = self.size(l.z);
            let wy = self.water_py(l.z);
            let fl = quant(0.82 + 0.18 * noise2(t * 2.5, l.ph, 95), 4);
            if s < 2.6 {
                // daleki lampion: jeden świecący punkt
                let (x, y) = (l.x.round() as i32, ((wy - l.alt - 1.0) / 2.0) as i32);
                let ch = if s < 1.9 { '·' } else { '•' };
                self.st.ch(g, x, y, ch, color::lerp(lantern, flame, 0.4 * fl));
                continue;
            }
            let (hw, top) = if l.float { (s * 0.6, wy - s * 0.8 + (t * 1.1 + l.ph).sin() * 0.3) } else { (s * 0.38, wy - l.alt - s) };
            let hgt = if l.float { s * 0.8 } else { s };
            for py in top.floor() as i32..=(top + hgt).ceil() as i32 {
                let vv = (py as f32 + 0.5 - top) / hgt;
                if !(0.0..=1.0).contains(&vv) {
                    continue;
                }
                for px in (l.x - hw - 1.0).floor() as i32..=(l.x + hw + 1.0).ceil() as i32 {
                    let u = (px as f32 + 0.5 - l.x) / hw;
                    let c = if l.float {
                        // tōrō: papierowa skrzynka na ciemnej podstawie
                        if u.abs() > 1.0 {
                            continue;
                        }
                        if vv > 0.82 {
                            color::lerp(bg, lantern, 0.25)
                        } else if vv < 0.1 || u.abs() > 0.86 || u.abs() < 0.08 {
                            color::lerp(bg, lantern, 0.45)
                        } else {
                            let b = (0.55 + 0.45 * (vv / 0.82)) * (1.0 - 0.25 * u.abs()) * fl;
                            self.pal[lvl(b, 12)]
                        }
                    } else {
                        // lampion niebny: zaokrąglona góra, płomień u dołu
                        let mut half = 0.8 + 0.2 * (vv * PI).sin();
                        if vv < 0.18 {
                            half *= (vv / 0.18).sqrt();
                        }
                        if u.abs() > half {
                            continue;
                        }
                        let fx = u.abs() < 0.3 && (vv - 0.86).abs() < 0.09;
                        if fx {
                            color::lerp(flame, 0xFFFFFF, 0.15 * fl)
                        } else if vv > 0.95 {
                            color::lerp(bg, lantern, 0.35)
                        } else {
                            let rib = ((u * 2.0).fract() - 0.5).abs() < 0.08;
                            let b = (0.35 + 0.65 * vv.powf(1.3) + 0.15 * (1.0 - u.abs())) * fl * if rib { 0.82 } else { 1.0 };
                            self.pal[lvl(b, 12)]
                        }
                    };
                    self.st.px(g, px, py, c);
                }
            }
        }
        self.v = v;
        self.st.end();
    }
}

// ===========================================================================
// Brama torii we mgle
// ===========================================================================

const TM_SLOTS: &[ColorSlot] = &[
    ColorSlot { id: "torii", name: "Torii gate", default: 0x9C2A1C },
    ColorSlot { id: "mist", name: "Mist", default: 0x5C6474 },
    ColorSlot { id: "mount", name: "Mountains", default: 0x161C26 },
    ColorSlot { id: "lamp", name: "Lantern glow", default: 0xE89A48 },
    ColorSlot { id: "stone", name: "Stone", default: 0x34353A },
    ColorSlot { id: "bg", name: "Background", default: 0x030406 },
];

/// Komórka w pasie mgły.
#[derive(Clone, Copy)]
struct MistCell {
    k: u32,
    x: f32,
    y: f32,
    w: f32,
    lvl: u8,
}

struct ToriiMist {
    col: [u32; 6],
    tick: u32,
    st: Stage,
    stars: Stars,
    /// Scena bez mgły.
    scene: Vec<Cell>,
    mist: Vec<MistCell>,
    tex: Tex,
    /// Okienka latarni: (x, y komórki, siła poświaty, faza).
    lamps: Vec<(i32, i32, f32, f32)>,
    leaves: Vec<Petal>,
}

impl ToriiMist {
    fn new() -> ToriiMist {
        ToriiMist { col: defaults(TM_SLOTS), tick: 0, st: Stage::new(), stars: Stars::new(), scene: Vec::new(), mist: Vec::new(), tex: Tex::empty(), lamps: Vec::new(), leaves: Vec::new() }
    }

    /// Kamienna latarnia (tōrō) w pikselach; zwraca położenie okienka.
    fn toro(img: &mut Img, cxp: f32, by: f32, h: f32, stone: u32, dark: u32, lit: u32) -> (f32, f32) {
        let u = h / 20.0;
        // (y od dołu w jednostkach, pół-szerokość)
        let parts: [(f32, f32, f32); 7] = [
            (0.0, 1.6, 4.2),  // podstawa
            (1.6, 8.5, 1.1),  // słup
            (8.5, 10.0, 3.4), // półka
            (10.0, 14.0, 2.6), // komora ognia
            (14.0, 15.2, 5.2), // dach
            (15.2, 17.2, 3.0), // górna część dachu
            (17.2, 19.5, 0.9), // kula
        ];
        for py in (by - h - 1.0).floor() as i32..=by.ceil() as i32 {
            let hy = (by - py as f32 - 0.5) / u;
            for (i, &(y0, y1, hw)) in parts.iter().enumerate() {
                if hy < y0 || hy >= y1 {
                    continue;
                }
                let mut hw = hw;
                if i == 4 {
                    // dach podwinięty na rogach
                    hw *= 1.0 - (hy - y0) / (y1 - y0) * 0.15;
                } else if i == 5 {
                    hw *= 1.0 - (hy - y0) / (y1 - y0) * 0.7;
                } else if i == 6 {
                    hw *= (1.0 - ((hy - y0) / (y1 - y0) * 2.0 - 1.0).powi(2)).max(0.0).sqrt();
                }
                let hwp = hw * u;
                for px in (cxp - hwp - 1.0).floor() as i32..=(cxp + hwp + 1.0).ceil() as i32 {
                    let dx = px as f32 + 0.5 - cxp;
                    if dx.abs() > hwp {
                        continue;
                    }
                    let side = dx / hwp.max(0.1);
                    let c = if i == 3 && side.abs() < 0.55 && hy > 10.6 && hy < 13.4 {
                        lit
                    } else if side > 0.35 {
                        color::lerp(stone, dark, 0.2)
                    } else if side < -0.5 {
                        dark
                    } else {
                        stone
                    };
                    img.set(px, py, c);
                }
                break;
            }
        }
        (cxp, by - 12.0 * u)
    }
}

impl Effect for ToriiMist {
    fn colors(&self) -> &'static [ColorSlot] {
        TM_SLOTS
    }

    fn set_colors(&mut self, c: &[u32]) {
        copy_colors(&mut self.col, c);
    }

    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (cols, rows) = (g.cols, g.rows);
        let [torii, mist, mount, lamp, stone, bg] = self.col;
        let (w, hp) = (cols, rows * 2);
        let (wf, hpf) = (w as f32, hp as f32);
        self.st.reset(cols, rows, sp(bg));
        self.tex = Tex::new(256, 64, 10, 4, 4, 113);
        let sc = (wf / 240.0).min(hpf / 130.0 * 1.2).max(0.1);
        let gy = hpf * 0.8; // linia gruntu pod bramą

        // 1. Niebo, blady księżyc za mgłą
        let mut img = Img::new(w, hp, bg);
        let (mxp, myp, mr) = (wf * 0.77, hpf * 0.15, 10.0 * sc.max(0.3));
        let moonc = color::lerp(mist, 0xFFFFFF, 0.35);
        for y in 0..hp {
            for x in 0..w {
                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                let mut c = color::lerp(bg, mist, 0.12 * (fy / gy).clamp(0.0, 1.0).powi(2));
                let d = ((fx - mxp).powi(2) + (fy - myp).powi(2)).sqrt() / mr;
                if d < 1.0 {
                    let tone = 0.75 + 0.25 * fbm(fx * 0.15, fy * 0.15, 3, 7);
                    c = color::lerp(c, moonc, 0.55 * tone * sstep(1.0, 0.85, d));
                } else {
                    c = color::lerp(c, moonc, 0.1 * (-(d - 1.0) * 1.6).exp());
                }
                img.c[y * w + x] = c;
            }
        }
        // 2. Góry: trzy warstwy, dalsze jaśniejsze (powietrze)
        let layers = [(0.5f32, 0.3f32, 0.45f32, 121), (0.58, 0.2, 0.25, 122), (0.66, 0.12, 0.08, 123)];
        for &(base, amp, fade, seed) in &layers {
            let c = color::lerp(color::lerp(bg, mount, 0.85), mist, fade * 0.55);
            let px = [0.18f32, 0.78, 0.45][(seed - 121) as usize];
            for x in 0..w {
                let fx = x as f32;
                // grzbiety: ostre szczyty (|szum|) + jeden główny wierzchołek w każdej warstwie
                let n = fbm(fx * 0.02 + seed as f32 * 3.1, 0.3, 4, seed);
                let ridge = (1.0 - (n * 2.0 - 1.0).abs()).powf(1.5) * 0.55;
                let peak = (1.0 - ((fx / wf - px) * 2.6).abs()).max(0.0).powf(1.4) * 0.6;
                let top = hpf * (base - amp * (ridge + peak).clamp(0.0, 1.5));
                for y in (top.max(0.0) as usize)..(gy as usize).min(hp) {
                    img.c[y * w + x] = c;
                }
            }
        }
        // 3. Grunt i ścieżka z płyt w perspektywie
        let gc = color::lerp(bg, mount, 0.5);
        let path = color::lerp(bg, stone, 0.6);
        let path_d = color::lerp(bg, stone, 0.35);
        for y in (gy as usize).min(hp)..hp {
            let t = (y as f32 - gy) / (hpf - gy).max(1.0);
            let half = (2.0 + t * 26.0) * sc;
            for x in 0..w {
                let dx = (x as f32 + 0.5 - wf * 0.5).abs();
                let c = if dx < half {
                    // spoiny między płytami
                    let row = ((t * 6.0).powf(1.5) * 3.0).fract();
                    if row < 0.12 {
                        path_d
                    } else {
                        path
                    }
                } else {
                    color::lerp(gc, bg, t * 0.5)
                };
                img.c[y * w + x] = c;
            }
        }

        // 4. Brama torii
        let cxp = wf * 0.5;
        let span = 31.0 * sc.max(0.25);
        let pw = 2.6 * sc.max(0.4);
        let top = gy - hpf * 0.52;
        let lit = color::lerp(torii, mist, 0.18);
        let dark = color::lerp(bg, torii, 0.55);
        let black = color::lerp(bg, torii, 0.12);
        let kas_h = 2.4 * sc.max(0.4);
        let kas_half = span + 21.0 * sc.max(0.25);
        let nuki_y = top + hpf * 0.12;
        let red = |side: f32| if side > 0.45 { lit } else if side < -0.45 { dark } else { torii };
        // filary (lekko zwężające się ku górze, czarne u podstawy)
        for py in top as i32..gy as i32 {
            let tt = (py as f32 - top) / (gy - top);
            let hw = pw * (0.88 + 0.12 * tt);
            for s in [-1.0f32, 1.0] {
                let pc = cxp + s * span;
                for px in (pc - hw - 1.0) as i32..=(pc + hw + 1.0) as i32 {
                    let dx = px as f32 + 0.5 - pc;
                    if dx.abs() > hw {
                        continue;
                    }
                    let c = if py as f32 > gy - 3.0 * sc { black } else { red(dx / hw) };
                    img.set(px, py, c);
                }
            }
        }
        // nuki (dolna belka) i gakuzuka (słupek z tabliczką)
        for py in nuki_y as i32..(nuki_y + 2.0 * sc.max(0.5)) as i32 {
            for px in (cxp - span - 5.0 * sc) as i32..=(cxp + span + 5.0 * sc) as i32 {
                let v = (py as f32 - nuki_y) / (2.0 * sc.max(0.5));
                img.set(px, py, if v < 0.35 { lit } else { torii });
            }
        }
        for py in (top + kas_h) as i32..nuki_y as i32 {
            for px in (cxp - 2.2 * sc) as i32..=(cxp + 2.2 * sc) as i32 {
                let dx = (px as f32 + 0.5 - cxp).abs() / (2.2 * sc);
                img.set(px, py, if dx > 0.7 { torii } else { black });
            }
        }
        // shimaki + kasagi: wygięte ku górze końce, czarny wierzch
        for px in (cxp - kas_half - 1.0) as i32..=(cxp + kas_half + 1.0) as i32 {
            let dx = (px as f32 + 0.5 - cxp) / kas_half;
            if dx.abs() > 1.0 {
                continue;
            }
            let lift = dx.abs().powi(3) * 3.2 * sc.max(0.4);
            let y0 = top - lift;
            for py in (y0 - kas_h * 0.6) as i32..(y0 + kas_h * 1.25) as i32 {
                let v = (py as f32 - (y0 - kas_h * 0.6)) / (kas_h * 1.85);
                let c = if v < 0.38 { black } else if v < 0.5 { color::lerp(black, torii, 0.5) } else { torii };
                img.set(px, py, c);
            }
            if dx.abs() < (span + 4.0 * sc) / kas_half {
                for py in (top + kas_h * 1.25) as i32..(top + kas_h * 2.1) as i32 {
                    img.set(px, py, dark);
                }
            }
        }

        // 5. Kamienne latarnie przy ścieżce
        self.lamps.clear();
        let sdark = color::lerp(bg, stone, 0.45);
        let lampc = color::lerp(lamp, 0xFFFFFF, 0.1);
        for &(dx, by, h) in &[(-0.36f32, 0.97f32, 0.3f32), (0.36, 0.97, 0.3), (-0.22, 0.83, 0.13), (0.22, 0.83, 0.13)] {
            let (lx, ly) = Self::toro(&mut img, wf * 0.5 + dx * wf, hpf * by, hpf * h, stone, sdark, lampc);
            self.lamps.push((lx.round() as i32, (ly / 2.0) as i32, h / 0.3, cx.rng.range(0.0, 50.0)));
        }

        // 6. Scena do komórek
        self.scene = vec![sp(bg); cols * rows];
        for y in 0..rows {
            for x in 0..cols {
                self.scene[y * cols + x] = img.cell(x, y);
            }
        }
        self.st.base.copy_from_slice(&self.scene);
        let horizon = (hpf * 0.4 / 2.0) as usize;
        let n = (cols * rows / 110).max(2);
        let starc = color::lerp(mist, 0xFFFFFF, 0.2);
        let mrow = (myp / 2.0, mr);
        self.stars.init(&mut self.st, &mut cx.rng, n, starc, |x, y| {
            let d = ((x as f32 - mxp).powi(2) + ((y as f32 - mrow.0) * 2.0).powi(2)).sqrt();
            if y >= horizon || d < mrow.1 * 2.2 {
                0.0
            } else {
                0.6
            }
        });
        self.scene.copy_from_slice(&self.st.base);

        // 7. Mgła: pas przy ziemi (gęsty) i pas u stóp gór
        self.mist.clear();
        for y in 0..rows {
            let fy = (y as f32 + 0.5) * 2.0 / hpf;
            let low = sstep(0.55, 0.78, fy) * (1.0 - sstep(0.95, 1.0, fy) * 0.4);
            let mid = (-((fy - 0.55) / 0.06).powi(2)).exp() * 0.6;
            let wgt = low.max(mid);
            if wgt < 0.05 {
                continue;
            }
            for x in 0..cols {
                self.mist.push(MistCell { k: (y * cols + x) as u32, x: x as f32, y: y as f32, w: wgt, lvl: 255 });
            }
        }

        // 8. Opadające liście klonu
        let nl = ((cols * rows) as f32 / 1500.0).clamp(1.0, 16.0) as usize;
        self.leaves = (0..nl)
            .map(|_| Petal { x: cx.rng.range(0.0, wf), y: cx.rng.range(-(rows as f32), rows as f32), vy: cx.rng.range(0.6, 1.2), ph: cx.rng.range(0.0, TAU), spin: cx.rng.range(1.0, 2.5), z: cx.rng.f32(), land: 0.0 })
            .collect();
        self.st.show(g);
        self.step_mist(g, cx.t, true);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        if g.cols != self.st.cols || g.rows != self.st.rows {
            self.init(g, cx);
            return;
        }
        let (t, dt) = (cx.t, cx.dt);
        let [torii, mist, _, lamp, _, bg] = self.col;
        self.st.begin(g);
        self.stars.step(&mut self.st, g, t);
        self.step_mist(g, t, false);

        // Migoczące światło latarni + poświata
        let glow_c = color::lerp(lamp, mist, 0.2);
        for i in 0..self.lamps.len() {
            let (lx, ly, s, ph) = self.lamps[i];
            let fl = quant(0.7 + 0.3 * noise2(t * 3.0, ph, 131), 6);
            let r = (6.0 * s * (self.st.cols as f32 / 240.0)).max(1.5);
            let ry = (r / ASPECT).ceil() as i32;
            for y in ly - ry..=ly + ry {
                for x in lx - r.ceil() as i32..=lx + r.ceil() as i32 {
                    let (dx, dy) = ((x - lx) as f32 / r, (y - ly) as f32 * ASPECT / r);
                    let d2 = dx * dx + dy * dy;
                    if d2 > 1.0 {
                        continue;
                    }
                    let a = quant((-d2 * 3.5).exp() * fl, 12) * 0.28;
                    if a > 0.0 {
                        self.st.glow(g, x, y, glow_c, a);
                    }
                }
            }
        }

        // Liście klonu
        let (wf, hf) = (self.st.cols as f32, self.st.rows as f32);
        let lc = color::lerp(bg, torii, 0.75);
        for p in self.leaves.iter_mut() {
            p.ph += p.spin * dt;
            p.x += (0.5 + p.ph.sin() * 0.9) * dt;
            p.y += (p.vy + p.ph.cos() * 0.25) * dt;
            if p.y > hf || p.x > wf + 2.0 {
                p.x = cx.rng.range(-4.0, wf);
                p.y = -1.0;
            }
            let ch = if p.ph.sin() > 0.3 { '*' } else if p.ph.cos() > 0.0 { '·' } else { '∙' };
            self.st.ch(g, p.x.round() as i32, p.y.round() as i32, ch, color::lerp(lc, bg, 0.5 * (1.0 - p.z)));
        }
        self.st.end();
    }
}

impl ToriiMist {
    /// Mgła dryfuje warstwami (dwie prędkości); przerysowujemy tylko zmienione komórki.
    fn step_mist(&mut self, g: &mut Grid, t: f32, all: bool) {
        let mc = color::lerp(self.col[5], self.col[1], 0.75);
        self.tick = self.tick.wrapping_add(1);
        let par = self.tick & 1;
        for i in 0..self.mist.len() {
            let m = self.mist[i];
            // co klatkę połowa wierszy (mgła płynie wolno – różnicy nie widać)
            if !all && (m.y as u32 & 1) != par {
                continue;
            }
            let a = self.tex.at(m.x * 0.45 + t * 1.1, m.y * 1.3);
            let b = self.tex.at(m.x * 0.8 - t * 0.6 + 97.0, m.y * 2.1 + 31.0);
            let d = sstep(0.3, 0.85, a * 0.65 + b * 0.35) * m.w;
            let l = (d * 12.0).round() as u8;
            if l == m.lvl {
                continue;
            }
            self.mist[i].lvl = l;
            let k = m.k as usize;
            let c = tint(self.scene[k], mc, l as f32 / 12.0 * 0.62);
            self.st.set_base(g, k, c);
        }
    }
}

// ===========================================================================
// Papierowe żurawie
// ===========================================================================

const PC_SLOTS: &[ColorSlot] = &[
    ColorSlot { id: "paper1", name: "Cream paper", default: 0xCFC4AE },
    ColorSlot { id: "paper2", name: "Pink paper", default: 0xB98C94 },
    ColorSlot { id: "paper3", name: "Blue paper", default: 0x8299AE },
    ColorSlot { id: "paper4", name: "Gold paper", default: 0xB59A62 },
    ColorSlot { id: "sky", name: "Sky", default: 0x0E1220 },
    ColorSlot { id: "bg", name: "Background", default: 0x030407 },
];

#[derive(Clone, Copy, Default)]
struct Crane {
    x: f32,
    y: f32,
    y0: f32,
    v: f32,
    dir: f32,
    s: f32,
    ph: f32,
    yaw: f32,
    paper: u8,
    depth: f32,
}

type V3 = (f32, f32, f32);

struct Cranes {
    col: [u32; 6],
    st: Stage,
    stars: Stars,
    v: Vec<Crane>,
    sc: f32,
}

/// Obrót punktu wokół osi X (skrzydło: oś wzdłuż tułowia).
#[inline]
fn rot_x(p: V3, y0: f32, a: f32) -> V3 {
    let (s, c) = a.sin_cos();
    let (y, z) = (p.1 - y0, p.2);
    (p.0, y0 + y * c - z * s, y * s + z * c)
}

impl Cranes {
    fn new() -> Cranes {
        Cranes { col: defaults(PC_SLOTS), st: Stage::new(), stars: Stars::new(), v: Vec::new(), sc: 1.0 }
    }

    fn spawn(&self, c: &mut Crane, rng: &mut Rng, fresh: bool) {
        let (w, h) = (self.st.cols as f32, (self.st.rows * 2) as f32);
        c.dir = if rng.chance(0.75) { 1.0 } else { -1.0 };
        let span = c.s * 1.3;
        c.x = if fresh { rng.range(0.0, w) } else if c.dir > 0.0 { -span } else { w + span };
        c.y0 = rng.range(0.18, 0.8) * h;
        c.y = c.y0;
        c.v = c.s * rng.range(0.22, 0.32);
        c.ph = rng.range(0.0, 100.0);
        c.yaw = rng.range(0.12, 0.4);
        c.paper = rng.below(4) as u8;
    }

    /// Rysuje żurawia: trójkąty origami posortowane od najdalszych, płaskie cieniowanie.
    fn draw(&mut self, g: &mut Grid, c: &Crane, t: f32) {
        let [p1, p2, p3, p4, sky, bg] = self.col;
        let paper = [p1, p2, p3, p4][c.paper as usize % 4];
        // daleki = bliżej koloru nieba
        let fog = color::lerp(bg, sky, 0.6);
        let dark = color::lerp(fog, paper, 0.25 + 0.35 * c.depth);
        let lit = color::lerp(fog, color::lerp(paper, 0xFFFFFF, 0.08), 0.45 + 0.55 * c.depth);

        // machanie: kilka uderzeń, potem szybowanie
        let cyc = (t * 0.11 + c.ph).sin();
        let flap_on = sstep(-0.2, 0.3, cyc);
        let ft = t * 2.6 + c.ph * 7.0;
        let phi = lerpf(0.28 + 0.04 * (t * 0.7).sin(), 0.2 + 0.8 * ft.sin(), flap_on);
        let phi2 = lerpf(0.05, 0.35 * (ft - 0.7).sin(), flap_on);

        // model (x – przód, y – góra, z – prawe skrzydło)
        let n_ = (0.28, 0.0, 0.0);
        let tb = (-0.28, 0.0, 0.0);
        let kl = (0.0, -0.2, -0.07);
        let kr = (0.0, -0.2, 0.07);
        let bt = (0.02, 0.07, 0.0);
        let nk = (0.82, 0.62, 0.0);
        let hd = (0.98, 0.5, 0.0);
        let tl = (-0.95, 0.52, 0.0);
        let (rf, rb) = ((0.3, 0.06, 0.0), (-0.3, 0.06, 0.0));
        let mut tris: [(V3, V3, V3); 14] = [((0.0, 0.0, 0.0), (0.0, 0.0, 0.0), (0.0, 0.0, 0.0)); 14];
        let mut n = 0;
        let mut push = |a: V3, b: V3, cc: V3| {
            tris[n] = (a, b, cc);
            n += 1;
        };
        push(n_, tb, kl);
        push(n_, tb, kr);
        push(n_, bt, tb);
        push(n_, nk, (0.2, 0.08, 0.0));
        push(nk, hd, (0.8, 0.55, 0.0));
        push(tb, tl, (-0.18, 0.09, 0.0));
        for side in [-1.0f32, 1.0] {
            let w_tip = (-0.42, 0.06, 1.0 * side);
            let mid = (0.02, 0.06, 0.52 * side);
            // skrzydło: wewnętrzna i zewnętrzna ścianka (zewnętrzna zgina się mocniej)
            let m2 = rot_x(mid, 0.06, -side * phi);
            let tip = rot_x(rot_x(w_tip, 0.06, -side * phi2), 0.06, -side * phi);
            push(rf, rb, m2);
            push(rf, m2, tip);
        }
        // obrót w kierunku lotu + kamera lekko z góry
        let yaw = if c.dir > 0.0 { c.yaw } else { PI - c.yaw };
        let (sy, cy) = yaw.sin_cos();
        let pitch = 0.12 * (t * 0.3 + c.ph).sin();
        let (sp_, cp) = pitch.sin_cos();
        let tilt = 0.62f32;
        let (st_, ct) = tilt.sin_cos();
        let xf = |p: V3| -> V3 {
            // pochylenie (oś z), odbicie kierunku, odchylenie (oś y), kamera (oś x)
            let (x, y) = (p.0 * cp - p.1 * sp_, p.0 * sp_ + p.1 * cp);
            let (x, z) = (x * cy + p.2 * sy, -x * sy + p.2 * cy);
            (x, y * ct - z * st_, y * st_ + z * ct)
        };
        let bob = -0.08 * (ft.sin()) * flap_on;
        let (lx, ly, lz) = (-0.35f32, 0.8f32, 0.48f32);
        let mut order: [(f32, usize, u32); 14] = [(0.0, 0, 0); 14];
        let mut pts: [[(f32, f32); 3]; 14] = [[(0.0, 0.0); 3]; 14];
        for i in 0..n {
            let (a, b, cc) = tris[i];
            let (a, b, cc) = (xf(a), xf(b), xf(cc));
            let (ux, uy, uz) = (b.0 - a.0, b.1 - a.1, b.2 - a.2);
            let (vx, vy, vz) = (cc.0 - a.0, cc.1 - a.1, cc.2 - a.2);
            let (nx, ny, nz) = (uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx);
            let nl = (nx * nx + ny * ny + nz * nz).sqrt().max(1e-6);
            let d = ((nx * lx + ny * ly + nz * lz) / nl).abs();
            let back = if nz / nl < 0.0 { 0.82 } else { 1.0 };
            let b_ = quant((0.25 + 0.75 * d) * back, 8);
            let colr = color::lerp(dark, lit, b_);
            order[i] = ((a.2 + b.2 + cc.2) / 3.0, i, colr);
            for (j, p) in [a, b, cc].iter().enumerate() {
                pts[i][j] = (c.x + p.0 * c.s, c.y - (p.1 + bob) * c.s);
            }
        }
        order[..n].sort_unstable_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        for &(_, i, colr) in &order[..n] {
            let [a, b, cc] = pts[i];
            let x0 = a.0.min(b.0).min(cc.0).floor() as i32;
            let x1 = a.0.max(b.0).max(cc.0).ceil() as i32;
            let y0 = a.1.min(b.1).min(cc.1).floor() as i32;
            let y1 = a.1.max(b.1).max(cc.1).ceil() as i32;
            let area = (b.0 - a.0) * (cc.1 - a.1) - (b.1 - a.1) * (cc.0 - a.0);
            if area.abs() < 1e-4 {
                continue;
            }
            let thin = area.abs() < 6.0;
            for py in y0.max(0)..=y1.min((self.st.rows * 2) as i32 - 1) {
                for px in x0.max(0)..=x1.min(self.st.cols as i32 - 1) {
                    let (fx, fy) = (px as f32 + 0.5, py as f32 + 0.5);
                    let e0 = (b.0 - a.0) * (fy - a.1) - (b.1 - a.1) * (fx - a.0);
                    let e1 = (cc.0 - b.0) * (fy - b.1) - (cc.1 - b.1) * (fx - b.0);
                    let e2 = (a.0 - cc.0) * (fy - cc.1) - (a.1 - cc.1) * (fx - cc.0);
                    // cienkie trójkąty (szyja, ogon) – z małym marginesem, żeby nie znikały
                    let m = if thin { -0.6 * area.abs().sqrt() } else { 0.0 };
                    let inside = if area > 0.0 { e0 >= m && e1 >= m && e2 >= m } else { e0 <= -m && e1 <= -m && e2 <= -m };
                    if inside {
                        self.st.px(g, px, py, colr);
                    }
                }
            }
        }
        // szyja, głowa i ogon jako ciągłe kreski (cienkie trójkąty potrafią się rwać)
        for &(_, i, colr) in &order[..n] {
            if !(3..=5).contains(&i) {
                continue;
            }
            let [a, b, _] = pts[i];
            let steps = ((b.0 - a.0).abs().max((b.1 - a.1).abs()) * 2.0).ceil().max(1.0) as i32;
            for k in 0..=steps {
                let u = k as f32 / steps as f32;
                let (x, y) = (a.0 + (b.0 - a.0) * u, a.1 + (b.1 - a.1) * u);
                self.st.px(g, x.floor() as i32, y.floor() as i32, colr);
            }
        }
    }
}

impl Effect for Cranes {
    fn colors(&self) -> &'static [ColorSlot] {
        PC_SLOTS
    }

    fn set_colors(&mut self, c: &[u32]) {
        copy_colors(&mut self.col, c);
    }

    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (cols, rows) = (g.cols, g.rows);
        let [p1, _, _, _, sky, bg] = self.col;
        let (w, hp) = (cols, rows * 2);
        let (wf, hpf) = (w as f32, hp as f32);
        self.st.reset(cols, rows, sp(bg));
        self.sc = (wf / 240.0).min(hpf / 130.0 * 1.2).max(0.1);

        // Tło: ciemny granat, jaśniejszy ku dołowi, delikatne smugi chmur
        let mut img = Img::new(w, hp, bg);
        for y in 0..hp {
            for x in 0..w {
                let (fx, fy) = (x as f32, y as f32);
                let t = (fy / hpf).powf(1.6);
                let cl = fbm(fx * 0.012, fy * 0.05, 4, 141);
                let cloud = sstep(0.55, 0.8, cl) * 0.12 * (0.3 + 0.7 * t);
                let mut c = color::lerp(bg, sky, t * 0.9);
                c = color::lerp(c, color::lerp(sky, p1, 0.15), cloud);
                img.c[y * w + x] = c;
            }
        }
        for y in 0..rows {
            for x in 0..cols {
                self.st.base[y * cols + x] = img.cell(x, y);
            }
        }
        let n = (cols * rows / 90).max(2);
        let starc = color::lerp(sky, p1, 0.6);
        self.stars.init(&mut self.st, &mut cx.rng, n, starc, |_, y| 1.0 - y as f32 / rows as f32);

        // Żurawie w trzech warstwach głębi (od najdalszych)
        let sc = self.sc;
        let mut v = Vec::new();
        for &(cnt, s, depth) in &[(5usize, 6.0f32, 0.0f32), (4, 11.0, 0.5), (2, 22.0, 1.0)] {
            let k = ((cnt as f32) * (wf * hpf / (240.0 * 130.0)).sqrt()).round().max(1.0) as usize;
            for _ in 0..k {
                let mut c = Crane { s: (s * sc).max(2.0), depth, ..Default::default() };
                self.spawn(&mut c, &mut cx.rng, true);
                v.push(c);
            }
        }
        self.v = v;
        self.st.show(g);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        if g.cols != self.st.cols || g.rows != self.st.rows {
            self.init(g, cx);
            return;
        }
        let (t, dt) = (cx.t, cx.dt);
        self.st.begin(g);
        self.stars.step(&mut self.st, g, t);
        let w = self.st.cols as f32;
        let mut v = std::mem::take(&mut self.v);
        for c in v.iter_mut() {
            c.x += c.v * c.dir * dt;
            c.y = c.y0 + (t * 0.17 + c.ph).sin() * c.s * 0.6;
            let span = c.s * 1.4;
            if (c.dir > 0.0 && c.x > w + span) || (c.dir < 0.0 && c.x < -span) {
                self.spawn(c, &mut cx.rng, false);
            }
        }
        for c in v.iter() {
            self.draw(g, c, t);
        }
        self.v = v;
        self.st.end();
    }
}
