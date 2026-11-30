//! Tapety: Kwiaty i ornamenty.
//!
//! Styl: mroczny, nocny – prawie czarne tło, przygaszone kolory, światło
//! tylko w kilku punktach. Dwie techniki:
//! * raster półtonowy z kropek o rosnącej wielkości (` · ∙ • ●`) na siatce
//!   ukośnej (wiśnie, róża);
//! * "piksele" pół komórki (1 kolumna × pół wiersza) rysowane półblokiem ▀
//!   z kolorem znaku i tła – miękkie, malarskie kształty (amarylis, lilie,
//!   lotos, glicynia, dmuchawiec, motyle).
//!
//! Kształty liczymy w jednostkach szerokości komórki (y mnożone przez
//! `ASPECT`), więc kwiaty są okrągłe mimo prostokątnych komórek. Obraz
//! przeliczamy z ograniczoną częstotliwością albo wierszami z przeplotem,
//! a kolory kwantyzujemy – zmienia się niewiele komórek na klatkę.

use super::nature::{smoothstep, Layer};
use super::*;
use crate::color;
use crate::grid::{Cell, Grid};
use std::f32::consts::{PI, TAU};

pub fn bloom() -> Box<dyn Effect> {
    Box::new(Amaryllis::new())
}

pub fn halftone_blossoms() -> Box<dyn Effect> {
    Box::new(Halftone::new())
}

pub fn higanbana() -> Box<dyn Effect> {
    Box::new(Higanbana::new())
}

pub fn rose_halftone() -> Box<dyn Effect> {
    Box::new(Rose::new())
}

pub fn lotus() -> Box<dyn Effect> {
    Box::new(Lotus::new())
}

pub fn wisteria() -> Box<dyn Effect> {
    Box::new(Wisteria::new())
}

pub fn dandelion() -> Box<dyn Effect> {
    Box::new(Dandelion::new())
}

pub fn butterflies() -> Box<dyn Effect> {
    Box::new(Butterflies::new())
}

// ===========================================================================
// Wspólne narzędzia
// ===========================================================================

/// Liczba poziomów jasności rastra półtonowego.
const HT: usize = 12;

/// Kropka rastra dla poziomu 0..HT-1 (większa kropka = jaśniej).
const HT_DOT: [char; HT] = [' ', '·', '·', '∙', '∙', '•', '•', '•', '●', '●', '●', '●'];

/// Raster półtonowy w jednym kolorze. Kropki leżą na siatce ukośnej
/// (co druga komórka, jak w druku), w jasnych miejscach dochodzą kropki pośrednie.
#[derive(Clone, Copy)]
struct Tone {
    fg: [u32; HT],
}

impl Tone {
    /// Dwa kolory: małe kropki w kolorze cienia `dark`, duże – w kolorze `light`.
    fn duo(bg: u32, dark: u32, light: u32) -> Tone {
        let mut fg = [bg; HT];
        let d0 = color::lerp(bg, dark, 0.8);
        for (l, f) in fg.iter_mut().enumerate().skip(1) {
            let v = (l - 1) as f32 / (HT - 2) as f32;
            *f = color::lerp(d0, light, v.powf(1.4));
        }
        Tone { fg }
    }

    /// Kropka poziomu `l` (bez siatki rastra).
    #[inline]
    fn lvl(&self, l: usize, bg: u32) -> Cell {
        if l == 0 {
            Cell::new(' ', bg, bg)
        } else {
            let l = l.min(HT - 1);
            Cell::new(HT_DOT[l], self.fg[l], bg)
        }
    }

    /// Kropka dla jasności `v` (0..1) bez siatki rastra.
    #[inline]
    fn solid(&self, v: f32, bg: u32) -> Cell {
        self.lvl((v.clamp(0.0, 1.0).powf(0.8) * (HT - 1) as f32 + 0.5) as usize, bg)
    }

    /// Raster: komórka (x, y) dla jasności `v` (0..1) na tle `bg`.
    #[inline]
    fn cell(&self, v: f32, bg: u32, x: i32, y: i32) -> Cell {
        let v = v.clamp(0.0, 1.0);
        if (x + y) & 1 == 0 {
            // wielkość kropki rośnie szybciej niż jasność (półcienie czytelne)
            self.lvl((v.powf(0.6) * (HT - 1) as f32 + 0.3) as usize, bg)
        } else {
            // kropki pośrednie tylko w jasnych partiach
            let w = (v - 0.55) / 0.45;
            if w <= 0.0 {
                Cell::new(' ', bg, bg)
            } else {
                self.lvl((w * 6.0 + 1.0) as usize, bg)
            }
        }
    }
}

/// Przeliczanie obrazu wierszami z przeplotem: pełne odświeżenie co `period`
/// sekund niezależnie od FPS (koszt na sekundę jest stały).
struct Sweep {
    order: Vec<u16>,
    pos: usize,
    acc: f32,
}

impl Sweep {
    fn new() -> Sweep {
        Sweep { order: Vec::new(), pos: 0, acc: 0.0 }
    }

    /// Wiersze y0..y1 w kolejności co 4. (najpierw 0, 4, 8…, potem 1, 5…).
    fn reset(&mut self, y0: i32, y1: i32) {
        self.order.clear();
        for ph in 0..4 {
            let mut y = y0 + ph;
            while y < y1 {
                self.order.push(y as u16);
                y += 4;
            }
        }
        self.pos = 0;
        self.acc = 0.0;
    }

    /// Ile wierszy przeliczyć w tej klatce.
    fn take(&mut self, dt: f32, period: f32) -> usize {
        let n = self.order.len();
        if n == 0 {
            return 0;
        }
        self.acc += n as f32 * dt / period.max(0.01);
        let k = (self.acc as usize).min(n);
        self.acc -= k as f32;
        self.acc = self.acc.min(n as f32);
        k
    }

    /// Następny wiersz do przeliczenia.
    #[inline]
    fn next(&mut self) -> i32 {
        let y = self.order[self.pos] as i32;
        self.pos = (self.pos + 1) % self.order.len();
        y
    }
}

/// Znak linii dla kierunku (dx w kolumnach, dy w wierszach), położenia linii
/// w pionie wewnątrz komórki `fy` (0 = góra) i skrętu krzywej `turn`.
#[inline]
fn line_char(dx: f32, dy: f32, fy: f32, turn: f32) -> char {
    let (ax, ay) = (dx.abs(), dy.abs());
    if ay < ax * 0.42 {
        if fy > 0.68 {
            '_'
        } else {
            '-'
        }
    } else if ay > ax * 2.4 {
        let c = turn * dy;
        if c < -0.02 {
            '('
        } else if c > 0.02 {
            ')'
        } else {
            '|'
        }
    } else if (dx > 0.0) == (dy > 0.0) {
        '\\'
    } else {
        '/'
    }
}

/// Rysuje łamaną (punkty w komórkach, środek komórki = liczba całkowita)
/// znakami linii; `put(x, y, znak, u)` dla każdej komórki, u = 0..1 wzdłuż łamanej.
fn ink(pts: &[(f32, f32)], mut put: impl FnMut(i32, i32, char, f32)) {
    if pts.len() < 2 {
        return;
    }
    let mut last = (i32::MIN, i32::MIN);
    let nseg = (pts.len() - 1) as f32;
    let mut pd = (0.0f32, 0.0f32);
    for (k, w) in pts.windows(2).enumerate() {
        let (dx, dy) = (w[1].0 - w[0].0, w[1].1 - w[0].1);
        let len = (dx * dx + dy * dy).sqrt().max(1e-6);
        let turn = if k == 0 { 0.0 } else { (pd.0 * dy - pd.1 * dx) / len };
        pd = (dx / len, dy / len);
        let n = (dx.abs().max(dy.abs()) * 3.0).ceil().max(1.0) as i32;
        for j in 0..n {
            let t = j as f32 / n as f32;
            let (x, y) = (w[0].0 + dx * t, w[0].1 + dy * t);
            let c = (x.round() as i32, y.round() as i32);
            if c == last {
                continue;
            }
            last = c;
            // wysokość linii w środku komórki
            let yc = if dx.abs() > 1e-3 { w[0].1 + (c.0 as f32 - w[0].0) * dy / dx } else { y };
            let fy = (yc - c.1 as f32 + 0.5).clamp(0.0, 1.0);
            put(c.0, c.1, line_char(dx, dy, fy, turn), (k as f32 + t) / nseg);
        }
    }
}

/// Profil szerokości płatka/liścia (s = 0 u nasady, 1 na czubku), 0..1.
/// `p` przesuwa najszersze miejsce (p > 1 – bliżej czubka), `round` zaokrągla czubek.
fn profile_lut(p: f32, round: f32) -> [f32; 65] {
    let mut lut = [0.0; 65];
    for (i, v) in lut.iter_mut().enumerate() {
        let s = i as f32 / 64.0;
        *v = (PI * s.powf(p)).sin().max(0.0).powf(round);
    }
    lut
}

#[inline]
fn lut_at(lut: &[f32; 65], s: f32) -> f32 {
    let f = s.clamp(0.0, 1.0) * 64.0;
    let i = (f as usize).min(63);
    let t = f - i as f32;
    lut[i] + (lut[i + 1] - lut[i]) * t
}

/// Tło z lekką winietą (brzegi ciemniejsze), skwantyzowane.
fn vignette(bg: u32, x: i32, y: i32, cols: i32, rows: i32) -> u32 {
    let dx = (x as f32 + 0.5) / cols.max(1) as f32 * 2.0 - 1.0;
    let dy = (y as f32 + 0.5) / rows.max(1) as f32 * 2.0 - 1.0;
    let d = (dx * dx * 0.8 + dy * dy).sqrt();
    color::scale(bg, 1.0 - 0.5 * quant(smoothstep(0.5, 1.3, d), 4))
}

/// Odcień tła z poświatą wokół punktu (cx, cy) – kwantyzowany.
fn glow_bg(bg: u32, glow: u32, d: f32, strength: f32) -> u32 {
    let v = quant((1.0 - d).max(0.0).powf(1.6) * strength, 8);
    color::lerp(bg, glow, v)
}

// ===========================================================================
// Liście i łodygi (wspólne)
// ===========================================================================

/// Liść: nasada (w jednostkach szerokości komórki), kierunek, długość,
/// szerokość względna i wygięcie.
#[derive(Clone, Copy)]
struct Leaf {
    x: f32,
    y: f32,
    /// Kierunek (cos, sin) kąta liścia.
    ux: f32,
    uy: f32,
    len: f32,
    wid: f32,
    bend: f32,
}

impl Leaf {
    /// Jasność liścia w punkcie (jednostki szerokości komórki) albo `None`.
    fn tone(&self, prof: &[f32; 65], px: f32, py: f32) -> Option<f32> {
        let (ux, uy) = (self.ux, self.uy);
        let (qx, qy) = (px - self.x, py - self.y);
        let s = (qx * ux + qy * uy) / self.len;
        if !(0.0..1.0).contains(&s) {
            return None;
        }
        let c = -qx * uy + qy * ux - self.len * self.bend * (s * PI).sin();
        let hw = self.len * self.wid * lut_at(prof, s);
        if c.abs() >= hw {
            return None;
        }
        let w = c / hw;
        // jaśniejsza połowa od światła, żyłki boczne
        let mut v = 0.5 + 0.3 * (1.0 - w.abs()) + 0.15 * (1.0 - s);
        v -= 0.25 * ((w.abs() * 2.5 - s * 5.0) * PI).cos().max(0.0).powi(10);
        if w > 0.0 {
            v *= 0.6;
        }
        Some(v)
    }

}

// ===========================================================================
// Rozkwitający kwiat – amarylis w time-lapsie
// ===========================================================================
//
// Kwiaty i pąki to bryły 3D: każdy płatek jest wycinkiem powierzchni
// obrotowej lejka, której profil płynnie przechodzi od wrzecionowatego pąka
// do szeroko otwartej trąbki z odgiętymi czubkami. Próbki powierzchni
// rzutujemy prostokątnie do bufora głębokości o rozdzielczości pół komórki
// (1 kolumna × pół wiersza – prawie kwadratowy piksel), a komórkę rysujemy
// półblokiem ▀ (kolor znaku = górny piksel, tło = dolny). Daje to obraz
// "fotograficzny", cieniowany światłem z przodu.

const AM_CYCLE: f32 = 36.0;
/// Trzy kwiaty i dwa pąki.
const AM_FLOWERS: usize = 5;
/// Maks. liczba próbek wzdłuż płatka.
const AM_NU: usize = 160;
/// Poziomy jasności i indeksy palety materiału.
const AM_SH: usize = 32;
const AM_PI: usize = 16;
/// Tekstura pręg płatka: u (wzdłuż) × v (w poprzek).
const AM_TU: usize = 32;
const AM_TV: usize = 64;
/// Przeliczenia obrazu na sekundę (ruch jest powolny).
const AM_HZ: f32 = 8.0;
/// Odstęp próbek powierzchni (w pikselach).
const AM_STEP: f32 = 0.8;

// materiały (4 bity)
const M_IN: u16 = 1;
/// Zewnętrzna strona płatka: 4 stopnie od zielonego pąka do kwiatu (2..=5).
const M_OUT: u16 = 2;
const M_STEM: u16 = 6;
const M_BRACT: u16 = 7;
const M_FIL: u16 = 8;
const M_ANTH: u16 = 9;
const AM_MATS: usize = 10;

const AM_COLORS: [ColorSlot; 6] = [
    ColorSlot { id: "petals", name: "Petals", default: 0xC9C1B4 },
    ColorSlot { id: "stripes", name: "Stripes", default: 0x7E1222 },
    ColorSlot { id: "green", name: "Buds & stem", default: 0x3F5232 },
    ColorSlot { id: "stamens", name: "Stamens", default: 0xCFC8B8 },
    ColorSlot { id: "anthers", name: "Anthers", default: 0xA8862E },
    ColorSlot { id: "bg", name: "Background", default: 0x030304 },
];

type V3 = [f32; 3];

#[inline]
fn v_add(a: V3, b: V3, s: f32) -> V3 {
    [a[0] + b[0] * s, a[1] + b[1] * s, a[2] + b[2] * s]
}

#[inline]
fn v_dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
fn v_cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn v_norm(a: V3) -> V3 {
    let l = v_dot(a, a).sqrt().max(1e-6);
    [a[0] / l, a[1] / l, a[2] / l]
}

/// Kwiat albo pąk: nasada, oś i baza prostopadła, długość płatka.
#[derive(Clone, Copy)]
struct Amar {
    base: V3,
    a: V3,
    e1: V3,
    e2: V3,
    /// Kierunek otwartego kwiatu i pąka (szypułka odgina się przy otwieraniu).
    dopen: V3,
    dbud: V3,
    /// Wektor prostopadły do obu kierunków (stała baza płatków).
    hlp: V3,
    len: f32,
    phi0: f32,
    /// Opóźnienie w cyklu (ułamek) – kwiaty otwierają się po kolei.
    delay: f32,
    bud: bool,
}

struct Amaryllis {
    col: [u32; 6],
    cols: i32,
    rows: i32,
    /// Bufor głębokości: szerokość = kolumny, wysokość = 2 × wiersze.
    zb: Vec<f32>,
    /// Materiał | indeks palety << 4 | jasność << 8 (0 = pusto).
    at: Vec<u16>,
    /// Nieruchoma część sceny (łodyga, przysadki) – kopiowana na start przebiegu.
    zb0: Vec<f32>,
    at0: Vec<u16>,
    fl: [Amar; AM_FLOWERS],
    open: [f32; AM_FLOWERS],
    stem_top: V3,
    stem_r: f32,
    tex: Vec<u8>,
    /// Kolory pikseli: [materiał][indeks][jasność].
    lut: Vec<u32>,
    /// Obszar zmieniany w poprzednim i bieżącym przebiegu (w pikselach).
    prev_box: (i32, i32, i32, i32),
    cur_box: (i32, i32, i32, i32),
    static_box: (i32, i32, i32, i32),
    acc: f32,
    light: V3,
    half: V3,
    /// Plama światła (x, y) i jej zasięg² – kwiat wyłania się z ciemności.
    spot: (f32, f32, f32),
    prof: [(f32, f32, f32, f32); AM_NU + 1],
}

impl Amaryllis {
    fn new() -> Amaryllis {
        let up = [0.0, -1.0, 0.0];
        let f = Amar { base: [0.0; 3], a: up, e1: [1.0, 0.0, 0.0], e2: [0.0, 0.0, 1.0], dopen: up, dbud: up, hlp: [1.0, 0.0, 0.0], len: 1.0, phi0: 0.0, delay: 0.0, bud: true };
        let light = v_norm([-0.6, -0.38, 0.7]);
        let mut a = Amaryllis {
            col: [0; 6],
            cols: 0,
            rows: 0,
            zb: Vec::new(),
            at: Vec::new(),
            zb0: Vec::new(),
            at0: Vec::new(),
            fl: [f; AM_FLOWERS],
            open: [0.0; AM_FLOWERS],
            stem_top: [0.0; 3],
            stem_r: 1.0,
            tex: Vec::new(),
            lut: Vec::new(),
            prev_box: (0, 0, -1, -1),
            cur_box: (0, 0, -1, -1),
            static_box: (0, 0, -1, -1),
            acc: 0.0,
            light,
            half: v_norm(v_add(light, [0.0, 0.0, 1.0], 1.0)),
            spot: (0.0, 0.0, 1.0),
            prof: [(0.0, 0.0, 0.0, 0.0); AM_NU + 1],
        };
        a.set_colors(&[]);
        a
    }

    /// Otwarcie kwiatu w fazie cyklu `f` (0..1): pąk – rozkwit – pełnia – zamykanie.
    fn openness(f: f32) -> f32 {
        if f < 0.06 {
            0.0
        } else if f < 0.42 {
            smoothstep(0.06, 0.42, f)
        } else if f < 0.70 {
            1.0
        } else if f < 0.96 {
            1.0 - smoothstep(0.70, 0.96, f)
        } else {
            0.0
        }
    }

    /// Test głębokości: indeks piksela, jeśli punkt jest bliżej niż dotychczasowy.
    #[inline]
    fn depth(&mut self, x: f32, y: f32, z: f32) -> Option<usize> {
        let sx = (x + 0.5).floor() as i32;
        let sy = (y + 1.0).floor() as i32;
        if sx < 0 || sy < 0 || sx >= self.cols || sy >= self.rows * 2 {
            return None;
        }
        let i = (sy * self.cols + sx) as usize;
        if z <= self.zb[i] {
            return None;
        }
        self.zb[i] = z;
        let b = &mut self.cur_box;
        b.0 = b.0.min(sx);
        b.1 = b.1.min(sy);
        b.2 = b.2.max(sx);
        b.3 = b.3.max(sy);
        Some(i)
    }

    /// Jasność 0..1 dla normalnej (już zwróconej do patrzącego).
    #[inline]
    fn lit(&self, n: V3, gloss: f32) -> f32 {
        let d = v_dot(n, self.light).max(0.0);
        let s = v_dot(n, self.half).max(0.0);
        let s2 = s * s;
        let s8 = s2 * s2 * s2 * s2;
        0.03 + 0.8 * d + gloss * s8 * s8
    }

    /// Słabnięcie światła z odległością od plamy światła.
    #[inline]
    fn falloff(&self, x: f32, y: f32) -> f32 {
        let (dx, dy) = (x - self.spot.0, y - self.spot.1);
        1.0 / (1.0 + (dx * dx + dy * dy) / self.spot.2)
    }

    #[inline]
    fn attr(mat: u16, idx: f32, sh: f32) -> u16 {
        let i = (idx.clamp(0.0, 1.0) * (AM_PI - 1) as f32 + 0.5) as u16;
        let s = (sh.clamp(0.0, 1.0) * (AM_SH - 1) as f32 + 0.5) as u16;
        mat | i << 4 | s << 8
    }

    /// Rura z kul wzdłuż odcinka (łodyga, szypułki, przysadki, pręciki).
    fn tube(&mut self, p0: V3, p1: V3, r0: f32, r1: f32, mat: u16, idx: f32) {
        let d = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
        let len = v_dot(d, d).sqrt();
        let n = (len / 0.5).ceil().max(1.0) as i32;
        for k in 0..=n {
            let t = k as f32 / n as f32;
            let c = v_add(p0, d, t);
            let r = (r0 + (r1 - r0) * t).max(0.3);
            // piksele, których środki leżą w kole (środek piksela: x całkowite, y + 0.5)
            let (xa, xb) = ((c[0] - r).ceil() as i32, (c[0] + r).floor() as i32);
            let (ya, yb) = ((c[1] - r - 0.5).ceil() as i32, (c[1] + r - 0.5).floor() as i32);
            for py in ya..=yb {
                for px in xa..=xb {
                    let (fx, fy) = (px as f32 - c[0], py as f32 + 0.5 - c[1]);
                    let q = r * r - fx * fx - fy * fy;
                    if q < 0.0 {
                        continue;
                    }
                    let dz = q.sqrt();
                    if let Some(i) = self.depth(px as f32, py as f32 + 0.5, c[2] + dz) {
                        let nrm = [fx / r, fy / r, dz / r];
                        let sh = self.lit(nrm, 0.12) * self.falloff(c[0], c[1]);
                        self.at[i] = Self::attr(mat, idx, sh);
                    }
                }
            }
        }
    }

    /// Płatki kwiatu `fi` (otwarcie `open`).
    fn petals(&mut self, fi: usize, open: f32) {
        let f = self.fl[fi];
        let grow = if f.bud { 0.85 + 0.15 * open } else { 0.62 + 0.38 * smoothstep(0.0, 0.5, open) };
        let out_mat = M_OUT + ((smoothstep(0.1, 0.85, open) * 3.0 + 0.5) as u16).min(3);
        // pąk: pulchny, wrzecionowaty
        let (tb0, tb1) = (0.62, 1.32);
        for k in 0..6 {
            let inner = k % 2 == 1;
            // zewnętrzne płatki otwierają się trochę wcześniej
            let o = if inner { smoothstep(0.12, 1.0, open) } else { smoothstep(0.0, 0.9, open) };
            let len = f.len * grow * if inner { 0.94 } else { 1.0 };
            let wid = f.len * grow * if inner { 0.30 } else { 0.34 };
            let rf = if inner { 1.0 } else { 1.04 };
            let nu = ((len / AM_STEP) as usize).clamp(6, AM_NU);
            let du = 1.0 / nu as f32;
            // profil: kąt od osi wzdłuż płatka (pąk → trąbka z odgiętym czubkiem)
            let (mut rho, mut h) = (0.035 * len, 0.0f32);
            for i in 0..=nu {
                let u = i as f32 * du;
                let tb = tb0 - tb1 * u;
                let to = 0.2 + 1.55 * u.powf(1.7);
                let th = tb + (to - tb) * o;
                let (sn, cs) = th.sin_cos();
                self.prof[i] = (rho, h, sn, cs);
                rho += sn * len * du;
                h += cs * len * du;
            }
            let phi_k = f.phi0 + k as f32 * PI / 3.0;
            let tx = ((fi + k) % 6) * AM_TU * AM_TV;
            for i in 0..=nu {
                let u = i as f32 * du;
                let (rho, h, sn, cs) = self.prof[i];
                let w = wid * (PI * u.powf(0.95)).sin().max(0.0).powf(0.6);
                let rr = rho.max(0.01) * rf;
                let dphi = (w / rr).min(PI / 6.0 * 1.28);
                let nv = ((2.0 * dphi * rr / AM_STEP).ceil() as usize).max(2);
                let step = 2.0 * dphi / (nv - 1) as f32;
                let (mut s, mut c) = (phi_k - dphi).sin_cos();
                let (ss, cc) = step.sin_cos();
                let axis = v_add(f.base, f.a, h);
                let iu = ((u * (AM_TU - 1) as f32) as usize).min(AM_TU - 1);
                // cień w gardzieli; rumieniec czubków pąka
                let ao = 0.35 + 0.65 * smoothstep(0.0, 0.42, u);
                let blush = smoothstep(0.4, 1.0, u) * (1.0 - o) * 0.55;
                for j in 0..nv {
                    let v = -1.0 + 2.0 * j as f32 / (nv - 1) as f32;
                    let r = [c * f.e1[0] + s * f.e2[0], c * f.e1[1] + s * f.e2[1], c * f.e1[2] + s * f.e2[2]];
                    let ns = s * cc + c * ss;
                    c = c * cc - s * ss;
                    s = ns;
                    let mut n = [sn * f.a[0] - cs * r[0], sn * f.a[1] - cs * r[1], sn * f.a[2] - cs * r[2]];
                    // brzegi lekko podwinięte do tyłu
                    let av = v.abs();
                    let curl = if av > 0.6 { (av - 0.6) * (av - 0.6) * 0.5 * w * o } else { 0.0 };
                    let p = [axis[0] + rr * r[0] - n[0] * curl, axis[1] + rr * r[1] - n[1] * curl, axis[2] + rr * r[2] - n[2] * curl];
                    let Some(pi) = self.depth(p[0], p[1], p[2]) else { continue };
                    let front = n[2] > 0.0;
                    if !front {
                        n = [-n[0], -n[1], -n[2]];
                    }
                    let iv = (((v + 1.0) * 0.5 * (AM_TV - 1) as f32) as usize).min(AM_TV - 1);
                    let q = self.tex[tx + iu * AM_TV + iv] as f32 / 255.0;
                    let edge = (1.0 - 0.35 * smoothstep(0.82, 1.0, av)) * self.falloff(p[0], p[1]);
                    self.at[pi] = if front {
                        let sh = self.lit(n, 0.25) * ao * edge;
                        let idx = if u < 0.24 { u / 0.24 * 0.2 } else { 0.27 + 0.73 * q };
                        Self::attr(M_IN, idx, sh)
                    } else {
                        // płatki są cienkie – od tyłu też prześwitują
                        let sh = self.lit(n, 0.12).max(0.22) * (0.6 + 0.4 * smoothstep(0.0, 0.3, u)) * edge;
                        Self::attr(out_mat, (q * 0.7 * smoothstep(0.1, 0.6, u)).max(blush), sh)
                    };
                }
            }
        }
    }

    /// Nitka z pikseli (płaskie cieniowanie).
    fn thread(&mut self, p0: V3, p1: V3, mat: u16, sh: f32) {
        let d = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
        let n = (d[0].abs().max(d[1].abs()) / 0.5).ceil().max(1.0) as i32;
        for k in 0..=n {
            let p = v_add(p0, d, k as f32 / n as f32);
            if let Some(i) = self.depth(p[0], p[1], p[2]) {
                self.at[i] = Self::attr(mat, 0.0, sh * self.falloff(p[0], p[1]));
            }
        }
    }

    /// Pręciki i słupek kwiatu `fi`.
    fn stamens(&mut self, fi: usize, open: f32) {
        let f = self.fl[fi];
        if f.bud || open < 0.02 {
            return;
        }
        // "w dół" prostopadle do osi kwiatu
        let down = [0.0, 1.0, 0.0];
        let mut d = v_add(down, f.a, -v_dot(down, f.a));
        if v_dot(d, d) < 0.01 {
            d = f.e1;
        }
        let d = v_norm(d);
        let side = v_cross(f.a, d);
        let ls = f.len * (0.25 + 0.47 * smoothstep(0.0, 0.85, open));
        let b = v_add(f.base, f.a, f.len * 0.12);
        for j in 0..7 {
            let style = j == 6;
            let l = if style { ls * 1.1 } else { ls * (0.88 + 0.05 * (j % 3) as f32) };
            let spread = if style { 0.0 } else { (j as f32 - 2.5) / 2.5 };
            let mut prev = b;
            for k in 1..=10 {
                let s = k as f32 / 10.0;
                let mut q = v_add(b, f.a, s * l);
                q = v_add(q, d, l * (0.2 * s - 0.34 * s * s * s));
                q = v_add(q, side, l * 0.16 * spread * s);
                self.thread(prev, q, M_FIL, 0.45 + 0.4 * s);
                prev = q;
            }
            // pylnik: krótka poprzeczna kreska; znamię słupka: trzy płatki
            let e = v_add(prev, f.a, 0.3);
            if style {
                for a in [-1.0f32, 0.0, 1.0] {
                    self.thread(prev, v_add(v_add(prev, side, a), d, -0.8), M_FIL, 0.95);
                }
            } else {
                self.thread(v_add(e, side, -0.9), v_add(e, side, 0.9), M_ANTH, 0.85);
            }
        }
    }

    /// Komórka z dwóch pikseli bufora: półblok ▀ (góra – kolor znaku, dół – tło).
    #[inline]
    fn cell(&self, t: u16, b: u16) -> Cell {
        let bgc = self.col[5];
        let k = |a: u16| ((a & 15) as usize * AM_PI + ((a >> 4) & 15) as usize) * AM_SH + (a >> 8) as usize;
        match (t != 0, b != 0) {
            (false, false) => Cell::new(' ', bgc, bgc),
            (true, false) => Cell::new('▀', self.lut[k(t)], bgc),
            (false, true) => Cell::new('▄', self.lut[k(b)], bgc),
            _ => {
                let (ct, cb) = (self.lut[k(t)], self.lut[k(b)]);
                if ct == cb {
                    Cell::new('█', ct, ct)
                } else {
                    Cell::new('▀', ct, cb)
                }
            }
        }
    }

    /// Nieruchoma część: łodyga, szypułki, przysadki.
    fn render_static(&mut self) {
        self.zb.fill(f32::MIN);
        self.at.fill(0);
        self.cur_box = (i32::MAX, i32::MAX, -1, -1);
        let top = self.stem_top;
        let bottom = [top[0], (self.rows * 2) as f32 + 2.0, -1.0];
        self.tube(bottom, top, self.stem_r, self.stem_r * 0.85, M_STEM, 0.35);
        // dwie przysadki (lekko zbrązowiałe) sterczące za kwiatami
        let l = self.fl[0].len;
        for s in [-1.0f32, 1.0] {
            let p1 = v_add(top, v_norm([s * 0.55, -1.0, -0.5]), l * 0.42);
            let p2 = v_add(p1, v_norm([s * 0.9, -0.5, -0.2]), l * 0.2);
            self.tube(top, p1, (l * 0.05).max(0.6), (l * 0.04).max(0.5), M_BRACT, 0.2);
            self.tube(p1, p2, (l * 0.04).max(0.5), 0.3, M_BRACT, 0.7);
        }
        self.zb0.clone_from(&self.zb);
        self.at0.clone_from(&self.at);
        self.static_box = self.cur_box;
    }

    fn render(&mut self, g: &mut Grid, t: f32) {
        self.zb.copy_from_slice(&self.zb0);
        self.at.copy_from_slice(&self.at0);
        self.cur_box = self.static_box;
        let ph = t / AM_CYCLE + 0.19;
        let top = self.stem_top;
        for k in 0..AM_FLOWERS {
            let mut f = self.fl[k];
            let x = (ph - f.delay).rem_euclid(1.0);
            // pąki tylko powoli pęcznieją; kwiaty odginają się przy otwieraniu
            let o = if f.bud { 0.5 - 0.5 * (x * TAU).cos() } else { Self::openness(x) };
            self.open[k] = o;
            let bend = if f.bud { 0.0 } else { smoothstep(0.0, 0.6, o) };
            f.a = v_norm(v_add(f.dbud, [f.dopen[0] - f.dbud[0], f.dopen[1] - f.dbud[1], f.dopen[2] - f.dbud[2]], bend));
            f.e1 = v_norm(v_cross(f.a, f.hlp));
            f.e2 = v_cross(f.a, f.e1);
            f.base = v_add(top, f.a, f.len * 0.2);
            self.fl[k] = f;
            let r = (f.len * 0.045).max(0.6);
            self.tube(top, f.base, r, r * 1.1, M_STEM, 0.5);
            self.tube(f.base, v_add(f.base, f.a, f.len * 0.1), r * 1.6, r * 1.2, M_STEM, 0.75);
        }
        for k in 0..AM_FLOWERS {
            let o = self.open[k];
            self.petals(k, if self.fl[k].bud { 0.06 * o } else { o });
            self.stamens(k, o);
        }
        // komórki w obszarze zmian (bieżący ∪ poprzedni)
        let (p, c) = (self.prev_box, self.cur_box);
        let x0 = p.0.min(c.0).max(0);
        let x1 = p.2.max(c.2).min(self.cols - 1);
        let y0 = (p.1.min(c.1) / 2).max(0);
        let y1 = (p.3.max(c.3) / 2).min(self.rows - 1);
        let w = self.cols as usize;
        for y in y0..=y1 {
            let (rt, rb) = ((2 * y) as usize * w, (2 * y + 1) as usize * w);
            for x in x0..=x1 {
                let x = x as usize;
                g.cells[y as usize * w + x] = self.cell(self.at[rt + x], self.at[rb + x]);
            }
        }
        self.prev_box = self.cur_box;
    }

    fn build_lut(&mut self) {
        let [petal, stripe, green, stamen, anther, bg] = self.col;
        let n = AM_MATS * AM_PI * AM_SH;
        self.lut = vec![bg; n];
        let throat = color::lerp(petal, green, 0.55);
        let blush = color::lerp(petal, stripe, 0.28);
        let brown = color::lerp(color::scale(color::lerp(green, stripe, 0.45), 0.8), petal, 0.15);
        for m in 1..AM_MATS {
            for i in 0..AM_PI {
                let q = i as f32 / (AM_PI - 1) as f32;
                let base = match m as u16 {
                    M_IN => {
                        if q < 0.25 {
                            color::lerp(throat, petal, q / 0.25)
                        } else {
                            gradient(&[(0.0, petal), (0.4, color::lerp(petal, stripe, 0.4)), (1.0, stripe)], (q - 0.25) / 0.75)
                        }
                    }
                    M_STEM => color::lerp(color::scale(green, 0.85), color::lerp(green, petal, 0.3), q),
                    M_BRACT => color::lerp(brown, color::lerp(brown, petal, 0.4), q),
                    M_FIL => stamen,
                    M_ANTH => anther,
                    _ => {
                        // zewnętrzna strona: od zielonego pąka do kremowo-różowej
                        let k = (m as u16 - M_OUT) as f32 / 3.0;
                        let b = color::lerp(green, blush, k * 0.9);
                        color::lerp(b, stripe, q * (0.55 + 0.35 * k))
                    }
                };
                for s in 0..AM_SH {
                    let f = 0.03 + 1.05 * (s as f32 / (AM_SH - 1) as f32).powf(1.15);
                    let c = color::scale(base, f.min(1.0));
                    // światło powyżej 1 lekko rozbiela kolor
                    let c = if f > 1.0 { color::lerp(c, petal, ((f - 1.0) * 2.0).min(0.3)) } else { c };
                    self.lut[(m * AM_PI + i) * AM_SH + s] = color::lerp(bg, c, (f * 4.0).min(1.0));
                }
            }
        }
    }
}

impl Effect for Amaryllis {
    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (cols, rows) = (g.cols as i32, g.rows as i32);
        self.cols = cols;
        self.rows = rows;
        let n = (cols * rows * 2) as usize;
        self.zb = vec![f32::MIN; n];
        self.at = vec![0; n];
        self.build_lut();
        // tekstura pręg: długie smugi wzdłuż płatka, jasna żyłka środkowa
        self.tex = vec![0; 6 * AM_TU * AM_TV];
        for k in 0..6 {
            for iu in 0..AM_TU {
                let u = iu as f32 / (AM_TU - 1) as f32;
                for iv in 0..AM_TV {
                    let v = iv as f32 / (AM_TV - 1) as f32 * 2.0 - 1.0;
                    let n1 = fbm(v * 6.0 + 0.4 * (u * 2.5 + k as f32).sin(), u * 0.9 + k as f32 * 3.7, 2, 11 + k as i32);
                    let streak = smoothstep(0.5, 0.68, n1);
                    let flush = 0.12 * (1.0 - v * v) * smoothstep(0.3, 0.7, u);
                    let star = 1.0 - 0.9 * (-(v * v) / 0.03).exp() * (1.0 - smoothstep(0.4, 0.8, u));
                    let env = smoothstep(0.18, 0.42, u) * (1.0 - 0.45 * smoothstep(0.8, 1.0, u)) * (1.0 - 0.7 * smoothstep(0.7, 1.0, v.abs()));
                    let q = ((streak * 0.9 + flush) * env * star).clamp(0.0, 1.0);
                    self.tex[(k * AM_TU + iu) * AM_TV + iv] = (q * 255.0) as u8;
                }
            }
        }
        // kompozycja: łodyga ze środka dołu, na szczycie trzy kwiaty i dwa pąki
        let (w, h) = (cols as f32, (rows * 2) as f32);
        let len = (h * 0.45).min(w * 0.23).max(2.0);
        let top = [w * 0.5, h * 0.37, 0.0];
        self.stem_top = top;
        self.stem_r = (len * 0.075).max(0.7);
        // światło z lewej góry, słabnące ku dołowi i w prawo
        self.spot = (top[0] - len * 0.4, top[1] - len * 0.2, (len * 1.3).powi(2));
        let spec: [(V3, f32, f32, f32, bool); AM_FLOWERS] = [
            ([0.05, 0.3, 0.95], 1.0, 0.0, 0.0, false),
            ([-0.8, -0.26, 0.55], 0.94, 0.3, 0.06, false),
            ([0.82, -0.06, 0.58], 0.92, 0.1, 0.12, false),
            ([-0.25, -0.95, -0.15], 0.6, 0.2, 0.0, true),
            ([0.3, -0.94, 0.1], 0.52, 0.5, 0.33, true),
        ];
        for (k, &(a, l, phi, delay, bud)) in spec.iter().enumerate() {
            let dopen = v_norm(a);
            // pąk stoi prawie pionowo, lekko w stronę przyszłego kwiatu
            let dbud = if bud { dopen } else { v_norm([dopen[0] * 0.35, -1.0, dopen[2] * 0.25 - 0.05]) };
            let c = v_cross(dbud, dopen);
            let hlp = if v_dot(c, c) > 1e-4 { v_norm(c) } else { v_norm(v_cross(dopen, [0.0, 0.0, 1.0])) };
            let fl = len * l;
            let mut f = Amar { base: top, a: dopen, e1: [1.0, 0.0, 0.0], e2: [0.0, 0.0, 1.0], dopen, dbud, hlp, len: fl, phi0: phi, delay, bud };
            f.e1 = v_norm(v_cross(f.a, hlp));
            f.e2 = v_cross(f.a, f.e1);
            self.fl[k] = f;
        }
        self.render_static();
        clear(g, self.col[5]);
        self.prev_box = (0, 0, cols - 1, rows * 2 - 1);
        self.acc = 0.0;
        self.render(g, cx.t);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        if g.cols as i32 != self.cols || g.rows as i32 != self.rows {
            self.init(g, cx);
            return;
        }
        self.acc += cx.dt;
        if self.acc < 1.0 / AM_HZ {
            return;
        }
        self.acc = 0.0;
        self.render(g, cx.t);
    }

    fn colors(&self) -> &'static [ColorSlot] {
        &AM_COLORS
    }

    fn set_colors(&mut self, c: &[u32]) {
        for (i, s) in AM_COLORS.iter().enumerate() {
            self.col[i] = c.get(i).copied().unwrap_or(s.default);
        }
    }
}

// ===========================================================================
// Kwiaty wiśni w rastrze
// ===========================================================================
//
// Trzy kwiaty w rastrze półtonowym (kropki na siatce ukośnej). Płatki toną
// w cieniu, jaśnieją tylko ich brzegi i pręciki. Kwiaty lekko się kołyszą;
// co kilka sekund płatek odrywa się, spada koziołkując, a potem odrasta.

const HB_COLORS: [ColorSlot; 5] = [
    ColorSlot { id: "petals", name: "Petals", default: 0xB0ABA3 },
    ColorSlot { id: "shadow", name: "Petal shadow", default: 0x393840 },
    ColorSlot { id: "stamens", name: "Stamens", default: 0xD2C8B4 },
    ColorSlot { id: "heart", name: "Flower heart", default: 0x641222 },
    ColorSlot { id: "bg", name: "Background", default: 0x050507 },
];
const HB_N: usize = 3;
const HB_STAMENS: usize = 15;

#[derive(Clone, Copy, Default)]
struct Blossom {
    /// Środek (jednostki szerokości komórki) i promień.
    x: f32,
    y: f32,
    r: f32,
    rot0: f32,
    ph: f32,
    /// Płatki: 1 = cały, 0..1 = odrasta, < 0 = odpadł.
    grow: [f32; 5],
    /// Bieżąca klatka: obrót i przesunięcie.
    rot: f32,
    ox: f32,
    oy: f32,
}

#[derive(Clone, Copy, Default)]
struct FallPetal {
    on: bool,
    fi: usize,
    k: usize,
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    ang: f32,
    spin: f32,
    tumble: f32,
    tspeed: f32,
    age: f32,
}

/// Płatek wiśni z wcięciem na czubku: (s, w, odległość od brzegu) albo `None`.
#[inline]
fn sakura_petal(prof: &[f32; 65], a: f32, c: f32, len: f32, wid: f32) -> Option<(f32, f32, f32)> {
    let s = a / len;
    if s <= 0.0 || s >= 1.0 {
        return None;
    }
    let h = wid * lut_at(prof, s);
    let ac = c.abs();
    if ac >= h {
        return None;
    }
    let cn = ac / wid;
    let tip = if cn < 0.3 { 1.0 - 0.14 * (1.0 - cn / 0.3) * (1.0 - cn / 0.3) } else { 1.0 };
    if s > tip {
        return None;
    }
    // odległość od brzegu (w poprzek liczona ze spłaszczeniem przy nasadzie)
    let d = (h - ac).min((tip - s) * len * 1.6);
    Some((s, c / h, d))
}

/// Jasność wnętrza płatka: ciemny u nasady, lekko świecący ku czubkowi.
#[inline]
fn sakura_tone(s: f32, w: f32, seed: f32) -> f32 {
    let fold = (w * 3.0 + s * 2.2 + seed).sin().max(0.0).powi(3) * smoothstep(0.25, 0.85, s);
    let glow = smoothstep(0.08, 0.95, s);
    let mut v = 0.05 + 0.68 * glow * glow.sqrt() + 0.25 * fold;
    v *= 0.55 + 0.9 * noise2(s * 2.6 + seed, w * 1.4, 5);
    // ciemniejsze promieniste żyłki
    v * (1.0 - 0.35 * (w * 11.0 + seed).sin().max(0.0).powi(6) * (1.0 - s))
}

struct Halftone {
    col: [u32; 5],
    layer: Layer,
    sweep: Sweep,
    cols: i32,
    rows: i32,
    bx0: i32,
    bx1: i32,
    /// Kolejność rysowania: od tyłu do przodu.
    fl: [Blossom; HB_N],
    fall: FallPetal,
    next: f32,
    prof: [f32; 65],
    petal: Tone,
    heart: Tone,
    bgs: Vec<u32>,
}

impl Halftone {
    fn new() -> Halftone {
        let t = Tone { fg: [0; HT] };
        let mut h = Halftone {
            col: [0; 5],
            layer: Layer::new(),
            sweep: Sweep::new(),
            cols: 0,
            rows: 0,
            bx0: 0,
            bx1: 0,
            fl: [Blossom::default(); HB_N],
            fall: FallPetal::default(),
            next: 0.0,
            prof: profile_lut(2.0, 0.5),
            petal: t,
            heart: t,
            bgs: Vec::new(),
        };
        h.set_colors(&[]);
        h
    }

    /// Płatek kwiatu `f` trafiony w punkcie (px, py): (płatek, s, w, odl. od brzegu).
    fn hit(&self, f: &Blossom, px: f32, py: f32) -> Option<(usize, f32, f32, f32)> {
        let (dx, dy) = (px - f.x - f.ox, py - f.y - f.oy);
        let r2 = dx * dx + dy * dy;
        if r2 > f.r * f.r {
            return None;
        }
        let mut mask = 0u32;
        let mut sw = [(0.0f32, 0.0f32, 0.0f32); 5];
        for k in 0..5 {
            let g = f.grow[k];
            if g <= 0.02 {
                continue;
            }
            let phi = f.rot + k as f32 * TAU / 5.0;
            let (sn, cs) = phi.sin_cos();
            let a = dx * cs + dy * sn;
            let c = -dx * sn + dy * cs;
            if let Some(v) = sakura_petal(&self.prof, a, c, f.r * g, f.r * 0.38 * g) {
                mask |= 1 << k;
                sw[k] = v;
            }
        }
        if mask == 0 {
            return None;
        }
        // płatek k leży na k+1
        for k in 0..5 {
            if mask & (1 << k) != 0 && mask & (1 << ((k + 4) % 5)) == 0 {
                let (s, w, d) = sw[k];
                return Some((k, s, w, d));
            }
        }
        let k = (0..5).find(|&k| mask & (1 << k) != 0).unwrap_or(0);
        let (s, w, d) = sw[k];
        Some((k, s, w, d))
    }

    fn shade(&self, x: i32, y: i32) -> Cell {
        let bg = self.bgs[(y * self.cols + x) as usize];
        let (px, py) = (x as f32, y as f32 * ASPECT);
        for j in (0..HB_N).rev() {
            let f = &self.fl[j];
            let (dx, dy) = (px - f.x - f.ox, py - f.y - f.oy);
            let rc = f.r * 0.12;
            if dx * dx + dy * dy < rc * rc {
                // środek kwiatu: gęste ciemnoczerwone kropki
                let d = (dx * dx + dy * dy).sqrt() / rc;
                return self.heart.solid(0.75 - 0.4 * d, bg);
            }
            let Some((k, s, w, d)) = self.hit(f, px, py) else { continue };
            let seed = (j * 5 + k) as f32 * 1.7;
            let mut v = sakura_tone(s, w, seed);
            // światło z lewej góry
            let phi = f.rot + k as f32 * TAU / 5.0;
            let lit = 0.72 + 0.28 * (-0.6 * phi.cos() - 0.8 * phi.sin());
            v *= lit;
            // brzeg płatka: ciągła linia jasnych kropek
            if d < 1.25 && s > 0.12 {
                return self.petal.solid(0.42 + 0.48 * smoothstep(0.2, 0.9, s) * lit, bg);
            }
            // cień płatka leżącego wyżej
            let over = (k + 4) % 5;
            if self.fl[j].grow[over] > 0.02 {
                let (qx, qy) = (dx - 1.8, dy - 2.4);
                let ph2 = f.rot + over as f32 * TAU / 5.0;
                let (sn, cs) = ph2.sin_cos();
                let g = f.grow[over];
                if k != over && sakura_petal(&self.prof, qx * cs + qy * sn, -qx * sn + qy * cs, f.r * g, f.r * 0.38 * g).is_some() {
                    v *= 0.45;
                }
            }
            // cień kwiatów leżących wyżej
            for f2 in &self.fl[j + 1..] {
                if self.hit(f2, px - 2.0, py - 2.6).is_some() {
                    v *= 0.4;
                    break;
                }
            }
            // ciemnoczerwone żyłki u nasady
            if s < 0.32 && (w * 9.0 + seed).sin() > 0.2 {
                return self.heart.cell(v * 1.3 * (1.0 - s * 2.0).max(0.3), bg, x, y);
            }
            return self.petal.cell(v, bg, x, y);
        }
        Cell::new(' ', bg, bg)
    }

    fn pose(&mut self, t: f32) {
        for f in &mut self.fl {
            f.rot = f.rot0 + 0.08 * (t * 0.19 + f.ph).sin();
            f.ox = 0.8 * (t * 0.13 + f.ph * 2.0).sin();
            f.oy = 0.5 * (t * 0.11 + f.ph).cos();
        }
    }

    fn draw_stamens(&mut self, g: &mut Grid) {
        let fil = color::lerp(self.col[4], self.col[2], 0.55);
        let anth = self.col[2];
        let mut pts = [(0.0f32, 0.0f32); 8];
        for j in 0..HB_N {
            let f = self.fl[j];
            for k in 0..HB_STAMENS {
                let h = hash2(j as i32 * 31 + k as i32, 3);
                let a = f.rot + k as f32 * TAU / HB_STAMENS as f32 + ((h & 255) as f32 / 255.0 - 0.5) * 0.3;
                let l = f.r * (0.24 + 0.2 * ((h >> 8 & 255) as f32 / 255.0));
                let bend = ((h >> 16 & 255) as f32 / 255.0 - 0.5) * 0.8;
                for (i, p) in pts.iter_mut().enumerate() {
                    let u = i as f32 / 7.0;
                    let an = a + bend * u * u;
                    let rr = f.r * 0.08 + l * u;
                    *p = (f.x + f.ox + an.cos() * rr, (f.y + f.oy + an.sin() * rr) / ASPECT);
                }
                let layer = &mut self.layer;
                ink(&pts, |x, y, _, u| {
                    if u < 0.88 && (x + y) & 1 == 0 {
                        layer.put(g, x, y, '·', fil);
                    }
                });
                let (ex, ey) = pts[7];
                let ch = if h >> 24 & 3 == 0 { '•' } else { '●' };
                self.layer.put(g, ex.round() as i32, ey.round() as i32, ch, anth);
            }
        }
    }

    fn draw_fall(&mut self, g: &mut Grid) {
        let fp = self.fall;
        if !fp.on {
            return;
        }
        let f = self.fl[fp.fi];
        let (len, wid) = (f.r, f.r * 0.38);
        let squash = fp.tumble.cos().abs().max(0.18);
        let fade = 1.0 - smoothstep(6.0, 10.0, fp.age);
        let (sn, cs) = fp.ang.sin_cos();
        let ext = len * 0.6;
        let (x0, x1) = ((fp.x - ext).floor() as i32, (fp.x + ext).ceil() as i32);
        let (y0, y1) = (((fp.y - ext) / ASPECT).floor() as i32, ((fp.y + ext) / ASPECT).ceil() as i32);
        let seed = (fp.fi * 5 + fp.k) as f32 * 1.7;
        for y in y0.max(0)..=y1.min(self.rows - 1) {
            for x in x0.max(0)..=x1.min(self.cols - 1) {
                let (dx, dy) = (x as f32 - fp.x, y as f32 * ASPECT - fp.y);
                let a = dx * cs + dy * sn + len * 0.5;
                let c = (-dx * sn + dy * cs) / squash;
                if let Some((s, w, d)) = sakura_petal(&self.prof, a, c, len, wid) {
                    let v = sakura_tone(s, w, seed) * fade * (0.55 + 0.45 * squash);
                    let bg = self.layer.bg[(y * self.cols + x) as usize].bg;
                    let cell = if d * squash < 1.1 { self.petal.solid(0.7 * fade, bg) } else { self.petal.cell(v, bg, x, y) };
                    if cell.ch != ' ' {
                        self.layer.put_cell(g, x, y, cell);
                    }
                }
            }
        }
    }
}

impl Effect for Halftone {
    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (cols, rows) = (g.cols as i32, g.rows as i32);
        self.cols = cols;
        self.rows = rows;
        let [petal, shadow, _, heart, bg] = self.col;
        self.petal = Tone::duo(bg, shadow, petal);
        self.heart = Tone::duo(bg, color::lerp(shadow, heart, 0.5), heart);
        self.bgs = (0..cols * rows).map(|i| vignette(bg, i % cols, i / cols, cols, rows)).collect();
        let (w, h) = (cols as f32, rows as f32 * ASPECT);
        let r = (w * 0.13).min(h * 0.27).max(2.0);
        let (mx, my) = (w * 0.5, h * 0.5);
        let spec = [(mx + r * 1.1, my - r * 0.25, 0.3f32, 1.0f32), (mx - r * 1.15, my - r * 0.6, -0.5, 1.03), (mx - r * 0.25, my + r * 0.85, 1.1, 1.06)];
        for (j, &(x, y, rot, sc)) in spec.iter().enumerate() {
            self.fl[j] = Blossom { x, y, r: r * sc, rot0: rot, ph: j as f32 * 2.1, grow: [1.0; 5], ..Default::default() };
        }
        self.fall = FallPetal::default();
        self.next = cx.rng.range(4.0, 7.0);
        let y0 = (((my - r * 1.7) / ASPECT).floor() as i32).max(0);
        let y1 = (((my + r * 1.95) / ASPECT).ceil() as i32 + 1).min(rows);
        self.bx0 = ((mx - r * 2.3).floor() as i32).max(0);
        self.bx1 = ((mx + r * 2.15).ceil() as i32).min(cols);
        self.sweep.reset(y0, y1);
        self.pose(cx.t);
        for y in 0..rows {
            for x in 0..cols {
                g.cells[(y * cols + x) as usize] = self.shade(x, y);
            }
        }
        self.layer.capture(g);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        if g.cols as i32 != self.cols || g.rows as i32 != self.rows {
            self.init(g, cx);
            return;
        }
        let dt = cx.dt;
        self.layer.restore(g);
        // odrywanie i odrastanie płatków
        self.next -= dt;
        if self.next <= 0.0 && !self.fall.on {
            self.next = cx.rng.range(7.0, 13.0);
            let fi = cx.rng.below(HB_N);
            let k = cx.rng.below(5);
            let f = &mut self.fl[fi];
            if f.grow[k] >= 1.0 {
                f.grow[k] = -1.0;
                let phi = f.rot + k as f32 * TAU / 5.0;
                self.fall = FallPetal {
                    on: true,
                    fi,
                    k,
                    x: f.x + f.ox + phi.cos() * f.r * 0.5,
                    y: f.y + f.oy + phi.sin() * f.r * 0.5,
                    vx: cx.rng.range(0.5, 2.0),
                    vy: 0.0,
                    ang: phi,
                    spin: cx.rng.range(-0.5, 0.5),
                    tumble: 0.0,
                    tspeed: cx.rng.range(0.6, 1.3),
                    age: 0.0,
                };
            }
        }
        if self.fall.on {
            let fp = &mut self.fall;
            fp.age += dt;
            fp.vy = (fp.vy + 3.0 * dt).min(4.5);
            fp.x += (fp.vx + 1.2 * (fp.age * 0.9).sin()) * dt;
            fp.y += fp.vy * dt;
            fp.ang += fp.spin * dt;
            fp.tumble += fp.tspeed * dt;
            if fp.age > 10.0 || fp.y > (self.rows as f32 + 8.0) * ASPECT {
                fp.on = false;
                self.fl[fp.fi].grow[fp.k] = 0.0;
            }
        }
        for f in &mut self.fl {
            for gk in &mut f.grow {
                if (0.0..1.0).contains(gk) {
                    *gk = (*gk + dt / 7.0).min(1.0);
                }
            }
        }
        self.pose(cx.t);
        let k = self.sweep.take(dt, 0.4);
        for _ in 0..k {
            let y = self.sweep.next();
            for x in self.bx0..self.bx1 {
                let c = self.shade(x, y);
                self.layer.set_bg(g, (y * self.cols + x) as usize, c);
            }
        }
        self.draw_stamens(g);
        self.draw_fall(g);
    }

    fn colors(&self) -> &'static [ColorSlot] {
        &HB_COLORS
    }

    fn set_colors(&mut self, c: &[u32]) {
        for (i, s) in HB_COLORS.iter().enumerate() {
            self.col[i] = c.get(i).copied().unwrap_or(s.default);
        }
    }
}


// ===========================================================================
// Płótno pikseli z wygładzanymi kreskami (wspólne)
// ===========================================================================
//
// Piksel = 1 kolumna × pół wiersza (prawie kwadrat). Kreski stawiamy jako
// ciąg "kropel pędzla" z miękkim brzegiem (pokrycie 0..255). Komórka to
// półblok ▀: kolor znaku = górny piksel, tło = dolny.

/// Płótno: pokrycie i numer tonu (koloru z palety) dla każdego piksela.
struct Canvas {
    w: i32,
    h: i32,
    cov: Vec<u8>,
    tone: Vec<u8>,
}

impl Canvas {
    fn new() -> Canvas {
        Canvas { w: 0, h: 0, cov: Vec::new(), tone: Vec::new() }
    }

    fn reset(&mut self, cols: i32, rows: i32) {
        self.w = cols;
        self.h = rows * 2;
        let n = (self.w * self.h) as usize;
        self.cov.clear();
        self.cov.resize(n, 0);
        self.tone.clear();
        self.tone.resize(n, 0);
    }

    /// Czyści prostokąt komórek [x0, x1) × [y0, y1).
    fn clear_cells(&mut self, x0: i32, y0: i32, x1: i32, y1: i32) {
        let (x0, x1) = (x0.max(0), x1.min(self.w));
        for py in (y0 * 2).max(0)..(y1 * 2).min(self.h) {
            let o = (py * self.w) as usize;
            if x1 > x0 {
                self.cov[o + x0 as usize..o + x1 as usize].fill(0);
            }
        }
    }

    /// Kropla pędzla: środek (x, y) w jednostkach szerokości komórki, promień r.
    #[inline]
    fn dab(&mut self, x: f32, y: f32, r: f32, tone: u8, strength: f32) {
        // środek piksela (px, py): x = px, y = py - 0.5 (wiersz komórki = y / 2)
        let (xa, xb) = ((x - r - 0.5).ceil() as i32, (x + r + 0.5).floor() as i32);
        let (ya, yb) = ((y - r).ceil() as i32, (y + r + 1.0).floor() as i32);
        for py in ya.max(0)..=yb.min(self.h - 1) {
            let fy = py as f32 - 0.5 - y;
            for px in xa.max(0)..=xb.min(self.w - 1) {
                let fx = px as f32 - x;
                let d = (fx * fx + fy * fy).sqrt();
                let c = ((r + 0.5 - d).min(1.0) * strength).max(0.0);
                if c <= 0.0 {
                    continue;
                }
                let i = (py * self.w + px) as usize;
                let c = (c * 255.0) as u8;
                if c >= self.cov[i] {
                    self.cov[i] = c;
                    self.tone[i] = tone;
                }
            }
        }
    }

    /// Kreska wzdłuż łamanej; promień i ton zmieniają się wzdłuż niej.
    fn stroke(&mut self, pts: &[(f32, f32)], r0: f32, r1: f32, tone: impl Fn(f32) -> u8, strength: f32) {
        if pts.len() < 2 {
            return;
        }
        let nseg = (pts.len() - 1) as f32;
        for (k, w) in pts.windows(2).enumerate() {
            let (dx, dy) = (w[1].0 - w[0].0, w[1].1 - w[0].1);
            let n = ((dx * dx + dy * dy).sqrt() / 0.45).ceil().max(1.0) as i32;
            for j in 0..n {
                let t = j as f32 / n as f32;
                let u = (k as f32 + t) / nseg;
                self.dab(w[0].0 + dx * t, w[0].1 + dy * t, r0 + (r1 - r0) * u, tone(u), strength);
            }
        }
    }

    /// Kolor piksela: tło zmieszane z tonem wg pokrycia (8 poziomów).
    #[inline]
    fn px(&self, i: usize, bg: u32, pal: &[u32]) -> u32 {
        let c = self.cov[i];
        if c < 16 {
            return bg;
        }
        let q = ((c as u32 * 8 + 127) / 255) as f32 / 8.0;
        color::lerp(bg, pal[self.tone[i] as usize], q)
    }
}

/// Komórka z dwóch kolorów pikseli (górny, dolny).
#[inline]
fn half_px(top: u32, bot: u32, bg: u32) -> Cell {
    if top == bot {
        if top == bg {
            Cell::new(' ', bg, bg)
        } else {
            Cell::new('█', top, top)
        }
    } else {
        Cell::new('▀', top, bot)
    }
}

/// Zawijas: łodyżka o lekkiej krzywiźnie, potem spirala logarytmiczna
/// (promień od `r0` maleje do ok. 1/3 przez `turns` obrotów). Punkty w
/// jednostkach szerokości komórki dopisywane do `out`.
fn scroll_curve(x: f32, y: f32, ang: f32, side: f32, stem: f32, r0: f32, turns: f32, out: &mut Vec<(f32, f32)>) {
    let ds = 0.5;
    let (mut px, mut py, mut a) = (x, y, ang);
    out.push((px, py));
    let mut s = 0.0;
    while s < stem {
        a += side * 0.04 * ds;
        px += a.cos() * ds;
        py += a.sin() * ds;
        out.push((px, py));
        s += ds;
    }
    let phi_max = turns * TAU;
    let b = (3.0f32).ln() / phi_max;
    let mut phi = 0.0;
    while phi < phi_max && out.len() < 400 {
        let rho = (r0 * (-b * phi).exp()).max(0.6);
        let dphi = ds / rho;
        phi += dphi;
        a += side * dphi;
        px += a.cos() * ds;
        py += a.sin() * ds;
        out.push((px, py));
    }
}

// ===========================================================================
// Pajęcze lilie (higanbana)
// ===========================================================================
//
// Ciemnoszary filigran pnączy rysuje się stopniowo, kreska po kresce, i
// zostaje; po pnączu co jakiś czas przesuwa się blask. Karmazynowe lilie
// mają faliste, odgięte płatki i długie pręciki, które powoli się kołyszą.

const HG_COLORS: [ColorSlot; 5] = [
    ColorSlot { id: "petals", name: "Petals", default: 0x7C1020 },
    ColorSlot { id: "stamens", name: "Stamens", default: 0x8E1C2C },
    ColorSlot { id: "ornament", name: "Ornament", default: 0x313138 },
    ColorSlot { id: "glint", name: "Glint", default: 0x9C968E },
    ColorSlot { id: "bg", name: "Background", default: 0x040405 },
];
const HG_LILIES: usize = 3;
const HG_STAMENS: usize = 12;
const HG_PETALS: usize = 13;
/// Szybkość rysowania pnącza i zawijasów (jednostki szerokości komórki / s).
const HG_VINE_SPEED: f32 = 60.0;
const HG_SCROLL_SPEED: f32 = 14.0;
/// Odświeżanie lilii (na sekundę).
const HG_HZ: f32 = 8.0;

// tony palety
const HT_ORN: u8 = 1;
const HT_ORN2: u8 = 2;
const HT_GLINT: u8 = 3;
/// Płatki: 8 odcieni od 4, pręciki: 8 odcieni od 12, pylniki 20.
const HT_PET: u8 = 4;
const HT_STAM: u8 = 12;
const HT_ANTH: u8 = 20;

#[derive(Clone, Copy, Default)]
struct Lily {
    x: f32,
    y: f32,
    r: f32,
    rot: f32,
    ph: f32,
    /// Prostokąt komórek [x0, x1) × [y0, y1).
    bx: (i32, i32, i32, i32),
}

/// Kropla ornamentu: chwila narysowania, środek, promień, ton.
#[derive(Clone, Copy)]
struct InkDab {
    birth: f32,
    x: f32,
    y: f32,
    r: f32,
    tone: u8,
}

struct Higanbana {
    col: [u32; 5],
    layer: Layer,
    cols: i32,
    rows: i32,
    lilies: [Lily; HG_LILIES],
    orn: Canvas,
    lil: Canvas,
    dabs: Vec<InkDab>,
    ptr: usize,
    /// Punkty głównego pnącza (do przesuwającego się blasku).
    vine: Vec<(f32, f32)>,
    pal: Vec<u32>,
    bgs: Vec<u32>,
    t0: f32,
    acc: f32,
}

impl Higanbana {
    fn new() -> Higanbana {
        let mut h = Higanbana {
            col: [0; 5],
            layer: Layer::new(),
            cols: 0,
            rows: 0,
            lilies: [Lily::default(); HG_LILIES],
            orn: Canvas::new(),
            lil: Canvas::new(),
            dabs: Vec::new(),
            ptr: 0,
            vine: Vec::new(),
            pal: Vec::new(),
            bgs: Vec::new(),
            t0: 0.0,
            acc: 0.0,
        };
        h.set_colors(&[]);
        h
    }

    /// Kreska ornamentu rozpisana na krople z czasem narysowania.
    #[allow(clippy::too_many_arguments)]
    /// Grubość: od `r0` do `r1` plus zgrubienie `sw` w środku (kreska kaligraficzna).
    fn add_stroke(&mut self, pts: &[(f32, f32)], birth0: f32, speed: f32, r0: f32, r1: f32, sw: f32, tone: u8) {
        let mut s = 0.0;
        let total: f32 = pts.windows(2).map(|w| ((w[1].0 - w[0].0).powi(2) + (w[1].1 - w[0].1).powi(2)).sqrt()).sum::<f32>().max(1e-3);
        for w in pts.windows(2) {
            let (dx, dy) = (w[1].0 - w[0].0, w[1].1 - w[0].1);
            let l = (dx * dx + dy * dy).sqrt();
            let n = (l / 0.45).ceil().max(1.0) as i32;
            for j in 0..n {
                let t = j as f32 / n as f32;
                let u = (s + l * t) / total;
                let r = r0 + (r1 - r0) * u + sw * (PI * u.powf(0.7)).sin();
                self.dabs.push(InkDab { birth: birth0 + (s + l * t) / speed, x: w[0].0 + dx * t, y: w[0].1 + dy * t, r, tone });
            }
            s += l;
        }
    }

    /// Komórka: tło + ornament + lilie (`glint` – rozjaśnienie ornamentu).
    #[inline]
    fn compose(&self, x: i32, y: i32, glint: f32) -> Cell {
        let ci = (y * self.cols + x) as usize;
        let bg = self.bgs[ci];
        let mut c = [bg; 2];
        for (h, cc) in c.iter_mut().enumerate() {
            let i = ((y * 2 + h as i32) * self.cols + x) as usize;
            let mut v = self.orn.px(i, bg, &self.pal);
            if glint > 0.0 && self.orn.cov[i] > 16 {
                v = color::lerp(v, self.pal[HT_GLINT as usize], glint);
            }
            *cc = if self.lil.cov[i] >= 16 { self.lil.px(i, v, &self.pal) } else { v };
        }
        half_px(c[0], c[1], bg)
    }

    /// Rysuje lilię `li` na płótnie lilii.
    fn paint_lily(&mut self, li: usize, t: f32) {
        let l = self.lilies[li];
        let mut pts = [(0.0f32, 0.0f32); 17];
        // pręciki: długie łuki na boki i w górę, końce wygięte ku górze
        for k in 0..HG_STAMENS {
            let h = hash2(li as i32 * 37 + k as i32, 11);
            let r1 = (h & 255) as f32 / 255.0;
            let r2 = (h >> 8 & 255) as f32 / 255.0;
            let a = l.rot - PI - 0.2 + (PI + 0.4) * (k as f32 + 0.25 + r1 * 0.5) / HG_STAMENS as f32;
            let len = l.r * (0.7 + 0.42 * r2);
            let sway = 0.08 * (t * 0.42 + k as f32 * 0.7 + l.ph).sin();
            let turn = if a.cos() < 0.0 { 1.0 } else { -1.0 } * (0.35 + 0.65 * a.cos().abs());
            let (mut x, mut y) = (l.x, l.y);
            for (i, p) in pts.iter_mut().enumerate() {
                let s = i as f32 / 16.0;
                *p = (x, y);
                let th = a + turn * s * s + sway * s;
                x += th.cos() * len / 16.0;
                y += th.sin() * len / 16.0;
            }
            self.lil.stroke(&pts, 0.42, 0.32, |u| HT_STAM + ((0.2 + u * 0.8) * 7.0) as u8, 1.0);
            let (ex, ey) = pts[16];
            self.lil.dab(ex, ey, 0.75, if h >> 20 & 3 == 0 { HT_ANTH } else { HT_STAM + 7 }, 1.0);
        }
        // płatki: wąskie, faliste, mocno odgięte do tyłu
        for j in 0..HG_PETALS {
            let h = hash2(li as i32 * 53 + j as i32, 5);
            let r1 = (h & 255) as f32 / 255.0;
            let r2 = (h >> 8 & 255) as f32 / 255.0;
            let b = l.rot + j as f32 * TAU / HG_PETALS as f32 + (r1 - 0.5) * 0.4;
            let len = l.r * (0.3 + 0.16 * r2);
            let curl = if h >> 16 & 1 == 0 { 2.4 } else { -2.4 } * (0.8 + 0.4 * r1);
            let sway = 0.04 * (t * 0.35 + j as f32 + l.ph).sin();
            let (mut x, mut y) = (l.x, l.y);
            for (i, p) in pts.iter_mut().enumerate() {
                let s = i as f32 / 16.0;
                // falisty brzeg: drobne odchylenia w poprzek
                let a = b + sway + curl * s.powf(1.6);
                let wv = 0.35 * (s * 18.0 + j as f32).sin() * s;
                *p = (x - a.sin() * wv, y + a.cos() * wv);
                x += a.cos() * len / 16.0;
                y += a.sin() * len / 16.0;
            }
            self.lil.stroke(&pts, 1.25, 0.35, |u| HT_PET + ((0.25 + u * 0.75).min(1.0) * 7.0) as u8, 1.0);
        }
        // środek
        self.lil.dab(l.x, l.y, 1.6, HT_PET + 5, 1.0);
    }
}

impl Effect for Higanbana {
    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (cols, rows) = (g.cols as i32, g.rows as i32);
        self.cols = cols;
        self.rows = rows;
        let [petal, stamen, orn, glint, bg] = self.col;
        // paleta tonów
        self.pal = vec![bg; 21];
        self.pal[HT_ORN as usize] = orn;
        self.pal[HT_ORN2 as usize] = color::lerp(bg, orn, 0.7);
        self.pal[HT_GLINT as usize] = glint;
        for k in 0..8 {
            let v = k as f32 / 7.0;
            self.pal[HT_PET as usize + k] = color::lerp(color::scale(petal, 0.55), color::lerp(petal, stamen, 0.3), v);
            self.pal[HT_STAM as usize + k] = color::lerp(color::scale(stamen, 0.6), stamen, v);
        }
        self.pal[HT_ANTH as usize] = color::lerp(stamen, glint, 0.45);
        self.orn.reset(cols, rows);
        self.lil.reset(cols, rows);
        let (w, h) = (cols as f32, rows as f32 * ASPECT);
        // główne pnącze: łagodna litera S od lewego dołu do prawej góry
        let ctrl = [(0.02, 1.04), (0.16, 0.88), (0.3, 0.66), (0.44, 0.58), (0.58, 0.62), (0.72, 0.5), (0.85, 0.32), (0.99, 0.1)];
        let mut vine: Vec<(f32, f32)> = Vec::new();
        for s in 0..ctrl.len() - 1 {
            let p = |i: usize| {
                let i = i.min(ctrl.len() - 1);
                (ctrl[i].0 * w, ctrl[i].1 * h)
            };
            let (p0, p1, p2, p3) = (p(s.saturating_sub(1)), p(s), p(s + 1), p(s + 2));
            for k in 0..24 {
                let t = k as f32 / 24.0;
                let (t2, t3) = (t * t, t * t * t);
                let f = |a: f32, b: f32, c: f32, d: f32| 0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2 + (3.0 * b - a - 3.0 * c + d) * t3);
                vine.push((f(p0.0, p1.0, p2.0, p3.0), f(p0.1, p1.1, p2.1, p3.1)));
            }
        }
        vine.push((ctrl[ctrl.len() - 1].0 * w, ctrl[ctrl.len() - 1].1 * h));
        let mut arc = vec![0.0f32; vine.len()];
        for i in 1..vine.len() {
            let (dx, dy) = (vine[i].0 - vine[i - 1].0, vine[i].1 - vine[i - 1].1);
            arc[i] = arc[i - 1] + (dx * dx + dy * dy).sqrt();
        }
        let total = arc[arc.len() - 1].max(1.0);
        let scale = (h / 126.0).clamp(0.25, 2.0);
        self.dabs.clear();
        self.add_stroke(&vine, 0.0, HG_VINE_SPEED, 0.9 * scale.max(0.6), 0.45, 0.2, HT_ORN);
        // zawijasy po obu stronach pnącza
        let rng = &mut cx.rng;
        let mut buf: Vec<(f32, f32)> = Vec::new();
        let mut i = 5;
        let mut side = 1.0f32;
        let mut extra: Vec<(Vec<(f32, f32)>, f32, f32, f32, f32, u8)> = Vec::new();
        while i + 2 < vine.len() {
            let (px, py) = vine[i];
            let (dx, dy) = (vine[i + 1].0 - px, vine[i + 1].1 - py);
            let tang = dy.atan2(dx);
            let birth = arc[i] / HG_VINE_SPEED;
            let stem = rng.range(4.0, 14.0) * scale;
            let r0 = rng.range(3.5, 6.5) * scale;
            buf.clear();
            scroll_curve(px, py, tang + side * rng.range(0.45, 0.9), side, stem, r0, rng.range(0.9, 1.4), &mut buf);
            extra.push((buf.clone(), birth, 0.5 * scale.max(0.6), 0.25, 0.35, HT_ORN));
            // mniejszy zawijas w drugą stronę, odchodzący od łodyżki
            if buf.len() > 10 && rng.chance(0.7) {
                let j = (stem / 0.5) as usize / 2 + 1;
                let j = j.min(buf.len() - 2);
                let (qx, qy) = buf[j];
                let t2 = (buf[j + 1].1 - qy).atan2(buf[j + 1].0 - qx);
                let mut b2: Vec<(f32, f32)> = Vec::new();
                scroll_curve(qx, qy, t2 - side * 0.8, -side, stem * 0.4, r0 * 0.55, 1.0, &mut b2);
                extra.push((b2, birth + j as f32 * 0.5 / HG_SCROLL_SPEED, 0.4, 0.22, 0.2, HT_ORN2));
            }
            // kolec
            if rng.chance(0.45) {
                let mut b3: Vec<(f32, f32)> = Vec::new();
                scroll_curve(px, py, tang - side * 1.0, -side, 2.5 * scale, 1.8 * scale, 0.15, &mut b3);
                extra.push((b3, birth, 0.6, 0.15, 0.0, HT_ORN2));
            }
            side = -side;
            i += (rng.range(4.0, 7.0) * scale.sqrt()).max(2.0) as usize;
        }
        for (pts, birth, r0, r1, sw, tone) in extra {
            self.add_stroke(&pts, birth, HG_SCROLL_SPEED, r0, r1, sw, tone);
        }
        self.dabs.sort_by(|a, b| a.birth.partial_cmp(&b.birth).unwrap_or(std::cmp::Ordering::Equal));
        self.vine = vine.clone();
        // lilie przy pnączu
        let r = (h * 0.3).min(w * 0.13).max(2.0);
        for (k, &u) in [0.27f32, 0.55, 0.83].iter().enumerate() {
            let target = u * total;
            let idx = arc.iter().position(|&a| a >= target).unwrap_or(0).min(vine.len() - 2);
            let (px, py) = vine[idx];
            let (dx, dy) = (vine[idx + 1].0 - px, vine[idx + 1].1 - py);
            let l = (dx * dx + dy * dy).sqrt().max(1e-3);
            let s = if k % 2 == 0 { -1.0 } else { 1.0 };
            let rr = r * [1.0, 1.1, 0.9][k];
            let (x, y) = (px - dy / l * rr * 0.15 * s, py + dx / l * rr * 0.15 * s);
            let bx = (((x - rr * 1.3).floor()) as i32, ((y - rr * 1.3) / ASPECT).floor() as i32, ((x + rr * 1.3).ceil()) as i32 + 1, ((y + rr * 0.8) / ASPECT).ceil() as i32 + 1);
            let bx = (bx.0.max(0), bx.1.max(0), bx.2.min(cols), bx.3.min(rows));
            self.lilies[k] = Lily { x, y, r: rr, rot: [0.2, -0.15, 0.3][k], ph: k as f32 * 1.9, bx };
        }
        // tło: winieta i delikatna czerwona poświata pod liliami
        let glow = color::lerp(bg, petal, 0.14);
        self.bgs = vec![bg; (cols * rows) as usize];
        for y in 0..rows {
            for x in 0..cols {
                let mut b = vignette(bg, x, y, cols, rows);
                for l in &self.lilies {
                    let (dx, dy) = (x as f32 - l.x, y as f32 * ASPECT - l.y);
                    let d = (dx * dx + dy * dy).sqrt() / (l.r * 0.85);
                    if d < 1.0 {
                        b = glow_bg(b, glow, d, 1.0);
                    }
                }
                self.bgs[(y * cols + x) as usize] = b;
            }
        }
        self.ptr = 0;
        self.t0 = cx.t;
        self.acc = 1.0;
        for y in 0..rows {
            for x in 0..cols {
                let b = self.bgs[(y * cols + x) as usize];
                g.cells[(y * cols + x) as usize] = Cell::new(' ', b, b);
            }
        }
        self.layer.capture(g);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        if g.cols as i32 != self.cols || g.rows as i32 != self.rows {
            self.init(g, cx);
            return;
        }
        self.layer.restore(g);
        let t = cx.t - self.t0;
        // nowe krople ornamentu
        while self.ptr < self.dabs.len() && self.dabs[self.ptr].birth <= t {
            let d = self.dabs[self.ptr];
            self.orn.dab(d.x, d.y, d.r, d.tone, 1.0);
            let (x0, x1) = ((d.x - d.r - 1.0).floor() as i32, (d.x + d.r + 1.0).ceil() as i32);
            let (y0, y1) = (((d.y - d.r - 1.0) / ASPECT).floor() as i32, ((d.y + d.r + 1.0) / ASPECT).ceil() as i32);
            for y in y0.max(0)..=y1.min(self.rows - 1) {
                for x in x0.max(0)..=x1.min(self.cols - 1) {
                    let c = self.compose(x, y, 0.0);
                    self.layer.set_bg(g, (y * self.cols + x) as usize, c);
                }
            }
            self.ptr += 1;
        }
        // lilie (ok. 8 razy na sekundę)
        self.acc += cx.dt;
        if self.acc >= 1.0 / HG_HZ {
            self.acc = 0.0;
            for li in 0..HG_LILIES {
                let b = self.lilies[li].bx;
                self.lil.clear_cells(b.0, b.1, b.2, b.3);
                self.paint_lily(li, cx.t);
            }
            for li in 0..HG_LILIES {
                let b = self.lilies[li].bx;
                for y in b.1..b.3 {
                    for x in b.0..b.2 {
                        let c = self.compose(x, y, 0.0);
                        self.layer.set_bg(g, (y * self.cols + x) as usize, c);
                    }
                }
            }
        }
        // blask przesuwający się po pnączu co ok. 14 s
        let n = self.vine.len();
        if n > 1 && self.ptr >= self.dabs.len() / 3 {
            let ph = ((t * 0.071).fract() * 1.5 - 0.25) * n as f32;
            let c0 = ph as i32;
            let mut last = (i32::MIN, i32::MIN);
            for d in -8..=8 {
                let j = c0 + d;
                if j < 0 || j >= n as i32 {
                    continue;
                }
                let (vx, vy) = self.vine[j as usize];
                let (x, y) = (vx.round() as i32, (vy / ASPECT).round() as i32);
                if (x, y) == last || x < 0 || y < 0 || x >= self.cols || y >= self.rows {
                    continue;
                }
                last = (x, y);
                let f = quant((1.0 - d.abs() as f32 / 9.0) * 0.4, 4);
                let c = self.compose(x, y, f);
                self.layer.put_cell(g, x, y, c);
            }
        }
    }

    fn colors(&self) -> &'static [ColorSlot] {
        &HG_COLORS
    }

    fn set_colors(&mut self, c: &[u32]) {
        for (i, s) in HG_COLORS.iter().enumerate() {
            self.col[i] = c.get(i).copied().unwrap_or(s.default);
        }
    }
}

// ===========================================================================
// Róża w rastrze
// ===========================================================================
//
// Róża widziana z góry: płatki ułożone spiralnie (kąt złoty), wewnętrzne
// leżą wyżej i zasłaniają zewnętrzne. Widoczny płatek w punkcie to pierwszy
// (od środka), którego brzeg leży dalej niż punkt. Jasny jest tylko brzeg
// płatka, w głąb – cień; głęboka czerwień zostaje w zagłębieniach i w sercu.

const RS_COLORS: [ColorSlot; 5] = [
    ColorSlot { id: "petals", name: "Petals", default: 0xA89C9C },
    ColorSlot { id: "crimson", name: "Deep crimson", default: 0x6E0E1C },
    ColorSlot { id: "shadow", name: "Shadow", default: 0x2E2A30 },
    ColorSlot { id: "leaves", name: "Leaves", default: 0x28302A },
    ColorSlot { id: "bg", name: "Background", default: 0x050406 },
];
const RS_N: usize = 16;
const RS_LEAVES: usize = 5;
const GOLDEN: f32 = 2.399_963;

struct Rose {
    col: [u32; 5],
    layer: Layer,
    sweep: Sweep,
    cols: i32,
    rows: i32,
    cx: f32,
    cy: f32,
    r: f32,
    bx0: i32,
    bx1: i32,
    /// Płatki w tej klatce: kąt środka, promień brzegu, połowa rozpiętości.
    phi: [f32; RS_N],
    rad: [f32; RS_N],
    span: [f32; RS_N],
    grey: Tone,
    red: Tone,
    leaf: Tone,
    leaves: [Leaf; RS_LEAVES],
    leaf_prof: [f32; 65],
    bgs: Vec<u32>,
}

impl Rose {
    fn new() -> Rose {
        let t = Tone { fg: [0; HT] };
        let l = Leaf { x: 0.0, y: 0.0, ux: 1.0, uy: 0.0, len: 1.0, wid: 0.3, bend: 0.0 };
        let mut r = Rose {
            col: [0; 5],
            layer: Layer::new(),
            sweep: Sweep::new(),
            cols: 0,
            rows: 0,
            cx: 0.0,
            cy: 0.0,
            r: 1.0,
            bx0: 0,
            bx1: 0,
            phi: [0.0; RS_N],
            rad: [1.0; RS_N],
            span: [1.0; RS_N],
            grey: t,
            red: t,
            leaf: t,
            leaves: [l; RS_LEAVES],
            leaf_prof: profile_lut(0.9, 0.7),
            bgs: Vec::new(),
        };
        r.set_colors(&[]);
        r
    }

    /// Ustawia płatki: powolny obrót i oddech (rozwijanie się).
    fn pose(&mut self, t: f32) {
        let rot = t * 0.035;
        let open = 0.5 + 0.5 * (t * TAU / 46.0 - 1.2).sin();
        for i in 0..RS_N {
            let f = i as f32 / (RS_N - 1) as f32;
            // zewnętrzne płatki rozchylają się bardziej
            let o = 0.86 + 0.14 * open * f;
            self.phi[i] = i as f32 * GOLDEN + rot * (1.0 + 0.6 * (1.0 - f));
            self.rad[i] = self.r * (0.1 + 0.9 * f.powf(0.8)) * o;
            self.span[i] = PI * (0.7 - 0.36 * f);
        }
    }

    fn shade(&self, x: i32, y: i32) -> Cell {
        let ci = (y * self.cols + x) as usize;
        let bg = self.bgs[ci];
        let px = x as f32 - self.cx;
        let py = (y as f32 - self.cy) * ASPECT;
        let r = (px * px + py * py).sqrt();
        if r < self.r * 1.4 {
            let th = py.atan2(px);
            // światło z lewej góry – z położenia punktu, bez sin/cos
            let lit = 0.86 + 0.14 * (-0.6 * px - 0.8 * py) / r.max(0.01);
            for i in 0..RS_N {
                let mut d = th - self.phi[i];
                d -= TAU * (d / TAU).round();
                let a = d / self.span[i];
                if a.abs() >= 1.0 {
                    continue;
                }
                // brzeg płatka: wybrzuszony łuk z lekko zawiniętym czubkiem
                let f = i as f32 / (RS_N - 1) as f32;
                let tip = if f > 0.5 { 0.07 * (1.0 - a.abs() * 3.0).max(0.0) } else { 0.0 };
                // wybrzuszenie: przybliżenie cos(a·π/2) parabolą, drobna fala brzegu
                let wave = 0.03 * (1.0 - 2.0 * ((a * 0.8 + i as f32 * 0.37).fract() - 0.5).abs() * 2.0);
                let edge = self.rad[i] * (1.0 + 0.2 * (1.0 - a * a) - 0.12 * a * a + wave + tip);
                if r >= edge {
                    continue;
                }
                let depth = edge - r;
                // jasny brzeg (punkt skupienia), w głąb płatka szybki cień
                if depth < 1.2 {
                    let v = (0.62 + 0.38 * f) * (1.0 - 0.3 * a.abs().powi(2)) * lit;
                    return if f < 0.2 { self.red.solid(v, bg) } else { self.grey.solid(v, bg) };
                }
                // pod samym brzegiem wąski cień, dalej odbite światło gaśnie w głąb
                let fall = (-(depth - 1.2) / (1.2 + self.rad[i] * 0.08)).exp() * smoothstep(1.2, 3.2, depth);
                let v = (0.02 + 0.4 * fall) * (1.0 - 0.6 * a.abs().powi(3)) * (0.55 + 0.45 * f) * lit;
                // w zagłębieniach i w sercu róży – głęboka czerwień
                return if f < 0.25 { self.red.cell(v * 1.8, bg, x, y) } else if fall < 0.35 { self.red.cell(v * 1.3, bg, x, y) } else { self.grey.cell(v, bg, x, y) };
            }
        }
        // liście pod różą
        let (wx, wy) = (x as f32, y as f32 * ASPECT);
        for lf in &self.leaves {
            if let Some(v) = lf.tone(&self.leaf_prof, wx, wy) {
                return self.leaf.cell(v * 0.55, bg, x, y);
            }
        }
        self.layer.bg[ci]
    }
}

impl Effect for Rose {
    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (cols, rows) = (g.cols as i32, g.rows as i32);
        self.cols = cols;
        self.rows = rows;
        let [petal, crimson, shadow, leaf, bg] = self.col;
        self.grey = Tone::duo(bg, shadow, petal);
        self.red = Tone::duo(bg, color::lerp(shadow, crimson, 0.6), color::lerp(crimson, petal, 0.25));
        self.leaf = Tone::duo(bg, color::lerp(bg, leaf, 0.7), color::lerp(leaf, petal, 0.25));
        self.cx = (cols as f32 - 1.0) / 2.0;
        self.cy = (rows as f32 - 1.0) / 2.0;
        self.r = (cols as f32 * 0.21).min(rows as f32 * ASPECT * 0.38).max(2.0);
        let (wx, wy) = (self.cx, self.cy * ASPECT);
        for k in 0..RS_LEAVES {
            let a = -0.4 + k as f32 * TAU / RS_LEAVES as f32 + 0.3 * (k % 2) as f32;
            let d = self.r * 0.55;
            self.leaves[k] = Leaf { x: wx + a.cos() * d, y: wy + a.sin() * d, ux: a.cos(), uy: a.sin(), len: self.r * (0.7 + 0.12 * (k % 3) as f32), wid: 0.3, bend: 0.06 * if k % 2 == 0 { 1.0 } else { -1.0 } };
        }
        self.bgs = (0..cols * rows).map(|i| vignette(bg, i % cols, i / cols, cols, rows)).collect();
        for i in 0..(cols * rows) as usize {
            let b = self.bgs[i];
            g.cells[i] = Cell::new(' ', b, b);
        }
        self.layer.capture(g);
        let ext = self.r * 1.5;
        let y0 = ((self.cy - ext / ASPECT).floor() as i32).max(0);
        let y1 = ((self.cy + ext / ASPECT).ceil() as i32 + 1).min(rows);
        self.bx0 = ((self.cx - ext).floor() as i32).max(0);
        self.bx1 = ((self.cx + ext).ceil() as i32 + 1).min(cols);
        self.sweep.reset(y0, y1);
        self.pose(cx.t);
        for y in y0..y1 {
            for x in self.bx0..self.bx1 {
                g.cells[(y * cols + x) as usize] = self.shade(x, y);
            }
        }
        self.layer.capture(g);
        // warstwa bazowa poza różą zostaje tłem
        for i in 0..(cols * rows) as usize {
            let b = self.bgs[i];
            if g.cells[i].ch == ' ' {
                self.layer.bg[i] = Cell::new(' ', b, b);
            }
        }
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        if g.cols as i32 != self.cols || g.rows as i32 != self.rows {
            self.init(g, cx);
            return;
        }
        self.pose(cx.t);
        let k = self.sweep.take(cx.dt, 0.6);
        for _ in 0..k {
            let y = self.sweep.next();
            for x in self.bx0..self.bx1 {
                let i = (y * self.cols + x) as usize;
                let b = self.bgs[i];
                // `shade` sięga do warstwy po tło – podajemy czyste tło
                self.layer.bg[i] = Cell::new(' ', b, b);
                let c = self.shade(x, y);
                self.layer.bg[i] = c;
                g.cells[i] = c;
            }
        }
    }

    fn colors(&self) -> &'static [ColorSlot] {
        &RS_COLORS
    }

    fn set_colors(&mut self, c: &[u32]) {
        for (i, s) in RS_COLORS.iter().enumerate() {
            self.col[i] = c.get(i).copied().unwrap_or(s.default);
        }
    }
}

// ===========================================================================
// Obraz z pikseli z warstwą nakładki (wspólne)
// ===========================================================================

/// Szybkie mieszanie kolorów w liczbach całkowitych (t = 0..256).
#[inline]
fn mix8(a: u32, b: u32, t: u32) -> u32 {
    let s = 256 - t;
    let rb = (((a & 0xFF00FF) * s + (b & 0xFF00FF) * t) >> 8) & 0xFF00FF;
    let g = (((a & 0xFF00) * s + (b & 0xFF00) * t) >> 8) & 0xFF00;
    rb | g
}

/// Piksele 1 kolumna × pół wiersza: nieruchome tło (`base`) i nakładka
/// rysowana od nowa w każdym przebiegu (`over` + krycie `a`).
struct Pix {
    w: i32,
    h: i32,
    base: Vec<u32>,
    over: Vec<u32>,
    a: Vec<u8>,
    /// Obszar nakładki (piksele) do wyczyszczenia.
    bx: (i32, i32, i32, i32),
}

impl Pix {
    fn new() -> Pix {
        Pix { w: 0, h: 0, base: Vec::new(), over: Vec::new(), a: Vec::new(), bx: (0, 0, -1, -1) }
    }

    fn reset(&mut self, cols: i32, rows: i32, fill: u32) {
        self.w = cols;
        self.h = rows * 2;
        let n = (self.w * self.h) as usize;
        self.base = vec![fill; n];
        self.over = vec![0; n];
        self.a = vec![0; n];
        self.bx = (0, 0, -1, -1);
    }

    fn clear_over(&mut self) {
        let (x0, y0, x1, y1) = self.bx;
        for y in y0.max(0)..=y1.min(self.h - 1) {
            let o = (y * self.w) as usize;
            if x1 >= x0 {
                self.a[o + x0.max(0) as usize..=o + x1.min(self.w - 1) as usize].fill(0);
            }
        }
        self.bx = (i32::MAX, i32::MAX, -1, -1);
    }

    /// Nakłada kolor `c` z kryciem `a` (0..1) na piksel (px, py).
    #[inline]
    fn blend(&mut self, px: i32, py: i32, c: u32, a: f32) {
        if px < 0 || py < 0 || px >= self.w || py >= self.h || a <= 0.02 {
            return;
        }
        let i = (py * self.w + px) as usize;
        let a8 = (a.min(1.0) * 255.0) as u8;
        if self.a[i] == 0 {
            self.over[i] = c;
            self.a[i] = a8;
        } else {
            self.over[i] = mix8(self.over[i], c, a8 as u32 + 1);
            self.a[i] = self.a[i].max(a8);
        }
        let b = &mut self.bx;
        b.0 = b.0.min(px);
        b.1 = b.1.min(py);
        b.2 = b.2.max(px);
        b.3 = b.3.max(py);
    }

    /// Miękka kropla: środek (x, y) w jednostkach szerokości komórki.
    fn dab(&mut self, x: f32, y: f32, r: f32, c: u32, strength: f32) {
        let (xa, xb) = ((x - r - 0.5).ceil() as i32, (x + r + 0.5).floor() as i32);
        let (ya, yb) = ((y - r).ceil() as i32, (y + r + 1.0).floor() as i32);
        for py in ya..=yb {
            let fy = py as f32 - 0.5 - y;
            for px in xa..=xb {
                let fx = px as f32 - x;
                let d = (fx * fx + fy * fy).sqrt();
                self.blend(px, py, c, (r + 0.5 - d).min(1.0) * strength);
            }
        }
    }

    #[inline]
    fn get(&self, i: usize) -> u32 {
        let a = self.a[i];
        if a == 0 {
            self.base[i]
        } else if a == 255 {
            self.over[i]
        } else {
            mix8(self.base[i], self.over[i], a as u32 + 1)
        }
    }

    /// Wpisuje wiersze komórek [y0, y1) do siatki.
    fn write(&self, g: &mut Grid, y0: i32, y1: i32, bg: u32) {
        let w = self.w as usize;
        for y in y0.max(0)..y1.min(self.h / 2) {
            let (rt, rb) = ((2 * y) as usize * w, (2 * y + 1) as usize * w);
            for x in 0..w {
                g.cells[y as usize * w + x] = half_px(self.get(rt + x), self.get(rb + x), bg);
            }
        }
    }
}

// ===========================================================================
// Lotos na wodzie
// ===========================================================================
//
// Lotos widziany z boku: warstwy spiczastych płatków (tylne ciemniejsze)
// rozchylają się powoli. Pod linią wody – rozkołysane odbicie, liście,
// rozchodzące się kręgi i kilka świetlików nad czarną wodą.

const LT_COLORS: [ColorSlot; 6] = [
    ColorSlot { id: "petals", name: "Petals", default: 0xBDB4B4 },
    ColorSlot { id: "tips", name: "Petal tips", default: 0x844656 },
    ColorSlot { id: "leaves", name: "Leaves", default: 0x22332A },
    ColorSlot { id: "water", name: "Water", default: 0x0A0F17 },
    ColorSlot { id: "flies", name: "Fireflies", default: 0xC9C48E },
    ColorSlot { id: "bg", name: "Background", default: 0x040508 },
];
const LT_CYCLE: f32 = 50.0;
const LT_FLIES: usize = 7;
const LT_RINGS: usize = 4;
const LT_HZ: f32 = 6.0;

/// Płatki: kąt od pionu, długość, szerokość, jasność warstwy.
const LT_PETALS: [(f32, f32, f32, f32); 11] = [
    (-0.95, 0.92, 0.27, 0.42),
    (0.95, 0.92, 0.27, 0.42),
    (-0.4, 0.98, 0.28, 0.5),
    (0.4, 0.98, 0.28, 0.5),
    (-1.3, 0.9, 0.3, 0.72),
    (1.3, 0.9, 0.3, 0.72),
    (-0.78, 1.0, 0.33, 0.85),
    (0.78, 1.0, 0.33, 0.85),
    (-0.3, 0.95, 0.3, 0.95),
    (0.3, 0.95, 0.3, 0.95),
    (0.0, 0.88, 0.35, 1.0),
];

#[derive(Clone, Copy, Default)]
struct Fly {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    ph: f32,
}

struct Lotus {
    col: [u32; 6],
    pix: Pix,
    cols: i32,
    rows: i32,
    /// Linia wody, nasada kwiatu, długość płatka (jednostki szerokości komórki).
    wy: f32,
    bx: f32,
    by: f32,
    len: f32,
    prof: [f32; 65],
    flies: [Fly; LT_FLIES],
    rings: [f32; LT_RINGS],
    next_ring: f32,
    acc: f32,
}

impl Lotus {
    fn new() -> Lotus {
        let mut l = Lotus {
            col: [0; 6],
            pix: Pix::new(),
            cols: 0,
            rows: 0,
            wy: 0.0,
            bx: 0.0,
            by: 0.0,
            len: 1.0,
            prof: profile_lut(0.85, 0.85),
            flies: [Fly::default(); LT_FLIES],
            rings: [-1.0; LT_RINGS],
            next_ring: 0.0,
            acc: 0.0,
        };
        l.set_colors(&[]);
        l
    }

    fn openness(t: f32) -> f32 {
        let f = (t / LT_CYCLE + 0.3).rem_euclid(1.0);
        if f < 0.08 {
            0.0
        } else if f < 0.45 {
            smoothstep(0.08, 0.45, f)
        } else if f < 0.8 {
            1.0
        } else {
            1.0 - smoothstep(0.8, 1.0, f)
        }
    }

    /// Płatek: nasada (bx, by), kąt od pionu, długość, szerokość, jasność.
    #[allow(clippy::too_many_arguments)]
    fn petal(&mut self, ang: f32, len: f32, wid: f32, lit: f32, bend: f32) {
        let [petal, tips, ..] = self.col;
        let (dx, dy) = (ang.sin(), -ang.cos());
        let (nx, ny) = (-dy, dx);
        let (bx, by) = (self.bx, self.by);
        // ramka: nasada i czubek ± szerokość (z wygięciem)
        let (tx, ty) = (bx + dx * len + nx * bend * len, by + dy * len + ny * bend * len);
        let m = wid + 1.0;
        let (x0, x1) = ((bx.min(tx) - m).floor() as i32, (bx.max(tx) + m).ceil() as i32);
        let (y0, y1) = ((by.min(ty) - m).floor() as i32, (by.max(ty) + m).ceil() as i32 + 1);
        for py in y0..=y1 {
            let fy = py as f32 - 0.5 - by;
            for px in x0..=x1 {
                let fx = px as f32 - bx;
                let a = fx * dx + fy * dy;
                let u = a / len;
                if !(0.0..1.0).contains(&u) {
                    continue;
                }
                let c = fx * nx + fy * ny - bend * u * u * len;
                let hw = wid * lut_at(&self.prof, u);
                let edge = hw - c.abs();
                if edge <= -0.5 {
                    continue;
                }
                let v = c / hw.max(0.01);
                // kolor: biel u nasady, przygaszony róż ku czubkowi
                let tip = smoothstep(0.35, 1.0, u);
                let mut shade = (0.42 + 0.58 * (1.0 - v * v)) * lit;
                shade *= 1.0 - 0.14 * (v * PI * 3.0).cos().max(0.0).powi(6) * u;
                shade *= 0.55 + 0.45 * smoothstep(0.0, 0.35, u);
                // jaśniejszy brzeg – płatki delikatnie świecą
                shade += 0.18 * smoothstep(0.75, 1.0, v.abs()) * lit;
                let c = color::scale(color::lerp(petal, tips, tip * tip), shade.min(1.1));
                self.pix.blend(px, py, c, (edge + 0.5).min(1.0));
            }
        }
    }

    fn render(&mut self, t: f32) {
        self.pix.clear_over();
        let o = Self::openness(t);
        let [petal, tips, leaves, water, flies, _] = self.col;
        // kwiat: od tylnych płatków do przednich
        for (k, &(ang, l, w, lit)) in LT_PETALS.iter().enumerate() {
            let a = ang * (0.16 + 0.84 * o);
            let bend = -ang.signum() * 0.12 * o;
            let len = self.len * l * (0.85 + 0.15 * o);
            self.petal(a, len, self.len * w * (0.8 + 0.2 * o), lit, bend);
            // owocnia widoczna między płatkami wewnętrznymi
            if k == 7 && o > 0.35 {
                let gold = color::lerp(petal, flies, 0.55);
                let (cx, cy) = (self.bx, self.by - self.len * 0.42);
                for i in -4..=4 {
                    let f = i as f32 / 4.0;
                    self.pix.dab(cx + f * self.len * 0.13, cy + f * f * 1.5, 1.2, color::scale(gold, 0.55 + 0.25 * (1.0 - f * f)), smoothstep(0.35, 0.8, o));
                }
            }
        }
        // odbicie: lustro względem linii wody, rozkołysane
        let (x0, y0, x1, y1) = self.pix.bx;
        let wyp = (self.wy + 1.0).floor() as i32;
        if x1 >= x0 {
            for sy in y0..=y1.min(wyp - 1) {
                let dy = wyp - 1 - sy;
                let ty = wyp + dy;
                if ty >= self.pix.h {
                    continue;
                }
                let wob = (1.2 * (dy as f32 * 0.45 + t * 0.4).sin() * (0.3 + dy as f32 / 40.0)).round() as i32;
                for sx in x0..=x1 {
                    let i = (sy * self.pix.w + sx) as usize;
                    if self.pix.a[i] == 0 {
                        continue;
                    }
                    let c = color::lerp(water, self.pix.over[i], 0.2 * (1.0 - dy as f32 / 60.0).max(0.25));
                    self.pix.blend(sx + wob, ty, c, self.pix.a[i] as f32 / 255.0);
                }
            }
        }
        // kręgi na wodzie
        let ring_c = color::lerp(water, petal, 0.22);
        for r in self.rings {
            if r < 0.0 {
                continue;
            }
            let rx = 3.0 + r * 6.5;
            let fade = (1.0 - r / 7.0).max(0.0) * 0.7;
            let n = (rx * 1.3).max(12.0) as i32;
            for k in 0..n {
                let a = k as f32 / n as f32 * TAU;
                let (px, py) = (self.bx + a.cos() * rx, self.wy + 1.0 + a.sin() * rx * 0.13);
                if a.sin() < -0.2 && (px - self.bx).abs() < self.len * 0.5 {
                    continue;
                }
                self.pix.dab(px, py, 0.4, ring_c, fade);
            }
        }
        // świetliki i ich odbicia
        let _ = (tips, leaves);
        for f in &self.flies {
            let b = 0.5 + 0.5 * (t * 0.9 + f.ph).sin();
            let b = quant(b * b, 5);
            if b < 0.05 {
                continue;
            }
            self.pix.dab(f.x, f.y, 2.2, flies, 0.12 * b);
            self.pix.dab(f.x, f.y, 0.5, flies, 0.9 * b);
            let ry = 2.0 * self.wy - f.y + 2.0;
            self.pix.dab(f.x, ry, 0.5, color::lerp(water, flies, 0.45), 0.6 * b);
        }
    }
}

impl Effect for Lotus {
    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (cols, rows) = (g.cols as i32, g.rows as i32);
        self.cols = cols;
        self.rows = rows;
        let [petal, _, leaves, water, _, bg] = self.col;
        self.pix.reset(cols, rows, bg);
        let (w, h) = (cols as f32, (rows * 2) as f32);
        self.wy = h * 0.64;
        self.len = (h * 0.36).min(w * 0.2).max(1.5);
        self.bx = w * 0.5;
        self.by = self.wy - self.len * 0.06;
        // niebo i woda
        let glow = color::lerp(bg, petal, 0.07);
        for py in 0..self.pix.h {
            let y = py as f32 - 0.5;
            for px in 0..self.pix.w {
                let x = px as f32;
                let i = (py * self.pix.w + px) as usize;
                let vg = vignette(bg, px, py / 2, cols, rows);
                let c = if y < self.wy {
                    // delikatna poświata wokół kwiatu
                    let d = ((x - self.bx).powi(2) + ((y - (self.by - self.len * 0.4)) * 1.3).powi(2)).sqrt() / (self.len * 1.6);
                    glow_bg(vg, glow, d, 1.0)
                } else {
                    let f = ((y - self.wy) / (h - self.wy)).clamp(0.0, 1.0);
                    let wc = color::lerp(water, color::scale(water, 0.45), f);
                    // drobne poziome zmarszczki
                    let n = noise2(x * 0.08, y * 0.9, 21);
                    color::lerp(wc, color::lerp(water, petal, 0.09), quant(smoothstep(0.66, 0.92, n) * (1.0 - f), 3))
                };
                self.pix.base[i] = c;
            }
        }
        // liście na wodzie (płaskie elipsy z wcięciem)
        let pads = [(0.5f32, 0.0f32, 0.55f32), (0.3, 0.06, 0.38), (0.7, 0.1, 0.45), (0.16, 0.2, 0.3), (0.86, 0.26, 0.34), (0.42, 0.3, 0.26)];
        for (k, &(fx, fy, sz)) in pads.iter().enumerate() {
            let (pcx, pcy) = (w * fx, self.wy + 1.0 + fy * (h - self.wy));
            let rx = self.len * sz * (0.7 + 0.6 * fy);
            let ry = rx * (0.16 + 0.2 * fy);
            let notch = k as f32 * 2.1;
            for py in (pcy - ry - 1.0) as i32..=(pcy + ry + 2.0) as i32 {
                for px in (pcx - rx - 1.0) as i32..=(pcx + rx + 1.0) as i32 {
                    if px < 0 || py < 0 || px >= self.pix.w || py >= self.pix.h {
                        continue;
                    }
                    let (dx, dy) = ((px as f32 - pcx) / rx, (py as f32 - 0.5 - pcy) / ry);
                    let d = (dx * dx + dy * dy).sqrt();
                    let ang = dy.atan2(dx * 0.6);
                    let mut da = (ang - notch).rem_euclid(TAU);
                    if da > PI {
                        da -= TAU;
                    }
                    if d > 1.0 || (da.abs() < 0.2 && d > 0.15) {
                        continue;
                    }
                    let i = (py * self.pix.w + px) as usize;
                    let shade = 0.5 + 0.35 * (1.0 - d) - 0.25 * dy + if d > 0.86 { 0.25 } else { 0.0 };
                    self.pix.base[i] = color::lerp(self.pix.base[i], color::scale(leaves, shade), 0.9);
                }
            }
        }
        for f in &mut self.flies {
            *f = Fly { x: w * cx.rng.range(0.15, 0.85), y: self.wy - h * cx.rng.range(0.05, 0.45), vx: cx.rng.range(-1.5, 1.5), vy: cx.rng.range(-0.5, 0.5), ph: cx.rng.range(0.0, TAU) };
        }
        self.rings = [-1.0, 2.0, 4.5, -1.0];
        self.next_ring = 2.5;
        self.acc = 0.0;
        self.render(cx.t);
        self.pix.write(g, 0, rows, bg);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        if g.cols as i32 != self.cols || g.rows as i32 != self.rows {
            self.init(g, cx);
            return;
        }
        let dt = cx.dt;
        let (w, h) = (self.cols as f32, (self.rows * 2) as f32);
        for f in &mut self.flies {
            f.vx += (noise2(f.ph * 7.0, cx.t * 0.2, 3) - 0.5) * 2.0 * dt;
            f.vy += (noise2(f.ph * 5.0, cx.t * 0.2 + 9.0, 4) - 0.5) * 1.5 * dt;
            f.vx = f.vx.clamp(-1.6, 1.6);
            f.vy = f.vy.clamp(-0.7, 0.7);
            f.x += f.vx * dt;
            f.y += f.vy * dt;
            if f.x < w * 0.05 || f.x > w * 0.95 {
                f.vx = -f.vx;
                f.x = f.x.clamp(w * 0.05, w * 0.95);
            }
            if f.y < self.wy - h * 0.5 || f.y > self.wy - 3.0 {
                f.vy = -f.vy;
                f.y = f.y.clamp(self.wy - h * 0.5, self.wy - 3.0);
            }
        }
        for r in &mut self.rings {
            if *r >= 0.0 {
                *r += dt;
                if *r > 7.0 {
                    *r = -1.0;
                }
            }
        }
        self.next_ring -= dt;
        if self.next_ring <= 0.0 {
            self.next_ring = cx.rng.range(3.0, 5.5);
            if let Some(r) = self.rings.iter_mut().find(|r| **r < 0.0) {
                *r = 0.0;
            }
        }
        self.acc += dt;
        if self.acc < 1.0 / LT_HZ {
            return;
        }
        self.acc = 0.0;
        // przerysuj tylko wiersze, w których była lub jest nakładka
        let prev = self.pix.bx;
        self.render(cx.t);
        let cur = self.pix.bx;
        let y0 = prev.1.min(cur.1).max(0) / 2;
        let y1 = (prev.3.max(cur.3) / 2 + 1).min(self.rows);
        self.pix.write(g, y0, y1, self.col[5]);
    }

    fn colors(&self) -> &'static [ColorSlot] {
        &LT_COLORS
    }

    fn set_colors(&mut self, c: &[u32]) {
        for (i, s) in LT_COLORS.iter().enumerate() {
            self.col[i] = c.get(i).copied().unwrap_or(s.default);
        }
    }
}

impl Pix {
    /// Przenosi nakładkę do tła (rysowanie nieruchomych elementów w `init`).
    fn bake(&mut self) {
        for i in 0..self.base.len() {
            if self.a[i] != 0 {
                self.base[i] = self.get(i);
                self.a[i] = 0;
            }
        }
        self.bx = (i32::MAX, i32::MAX, -1, -1);
    }

    /// Kreska z kropel o promieniu od `r0` do `r1`.
    fn line(&mut self, pts: &[(f32, f32)], r0: f32, r1: f32, c: u32) {
        let nseg = (pts.len().max(2) - 1) as f32;
        for (k, w) in pts.windows(2).enumerate() {
            let (dx, dy) = (w[1].0 - w[0].0, w[1].1 - w[0].1);
            let n = ((dx * dx + dy * dy).sqrt() / 0.5).ceil().max(1.0) as i32;
            for j in 0..n {
                let t = j as f32 / n as f32;
                let u = (k as f32 + t) / nseg;
                self.dab(w[0].0 + dx * t, w[0].1 + dy * t, r0 + (r1 - r0) * u, c, 1.0);
            }
        }
    }
}

// ===========================================================================
// Glicynia
// ===========================================================================
//
// Grona glicynii zwisają z ciemnych gałęzi u góry ekranu. Kwiatki leżą na
// spirali wokół osi grona (tylne ciemniejsze), kolor przechodzi od fioletu
// u nasady do przydymionej bieli na końcu. Grona kołyszą się na wietrze,
// pojedyncze płatki opadają.

const WS_COLORS: [ColorSlot; 5] = [
    ColorSlot { id: "flowers", name: "Flowers", default: 0x51406E },
    ColorSlot { id: "tips", name: "Cluster tips", default: 0xA49CB2 },
    ColorSlot { id: "branches", name: "Branches", default: 0x2B2622 },
    ColorSlot { id: "leaves", name: "Leaves", default: 0x223020 },
    ColorSlot { id: "bg", name: "Background", default: 0x050407 },
];
const WS_RACEMES: usize = 17;
const WS_FLORETS: usize = 95;
const WS_PETALS: usize = 12;
const WS_HZ: f32 = 8.0;

#[derive(Clone, Copy, Default)]
struct Raceme {
    x: f32,
    y: f32,
    len: f32,
    wid: f32,
    /// 0 = daleko (ciemniej), 1 = blisko.
    near: f32,
    ph: f32,
}

#[derive(Clone, Copy, Default)]
struct Drift {
    x: f32,
    y: f32,
    vy: f32,
    ph: f32,
}

struct Wisteria {
    col: [u32; 5],
    pix: Pix,
    cols: i32,
    rows: i32,
    rac: [Raceme; WS_RACEMES],
    petals: [Drift; WS_PETALS],
    /// Kolory wzdłuż grona (16 odcieni) i paleta płatków.
    grad: [u32; 16],
    acc: f32,
}

impl Wisteria {
    fn new() -> Wisteria {
        let mut w = Wisteria { col: [0; 5], pix: Pix::new(), cols: 0, rows: 0, rac: [Raceme::default(); WS_RACEMES], petals: [Drift::default(); WS_PETALS], grad: [0; 16], acc: 0.0 };
        w.set_colors(&[]);
        w
    }

    /// Wychylenie grona w punkcie u (0 = nasada, 1 = koniec) w chwili t.
    #[inline]
    fn sway(r: &Raceme, u: f32, t: f32) -> f32 {
        let wind = (t * 0.33 + r.ph).sin() * 0.7 + (t * 0.19 + r.ph * 1.7).sin() * 0.45 + 0.35;
        wind * r.len * 0.035 * u.powf(1.6)
    }

    fn render(&mut self, t: f32) {
        self.pix.clear_over();
        let bg = self.col[4];
        // od dalekich do bliskich
        for k in 0..WS_RACEMES {
            let r = self.rac[k];
            let dim = 0.45 + 0.55 * r.near;
            // ciemny rdzeń grona – prześwity między kwiatkami nie są czarne
            let core = color::lerp(bg, self.grad[2], 0.35 * dim);
            let n = (r.len / 2.2) as i32 + 2;
            for i in 0..n {
                let u = 0.06 + 0.9 * i as f32 / n as f32;
                let w = r.wid * (1.0 - 0.82 * u).powf(0.8) * smoothstep(0.0, 0.2, u);
                self.pix.dab((r.x + Self::sway(&r, u, t)).round(), r.y + u * r.len, w * 0.6, core, 0.9);
            }
            for pass in 0..2 {
                for i in 0..WS_FLORETS {
                    let h = hash2(k as i32 * 131 + i as i32, 17);
                    let u = (i as f32 + (h & 255) as f32 / 255.0) / WS_FLORETS as f32;
                    let ang = i as f32 * 2.4 + r.ph;
                    let depth = ang.sin();
                    if (depth < 0.0) != (pass == 0) {
                        continue;
                    }
                    // grono: stożek zwężający się ku dołowi
                    let w = r.wid * (1.0 - 0.82 * u).powf(0.8);
                    // pozycja w całych pikselach – mniej zmienionych komórek
                    let x = (r.x + ang.cos() * w + Self::sway(&r, u, t)).round();
                    let y = r.y + u * r.len + ((h >> 8 & 255) as f32 / 255.0 - 0.5) * 1.2;
                    let shade = dim * (0.6 + 0.4 * (depth * 0.5 + 0.5)) * (0.75 + 0.25 * ((h >> 16 & 255) as f32 / 255.0));
                    let c = color::lerp(bg, self.grad[((u * 15.0) as usize).min(15)], shade);
                    let sz = (0.85 + 0.6 * (1.0 - u)) * (0.8 + 0.2 * r.near);
                    self.pix.dab(x, y, sz, c, 1.0);
                    // drobny refleks na przednich kwiatkach
                    if pass == 1 && depth > 0.5 && h >> 24 & 3 == 0 {
                        self.pix.dab(x - 0.3, y - 0.4, 0.35, color::lerp(c, self.col[1], 0.35), 0.8);
                    }
                }
            }
        }
        // opadające płatki
        for p in &self.petals {
            let c = color::lerp(bg, self.grad[12], 0.7);
            self.pix.dab(p.x + 1.2 * (t * 0.8 + p.ph).sin(), p.y, 0.45, c, 0.9);
        }
    }
}

impl Effect for Wisteria {
    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (cols, rows) = (g.cols as i32, g.rows as i32);
        self.cols = cols;
        self.rows = rows;
        let [flowers, tips, branch, leaves, bg] = self.col;
        self.pix.reset(cols, rows, bg);
        for i in 0..self.pix.base.len() {
            let (px, py) = (i as i32 % self.pix.w, i as i32 / self.pix.w);
            self.pix.base[i] = vignette(bg, px, py / 2, cols, rows);
        }
        for k in 0..16 {
            let v = k as f32 / 15.0;
            self.grad[k] = gradient(&[(0.0, color::scale(flowers, 0.8)), (0.45, flowers), (1.0, tips)], v);
        }
        let (w, h) = (cols as f32, (rows * 2) as f32);
        let rng = &mut cx.rng;
        // gałęzie: dwie poskręcane linie u góry i krótkie odgałęzienia
        let mut anchors: Vec<(f32, f32)> = Vec::new();
        for b in 0..2 {
            let y0 = h * (0.05 + 0.07 * b as f32);
            let mut pts: Vec<(f32, f32)> = Vec::new();
            let n = (w / 3.0) as i32 + 2;
            for i in 0..=n {
                let x = -4.0 + (w + 8.0) * i as f32 / n as f32;
                let y = y0 + h * 0.035 * (x * 0.031 + b as f32 * 2.0).sin() + h * 0.015 * (x * 0.11 + b as f32).sin();
                pts.push((x, y));
            }
            let c = color::lerp(bg, branch, 1.0 - 0.3 * b as f32);
            self.pix.line(&pts, 2.0 - 0.6 * b as f32, 1.2, c);
            for (i, &p) in pts.iter().enumerate() {
                if i % 3 == 1 {
                    anchors.push(p);
                }
                // liście pierzaste: zwisająca oś i pary listków
                if i % 4 == 2 {
                    let side = if i % 8 == 2 { 1.0 } else { -1.0 };
                    let ra = PI / 2.0 - side * 0.7;
                    let len = h * 0.1;
                    let (ux, uy) = (ra.cos(), ra.sin());
                    let tip = (p.0 + ux * len, p.1 + uy * len);
                    self.pix.line(&[p, tip], 0.45, 0.3, color::lerp(bg, leaves, 0.7));
                    let nl = (len / 2.4) as i32;
                    for l in 1..=nl {
                        let f = l as f32 / nl as f32;
                        let (lx, ly) = (p.0 + ux * len * f, p.1 + uy * len * f);
                        let ll = 3.2 * (1.0 - 0.35 * f);
                        for s2 in [-1.0f32, 1.0] {
                            let a = ra + s2 * 0.9;
                            let c = color::lerp(bg, leaves, 0.55 + 0.35 * (0.5 + 0.5 * s2));
                            self.pix.line(&[(lx, ly), (lx + a.cos() * ll * 0.5, ly + a.sin() * ll * 0.5), (lx + a.cos() * ll, ly + a.sin() * ll)], 0.5, 0.75, c);
                        }
                    }
                }
            }
        }
        // grona przy gałęziach
        for k in 0..WS_RACEMES {
            let a = anchors[(k * 7 + rng.below(3)) % anchors.len().max(1)];
            let near = rng.range(0.0, 1.0);
            let len = h * rng.range(0.28, 0.6) * (0.75 + 0.25 * near);
            let x = (k as f32 + 0.5) / WS_RACEMES as f32 * w + rng.range(-3.0, 3.0);
            let wid = (len * 0.13).clamp(1.0, 7.0);
            // krótki pęd od gałęzi do grona
            self.pix.line(&[a, ((a.0 + x) * 0.5, a.1 + 2.0), (x, a.1 + 3.0)], 0.6, 0.4, color::lerp(bg, branch, 0.8));
            self.rac[k] = Raceme { x, y: a.1 + 3.0, len, wid, near, ph: rng.range(0.0, TAU) };
        }
        self.pix.bake();
        // bliższe grona rysujemy później
        self.rac.sort_by(|a, b| a.near.partial_cmp(&b.near).unwrap_or(std::cmp::Ordering::Equal));
        for p in &mut self.petals {
            *p = Drift { x: rng.range(0.0, w), y: rng.range(0.0, h), vy: rng.range(1.6, 3.2), ph: rng.range(0.0, TAU) };
        }
        self.acc = 0.0;
        self.render(cx.t);
        self.pix.write(g, 0, rows, bg);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        if g.cols as i32 != self.cols || g.rows as i32 != self.rows {
            self.init(g, cx);
            return;
        }
        let dt = cx.dt;
        let (w, h) = (self.cols as f32, (self.rows * 2) as f32);
        for p in &mut self.petals {
            p.y += p.vy * dt;
            p.x += 0.6 * dt;
            if p.y > h + 2.0 || p.x > w + 2.0 {
                // nowy płatek odrywa się od losowego grona
                let r = self.rac[cx.rng.below(WS_RACEMES)];
                let u = cx.rng.range(0.3, 0.9);
                p.x = r.x + Self::sway(&r, u, cx.t);
                p.y = r.y + u * r.len;
                p.vy = cx.rng.range(1.6, 3.2);
            }
        }
        self.acc += dt;
        if self.acc < 1.0 / WS_HZ {
            return;
        }
        self.acc = 0.0;
        let prev = self.pix.bx;
        self.render(cx.t);
        let cur = self.pix.bx;
        let y0 = prev.1.min(cur.1).max(0) / 2;
        let y1 = (prev.3.max(cur.3) / 2 + 1).min(self.rows);
        self.pix.write(g, y0, y1, self.col[4]);
    }

    fn colors(&self) -> &'static [ColorSlot] {
        &WS_COLORS
    }

    fn set_colors(&mut self, c: &[u32]) {
        for (i, s) in WS_COLORS.iter().enumerate() {
            self.col[i] = c.get(i).copied().unwrap_or(s.default);
        }
    }
}

// ===========================================================================
// Dmuchawiec
// ===========================================================================
//
// Kula nasion: każde nasiono ma cienki dzióbek i puszysty parasolik;
// nakładające się półprzezroczyste parasoliki dają jaśniejszą obwódkę kuli.
// Co kilka sekund nasiono odrywa się i odlatuje z wiatrem, a na główce
// powoli odrasta nowe. Główka jest przerysowywana tylko przy zmianach.

const DN_COLORS: [ColorSlot; 5] = [
    ColorSlot { id: "fluff", name: "Fluff", default: 0xAEB3BD },
    ColorSlot { id: "seeds", name: "Seeds", default: 0x5E5852 },
    ColorSlot { id: "stem", name: "Stem", default: 0x38423A },
    ColorSlot { id: "grass", name: "Grass", default: 0x0D1210 },
    ColorSlot { id: "bg", name: "Background", default: 0x04060D },
];
const DN_SEEDS: usize = 150;
const DN_FLY: usize = 14;
const DN_HZ: f32 = 10.0;

#[derive(Clone, Copy, Default)]
struct Seed {
    /// Kierunek na kuli (jednostkowy).
    d: V3,
    /// 1 = dojrzałe, 0..1 = odrasta, < 0 = odleciało.
    grow: f32,
}

#[derive(Clone, Copy, Default)]
struct FlySeed {
    on: bool,
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    ang: f32,
    ph: f32,
    size: f32,
}

struct Dandelion {
    col: [u32; 5],
    pix: Pix,
    cols: i32,
    rows: i32,
    /// Środek główki i jej promień (jednostki szerokości komórki).
    hx: f32,
    hy: f32,
    hr: f32,
    seeds: [Seed; DN_SEEDS],
    fly: [FlySeed; DN_FLY],
    /// Pamięć główki (piksele w ramce `hb`).
    head_c: Vec<u32>,
    head_a: Vec<u8>,
    hb: (i32, i32, i32, i32),
    dirty: bool,
    next: f32,
    acc: f32,
}

impl Dandelion {
    fn new() -> Dandelion {
        let mut d = Dandelion {
            col: [0; 5],
            pix: Pix::new(),
            cols: 0,
            rows: 0,
            hx: 0.0,
            hy: 0.0,
            hr: 1.0,
            seeds: [Seed::default(); DN_SEEDS],
            fly: [FlySeed::default(); DN_FLY],
            head_c: Vec::new(),
            head_a: Vec::new(),
            hb: (0, 0, -1, -1),
            dirty: true,
            next: 0.0,
            acc: 0.0,
        };
        d.set_colors(&[]);
        d
    }

    /// Parasolik: promienie wachlarza wokół kierunku `ang` (rozpiętość `spread`).
    #[allow(clippy::too_many_arguments)]
    fn tuft(pix: &mut Pix, x: f32, y: f32, ang: f32, spread: f32, len: f32, c: u32, a: f32) {
        for k in 0..7 {
            let t = k as f32 / 6.0 - 0.5;
            let r = ang + t * spread;
            let (ex, ey) = (x + r.cos() * len, y + r.sin() * len);
            let n = (len / 0.9).ceil().max(1.0) as i32;
            for j in 1..=n {
                let f = j as f32 / n as f32;
                pix.dab(x + (ex - x) * f, y + (ey - y) * f, 0.3, c, a * (1.0 - 0.4 * f));
            }
        }
    }

    /// Rysuje główkę do nakładki i zapamiętuje ją.
    fn paint_head(&mut self) {
        self.pix.clear_over();
        let [fluff, seedc, ..] = self.col;
        let bg = self.col[4];
        let (hx, hy, hr) = (self.hx, self.hy, self.hr);
        // najpierw tylne nasiona (ciemniejsze), potem przednie
        for pass in 0..2 {
            for s in self.seeds {
                if s.grow <= 0.0 || (s.d[2] >= 0.0) != (pass == 1) {
                    continue;
                }
                let g = s.grow;
                let depth = 0.55 + 0.45 * (s.d[2] * 0.5 + 0.5);
                let (dx, dy) = (s.d[0], s.d[1]);
                let rr = hr * (0.2 + 0.72 * g);
                let (px, py) = (hx + dx * rr, hy + dy * rr);
                // dzióbek
                let n = ((rr - hr * 0.12) / 1.0).max(1.0) as i32;
                for j in 0..n {
                    let f = j as f32 / n as f32;
                    let r = hr * 0.12 + (rr - hr * 0.12) * f;
                    self.pix.dab(hx + dx * r, hy + dy * r, 0.25, color::lerp(bg, fluff, 0.75 * depth), 0.5 * g * (0.4 + 0.6 * f));
                }
                let out = dy.atan2(dx);
                let spread = 1.3 + 1.9 * s.d[2].abs();
                Self::tuft(&mut self.pix, px, py, out, spread, hr * 0.17 * g, color::lerp(bg, fluff, depth), 0.42 * g);
            }
        }
        // osadnik z nasionami
        for k in 0..12 {
            let a = k as f32 * 2.4;
            let r = hr * 0.07 * ((k % 3) as f32 * 0.4 + 0.3);
            self.pix.dab(hx + a.cos() * r, hy + a.sin() * r, 0.8, seedc, 0.9);
        }
        let (x0, y0, x1, y1) = self.pix.bx;
        self.hb = (x0, y0, x1, y1);
        self.head_c.clear();
        self.head_a.clear();
        for y in y0..=y1 {
            for x in x0..=x1 {
                let i = (y * self.pix.w + x) as usize;
                self.head_c.push(self.pix.over[i]);
                self.head_a.push(self.pix.a[i]);
            }
        }
        self.dirty = false;
    }

    fn draw_fly(&mut self, f: &FlySeed) {
        let [fluff, seedc, ..] = self.col;
        let bg = self.col[4];
        let l = self.hr * 0.3 * f.size;
        let (sn, cs) = f.ang.sin_cos();
        // nóżka w dół, parasolik w górę
        let (bx, by) = (f.x - sn * l * 0.9, f.y + cs * l * 0.9);
        let n = (l / 0.6).max(1.0) as i32;
        for j in 0..=n {
            let t = j as f32 / n as f32;
            self.pix.dab(f.x + (bx - f.x) * t, f.y + (by - f.y) * t, 0.25, color::lerp(bg, fluff, 0.6), 0.5);
        }
        self.pix.dab(bx, by, 0.55, seedc, 0.9);
        Self::tuft(&mut self.pix, f.x, f.y, f.ang - PI / 2.0, 2.3, l * 0.55, fluff, 0.45);
    }

    fn launch(&mut self, rng: &mut Rng, idx: usize) {
        let s = self.seeds[idx];
        let rr = self.hr * 0.92;
        if let Some(f) = self.fly.iter_mut().find(|f| !f.on) {
            *f = FlySeed { on: true, x: self.hx + s.d[0] * rr, y: self.hy + s.d[1] * rr, vx: rng.range(1.5, 3.0), vy: rng.range(-1.2, -0.2), ang: rng.range(-0.3, 0.3), ph: rng.range(0.0, 100.0), size: rng.range(0.8, 1.1) };
            self.seeds[idx].grow = -1.0;
            self.dirty = true;
        }
    }
}

impl Effect for Dandelion {
    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (cols, rows) = (g.cols as i32, g.rows as i32);
        self.cols = cols;
        self.rows = rows;
        let [fluff, _, stem, grass, bg] = self.col;
        self.pix.reset(cols, rows, bg);
        let (w, h) = (cols as f32, (rows * 2) as f32);
        for i in 0..self.pix.base.len() {
            let (px, py) = (i as i32 % self.pix.w, i as i32 / self.pix.w);
            // granat, ciemniejszy u dołu
            let f = py as f32 / h;
            self.pix.base[i] = color::scale(vignette(bg, px, py / 2, cols, rows), 1.15 - 0.4 * f);
        }
        let rng = &mut cx.rng;
        // słabe gwiazdy
        for _ in 0..(w * h / 260.0) as usize {
            let (x, y) = (rng.range(0.0, w), rng.range(0.0, h * 0.6));
            self.pix.dab(x, y, 0.3, color::lerp(bg, fluff, rng.range(0.15, 0.35)), 1.0);
        }
        self.hr = (h * 0.27).min(w * 0.13).max(1.5);
        self.hx = w * 0.4;
        self.hy = h * 0.36;
        // łodyga
        let mut pts: Vec<(f32, f32)> = Vec::new();
        for k in 0..=24 {
            let t = k as f32 / 24.0;
            pts.push((self.hx + self.hr * 0.25 * (t * 2.2).sin() - self.hr * 0.1 * t, self.hy + self.hr * 0.1 + (h + 2.0 - self.hy) * t));
        }
        self.pix.line(&pts, 0.55, 0.9, color::lerp(bg, stem, 0.9));
        // drugi, mały dmuchawiec w głębi (nieruchomy)
        let (sx, sy, sr) = (w * 0.78, h * 0.62, self.hr * 0.42);
        let mut p2: Vec<(f32, f32)> = Vec::new();
        for k in 0..=12 {
            let t = k as f32 / 12.0;
            p2.push((sx - sr * 0.4 * t, sy + (h + 2.0 - sy) * t));
        }
        self.pix.line(&p2, 0.35, 0.5, color::lerp(bg, stem, 0.55));
        for k in 0..70 {
            let z = 1.0 - 2.0 * (k as f32 + 0.5) / 70.0;
            let a = k as f32 * GOLDEN;
            let rr = (1.0 - z * z).sqrt();
            let (dx, dy) = (a.cos() * rr, a.sin() * rr);
            Self::tuft(&mut self.pix, sx + dx * sr, sy + dy * sr, dy.atan2(dx), 1.5 + 1.5 * z.abs(), sr * 0.2, color::lerp(bg, fluff, 0.3 + 0.2 * (z * 0.5 + 0.5)), 0.3);
        }
        // trawa na pierwszym planie
        for k in 0..(w / 2.5) as i32 {
            let x = k as f32 * 2.5 + rng.range(-1.0, 1.0);
            let hgt = h * rng.range(0.06, 0.2);
            let lean = rng.range(-0.3, 0.3);
            let blade = [(x, h + 1.0), (x + lean * hgt * 0.4, h - hgt * 0.5), (x + lean * hgt, h - hgt)];
            self.pix.line(&blade, 0.8, 0.25, color::lerp(bg, grass, rng.range(0.6, 1.0)));
        }
        self.pix.bake();
        // nasiona na kuli (rozkład Fibonacciego); część już odleciała
        for k in 0..DN_SEEDS {
            let z = 1.0 - 2.0 * (k as f32 + 0.5) / DN_SEEDS as f32;
            let a = k as f32 * GOLDEN;
            let rr = (1.0 - z * z).sqrt();
            let d = [a.cos() * rr, a.sin() * rr, z];
            let grow = if d[0] > 0.3 && rng.chance(0.3) { rng.range(-1.0, 0.9) } else { 1.0 };
            self.seeds[k] = Seed { d, grow };
        }
        for f in &mut self.fly {
            f.on = false;
        }
        for _ in 0..5 {
            let idx = rng.below(DN_SEEDS);
            let s = self.seeds[idx];
            if let Some(f) = self.fly.iter_mut().find(|f| !f.on) {
                *f = FlySeed { on: true, x: self.hx + s.d[0] * self.hr + rng.range(5.0, w * 0.5), y: self.hy + rng.range(-h * 0.3, h * 0.15), vx: rng.range(1.5, 3.0), vy: rng.range(-1.0, -0.2), ang: rng.range(-0.3, 0.3), ph: rng.range(0.0, 100.0), size: rng.range(0.8, 1.1) };
            }
        }
        self.next = 2.0;
        self.dirty = true;
        self.acc = 1.0;
        self.pix.write(g, 0, rows, bg);
        self.step(g, cx);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        if g.cols as i32 != self.cols || g.rows as i32 != self.rows {
            self.init(g, cx);
            return;
        }
        let dt = cx.dt;
        let (w, h) = (self.cols as f32, (self.rows * 2) as f32);
        // odrywanie nasion
        self.next -= dt;
        if self.next <= 0.0 {
            self.next = cx.rng.range(1.5, 3.5);
            for _ in 0..8 {
                let idx = cx.rng.below(DN_SEEDS);
                let s = self.seeds[idx];
                if s.grow >= 1.0 && s.d[0] > -0.2 && s.d[2] > -0.3 {
                    self.launch(&mut cx.rng, idx);
                    break;
                }
            }
        }
        // odrastanie (główka przerysowana, gdy zmieni się etap wzrostu)
        for s in &mut self.seeds {
            if s.grow < 1.0 {
                let before = (s.grow * 6.0).floor();
                s.grow = (s.grow + dt / 22.0).min(1.0);
                if s.grow > 0.0 && (s.grow * 6.0).floor() != before {
                    self.dirty = true;
                }
            }
        }
        for f in &mut self.fly {
            if !f.on {
                continue;
            }
            let tx = noise2(f.ph, cx.t * 0.25, 7) - 0.5;
            let ty = noise2(f.ph + 50.0, cx.t * 0.25, 8) - 0.5;
            f.vx += (2.6 + 3.0 * tx - f.vx) * dt * 0.5;
            f.vy += (-0.5 + 2.4 * ty - f.vy) * dt * 0.5;
            f.x += f.vx * dt;
            f.y += f.vy * dt;
            f.ang = 0.35 * tx;
            if f.x > w + 6.0 || f.y < -6.0 || f.y > h + 6.0 {
                f.on = false;
            }
        }
        self.acc += dt;
        if self.acc < 1.0 / DN_HZ {
            return;
        }
        self.acc = 0.0;
        let prev = self.pix.bx;
        if self.dirty {
            self.paint_head();
        }
        // nakładka = zapamiętana główka + lecące nasiona
        self.pix.clear_over();
        let (x0, y0, x1, y1) = self.hb;
        let bw = (x1 - x0 + 1).max(0) as usize;
        for y in y0..=y1 {
            let o = (y * self.pix.w + x0) as usize;
            let s = (y - y0) as usize * bw;
            self.pix.over[o..o + bw].copy_from_slice(&self.head_c[s..s + bw]);
            self.pix.a[o..o + bw].copy_from_slice(&self.head_a[s..s + bw]);
        }
        self.pix.bx = self.hb;
        let flies = self.fly;
        for f in flies.iter().filter(|f| f.on) {
            self.draw_fly(f);
        }
        let cur = self.pix.bx;
        let y0 = prev.1.min(cur.1).max(0) / 2;
        let y1 = (prev.3.max(cur.3) / 2 + 1).min(self.rows);
        self.pix.write(g, y0, y1, self.col[4]);
    }

    fn colors(&self) -> &'static [ColorSlot] {
        &DN_COLORS
    }

    fn set_colors(&mut self, c: &[u32]) {
        for (i, s) in DN_COLORS.iter().enumerate() {
            self.col[i] = c.get(i).copied().unwrap_or(s.default);
        }
    }
}

// ===========================================================================
// Motyle
// ===========================================================================
//
// Kilka motyli krąży nad ciemną łąką: skrzydła (przednie i tylne) z
// ciemnym brzegiem, żyłkami i "oczkiem" trzepoczą; motyl siada na kwiecie,
// powoli rozkłada i składa skrzydła, po chwili odlatuje.

const BF_COLORS: [ColorSlot; 6] = [
    ColorSlot { id: "wings", name: "Wings", default: 0x8A6A48 },
    ColorSlot { id: "pattern", name: "Wing pattern", default: 0x231C1E },
    ColorSlot { id: "accent", name: "Accent", default: 0x5A6C86 },
    ColorSlot { id: "flowers", name: "Flowers", default: 0x6A5262 },
    ColorSlot { id: "stems", name: "Stems", default: 0x1C261E },
    ColorSlot { id: "bg", name: "Background", default: 0x050506 },
];
const BF_N: usize = 5;
const BF_SPOTS: usize = 24;

#[derive(Clone, Copy, Default)]
struct Butterfly {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    /// Cel lotu; `perch` ≥ 0 – numer kwiatu, na którym usiądzie.
    tx: f32,
    ty: f32,
    perch: i32,
    /// Czas siedzenia (> 0 – siedzi).
    sit: f32,
    flap: f32,
    size: f32,
    hue: f32,
    /// Ostatnio narysowana ramka (komórki).
    rect: (i32, i32, i32, i32),
}

struct Butterflies {
    col: [u32; 6],
    pix: Pix,
    cols: i32,
    rows: i32,
    bf: [Butterfly; BF_N],
    /// Miejsca do lądowania (szczyty kwiatów).
    spots: Vec<(f32, f32)>,
}

impl Pix {
    /// Wpisuje prostokąt komórek [x0, x1) × [y0, y1) do siatki.
    fn write_rect(&self, g: &mut Grid, x0: i32, y0: i32, x1: i32, y1: i32, bg: u32) {
        let w = self.w as usize;
        for y in y0.max(0)..y1.min(self.h / 2) {
            let (rt, rb) = ((2 * y) as usize * w, (2 * y + 1) as usize * w);
            for x in x0.max(0)..x1.min(self.w) {
                let x = x as usize;
                g.cells[y as usize * w + x] = half_px(self.get(rt + x), self.get(rb + x), bg);
            }
        }
    }
}

impl Butterflies {
    fn new() -> Butterflies {
        let mut b = Butterflies { col: [0; 6], pix: Pix::new(), cols: 0, rows: 0, bf: [Butterfly::default(); BF_N], spots: Vec::new() };
        b.set_colors(&[]);
        b
    }

    /// Promień skrzydła w kierunku `th` (prawa połowa; 0 = w prawo, y w dół).
    #[inline]
    fn wing_r(th: f32) -> f32 {
        // szerokie płaty: przednie skrzydło w górę, tylne w dół, wcięcie między nimi
        let fore = (-((th + 0.62) / 0.78).powi(4)).exp();
        let hind = 0.78 * (-((th - 0.78) / 0.62).powi(4)).exp();
        fore.max(hind)
    }

    fn draw(&mut self, b: &Butterfly, t: f32) {
        let [wings, pattern, accent, ..] = self.col;
        let base = color::scale(color::lerp(wings, accent, b.hue), 0.85);
        let eye = color::lerp(accent, wings, b.hue * 0.8);
        // rozpiętość: trzepot w locie, powolne otwieranie na kwiecie
        let open = if b.sit > 0.0 { 0.25 + 0.55 * (0.5 + 0.5 * (t * 0.9 + b.hue * 7.0).sin()) } else { 0.15 + 0.85 * b.flap.cos().abs() };
        let s = b.size;
        let (x0, x1) = ((b.x - s - 1.0).floor() as i32, (b.x + s + 1.0).ceil() as i32);
        let (y0, y1) = ((b.y - s).floor() as i32, (b.y + s + 1.0).ceil() as i32);
        for py in y0..=y1 {
            let fy = (py as f32 - 0.5 - b.y) / s;
            for px in x0..=x1 {
                let fx = (px as f32 - b.x) / s;
                let ax = fx.abs() / open;
                if ax > 1.05 {
                    continue;
                }
                let d = (ax * ax + fy * fy).sqrt();
                let th = fy.atan2(ax);
                let r = Self::wing_r(th);
                if d > r || ax < 0.04 {
                    continue;
                }
                let e = d / r.max(0.01);
                // ciemny brzeg, żyłki, oczko na przednim skrzydle
                let mut c = color::lerp(color::scale(base, 0.55), base, smoothstep(0.0, 0.6, e));
                c = color::lerp(c, pattern, smoothstep(0.78, 0.92, e));
                let vein = ((th * 7.0).sin().abs()).powi(12) * smoothstep(0.2, 0.7, e);
                c = color::lerp(c, pattern, 0.45 * vein);
                let (ex, ey) = (0.5, -0.5);
                let ed = ((ax - ex).powi(2) + (fy - ey).powi(2)).sqrt();
                if ed < 0.15 {
                    c = if ed < 0.07 { color::lerp(c, eye, 0.6) } else { color::lerp(c, pattern, 0.7) };
                }
                // przy złożonych skrzydłach widać ich ciemniejszy spód
                c = color::scale(c, 0.55 + 0.45 * open);
                self.pix.blend(px, py, c, (1.0 - (d - r + 0.15).max(0.0) * 4.0).clamp(0.0, 1.0));
            }
        }
        // tułów i czułki
        for k in -2..=3 {
            self.pix.dab(b.x, b.y + k as f32 * 0.5, 0.45, pattern, 1.0);
        }
        for side in [-1.0f32, 1.0] {
            for k in 1..=3 {
                let f = k as f32;
                self.pix.dab(b.x + side * f * 0.45, b.y - 1.2 - f * 0.8, 0.25, color::lerp(pattern, base, 0.3), 0.8);
            }
        }
    }

    fn pick_target(&self, b: &mut Butterfly, rng: &mut Rng) {
        let (w, h) = (self.cols as f32, (self.rows * 2) as f32);
        if !self.spots.is_empty() && rng.chance(0.45) {
            let k = rng.below(self.spots.len());
            b.perch = k as i32;
            b.tx = self.spots[k].0;
            b.ty = self.spots[k].1 - b.size * 0.3;
        } else {
            b.perch = -1;
            b.tx = rng.range(w * 0.08, w * 0.92);
            b.ty = rng.range(h * 0.15, h * 0.7);
        }
    }
}

impl Effect for Butterflies {
    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (cols, rows) = (g.cols as i32, g.rows as i32);
        self.cols = cols;
        self.rows = rows;
        let [_, _, accent, flowers, stems, bg] = self.col;
        self.pix.reset(cols, rows, bg);
        let (w, h) = (cols as f32, (rows * 2) as f32);
        for i in 0..self.pix.base.len() {
            let (px, py) = (i as i32 % self.pix.w, i as i32 / self.pix.w);
            self.pix.base[i] = vignette(bg, px, py / 2, cols, rows);
        }
        let rng = &mut cx.rng;
        // łąka: źdźbła, łodygi i kwiaty w dolnej części ekranu
        for k in 0..(w / 1.6) as i32 {
            let x = k as f32 * 1.6 + rng.range(-0.8, 0.8);
            let hgt = h * rng.range(0.05, 0.16);
            let lean = rng.range(-0.35, 0.35);
            self.pix.line(&[(x, h + 1.0), (x + lean * hgt * 0.4, h - hgt * 0.5), (x + lean * hgt, h - hgt)], 0.6, 0.2, color::lerp(bg, stems, rng.range(0.5, 1.0)));
        }
        self.spots.clear();
        for k in 0..BF_SPOTS {
            let x = (k as f32 + rng.range(0.2, 0.8)) / BF_SPOTS as f32 * w;
            let top = h * rng.range(0.68, 0.86);
            let bend = rng.range(-3.0, 3.0);
            self.pix.line(&[(x, h + 1.0), (x + bend * 0.5, (h + top) * 0.5), (x + bend, top)], 0.5, 0.4, color::lerp(bg, stems, 0.9));
            let (fx, fy) = (x + bend, top);
            let shade = rng.range(0.45, 0.85);
            let fc = color::lerp(flowers, accent, if k % 3 == 0 { 0.4 } else { 0.0 });
            if k % 2 == 0 {
                // kwiat o płatkach w krąg (z boku – spłaszczony)
                let n = 9;
                for p in 0..n {
                    let a = p as f32 * TAU / n as f32;
                    self.pix.dab(fx + a.cos() * 2.4, fy + a.sin() * 0.9, 0.9, color::lerp(bg, fc, shade * (0.7 + 0.3 * a.sin())), 1.0);
                }
                self.pix.dab(fx, fy - 0.3, 0.9, color::lerp(bg, color::lerp(fc, 0xC8B070, 0.5), shade), 1.0);
            } else {
                // dzwonek / kłos
                for p in 0..5 {
                    let f = p as f32;
                    self.pix.dab(fx + (f * 0.9).sin() * 0.6, fy - f * 1.1, 1.1 - f * 0.15, color::lerp(bg, fc, shade * (1.0 - f * 0.1)), 1.0);
                }
            }
            self.spots.push((fx, fy - 1.0));
        }
        self.pix.bake();
        for k in 0..BF_N {
            let mut b = Butterfly { x: rng.range(w * 0.1, w * 0.9), y: rng.range(h * 0.2, h * 0.65), size: (h * 0.085).max(2.0) * rng.range(0.75, 1.2), hue: k as f32 / (BF_N - 1) as f32, flap: rng.range(0.0, TAU), perch: -1, ..Default::default() };
            self.pick_target(&mut b, rng);
            b.rect = (0, 0, 0, 0);
            self.bf[k] = b;
        }
        self.pix.write(g, 0, rows, bg);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        if g.cols as i32 != self.cols || g.rows as i32 != self.rows {
            self.init(g, cx);
            return;
        }
        let dt = cx.dt;
        let t = cx.t;
        let (w, h) = (self.cols as f32, (self.rows * 2) as f32);
        self.pix.clear_over();
        for k in 0..BF_N {
            let mut b = self.bf[k];
            if b.sit > 0.0 {
                b.sit -= dt;
                if b.sit <= 0.0 {
                    b.vy = -6.0;
                    self.pick_target(&mut b, &mut cx.rng);
                    if b.perch >= 0 {
                        b.perch = -1;
                        b.ty = h * 0.3;
                    }
                }
            } else {
                // lot: skręt w stronę celu i lekkie zygzakowanie
                let (dx, dy) = (b.tx - b.x, b.ty - b.y);
                let d = (dx * dx + dy * dy).sqrt().max(0.01);
                let sp = if b.perch >= 0 && d < 12.0 { 3.0 + d * 0.4 } else { 8.0 };
                let wob = noise2(t * 0.8, k as f32 * 9.0, 2) - 0.5;
                let (ax, ay) = (dx / d * sp - b.vx + wob * 10.0, dy / d * sp - b.vy + (noise2(t * 0.9, k as f32 * 3.0, 6) - 0.5) * 8.0);
                b.vx += ax * dt * 1.5;
                b.vy += ay * dt * 1.5;
                b.x += b.vx * dt;
                b.y += b.vy * dt;
                b.flap += dt * 11.0;
                if d < 1.2 {
                    if b.perch >= 0 {
                        b.sit = cx.rng.range(4.0, 10.0);
                        b.vx = 0.0;
                        b.vy = 0.0;
                        b.x = b.tx;
                        b.y = b.ty;
                    } else {
                        self.pick_target(&mut b, &mut cx.rng);
                    }
                }
                b.x = b.x.clamp(-5.0, w + 5.0);
                b.y = b.y.clamp(2.0, h);
            }
            self.draw(&b, t);
            self.bf[k] = b;
        }
        // przerysuj stare i nowe ramki motyli
        let bg = self.col[5];
        for k in 0..BF_N {
            let b = self.bf[k];
            let s = b.size;
            let r = ((b.x - s - 2.0).floor() as i32, ((b.y - s) / ASPECT - 2.0).floor() as i32, (b.x + s + 3.0).ceil() as i32, ((b.y + s) / ASPECT + 2.0).ceil() as i32);
            let p = b.rect;
            self.pix.write_rect(g, p.0, p.1, p.2, p.3, bg);
            self.pix.write_rect(g, r.0, r.1, r.2, r.3, bg);
            self.bf[k].rect = r;
        }
    }

    fn colors(&self) -> &'static [ColorSlot] {
        &BF_COLORS
    }

    fn set_colors(&mut self, c: &[u32]) {
        for (i, s) in BF_COLORS.iter().enumerate() {
            self.col[i] = c.get(i).copied().unwrap_or(s.default);
        }
    }
}
