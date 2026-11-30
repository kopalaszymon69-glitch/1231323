//! Tapety: Pod wodą.

use super::nature::{paint_vgrad, Layer};
use super::*;
use crate::color;
use crate::grid::{Cell, Grid};

// ===========================================================================
// Akwarium
// ===========================================================================

pub fn aquarium() -> Box<dyn Effect> {
    Box::new(Aquarium { layer: Layer::new(), fish: Vec::new(), plants: Vec::new(), bubbles: Vec::new(), sand: 0, bx: 0, next_bub: 0.0 })
}

/// Kształty ryb: [mała, duża] płynąca w prawo / w lewo.
const FISH_R: [&str; 2] = ["><>", "><(((º>"];
const FISH_L: [&str; 2] = ["<><", "<º)))><"];
const FISH_PAL: [u32; 8] = [0xd88a48, 0xd4b44c, 0x4cb4b4, 0xc8708a, 0x8c9cd8, 0xb8c86a, 0xd46c50, 0x9ad0e0];

#[derive(Clone, Copy)]
struct Fish {
    x: f32,
    y: f32,
    vx: f32,
    big: bool,
    c: u32,
    ph: f32,
    next_turn: f32,
}

#[derive(Clone, Copy)]
struct Plant {
    x: i32,
    h: i32,
    ph: f32,
    speed: f32,
    c: u32,
}

#[derive(Clone, Copy, Default)]
struct Bub {
    x: f32,
    y: f32,
    vy: f32,
    ph: f32,
    on: bool,
}

struct Aquarium {
    layer: Layer,
    fish: Vec<Fish>,
    plants: Vec<Plant>,
    bubbles: Vec<Bub>,
    /// Pierwszy wiersz piasku.
    sand: i32,
    /// Kolumna, z której wypływają bąbelki.
    bx: i32,
    next_bub: f32,
}

impl Aquarium {
    fn new_fish(&self, rng: &mut Rng, anywhere: bool) -> Fish {
        let cols = self.layer.cols as f32;
        let big = rng.chance(0.35);
        let right = rng.chance(0.5);
        let speed = if big { rng.range(1.2, 2.8) } else { rng.range(2.5, 5.5) };
        let len = if big { 7.0 } else { 3.0 };
        let x = if anywhere {
            rng.range(-len, cols)
        } else if right {
            -len - rng.range(0.0, 12.0)
        } else {
            cols + rng.range(0.0, 12.0)
        };
        let ymax = (self.sand - 2).max(1) as f32;
        Fish {
            x,
            y: rng.range(1.5f32.min(ymax), ymax),
            vx: if right { speed } else { -speed },
            big,
            c: color::scale(rng.pick(&FISH_PAL), rng.range(0.75, 0.95)),
            ph: rng.range(0.0, 6.3),
            next_turn: rng.range(5.0, 25.0),
        }
    }
}

impl Effect for Aquarium {
    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (cols, rows) = (g.cols as i32, g.rows as i32);
        paint_vgrad(g, &[(0.0, 0x0e2b45), (0.5, 0x0a1f35), (1.0, 0x061426)]);
        // piasek
        let sand_h = if rows >= 10 { 2 } else { 1 };
        self.sand = rows - sand_h;
        for y in self.sand..rows {
            for x in 0..cols {
                let bg = if y == self.sand { 0x231e15 } else { 0x1c1810 };
                let h = hash2(x, y);
                let ch = match h % 9 {
                    0 => '.',
                    1 => ',',
                    2 => '`',
                    3 => '.',
                    _ => ' ',
                };
                g.set(x, y, Cell::new(ch, 0x5a4c34, bg));
            }
        }
        // kamyk, z którego lecą bąbelki
        self.bx = (cols as f32 * 0.16) as i32;
        let sy = self.sand - 1;
        for (dx, ch) in [(-1, '▄'), (0, '█'), (1, '▄')] {
            if let Some(i) = (sy >= 0).then(|| (sy * cols + self.bx + dx) as usize).filter(|_| self.bx + dx >= 0 && self.bx + dx < cols) {
                let bg = g.cells[i].bg;
                g.cells[i] = Cell::new(ch, 0x2c3440, bg);
            }
        }
        self.layer.capture(g);
        // wodorosty
        self.plants.clear();
        let np = (cols / 12).max(1);
        let greens = [0x2a6a3c, 0x36804a, 0x4a7a30, 0x2c6450];
        for i in 0..np {
            let x = ((i as f32 + cx.rng.range(0.15, 0.85)) * cols as f32 / np as f32) as i32;
            if (x - self.bx).abs() < 3 {
                continue;
            }
            let h = (self.sand as f32 * cx.rng.range(0.2, 0.55)).round() as i32;
            self.plants.push(Plant { x, h: h.max(1), ph: cx.rng.range(0.0, 10.0), speed: cx.rng.range(0.9, 1.5), c: cx.rng.pick(&greens) });
        }
        // ryby
        self.fish.clear();
        let nf = ((cols * rows) as usize / 650).max(2);
        for _ in 0..nf {
            let f = self.new_fish(&mut cx.rng, true);
            self.fish.push(f);
        }
        self.bubbles.clear();
        self.bubbles.resize(24, Bub::default());
        self.next_bub = 0.0;
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (dt, t) = (cx.dt, cx.t);
        self.layer.restore(g);
        let cols = self.layer.cols;

        // powierzchnia wody
        for x in 0..cols {
            let v = (x as f32 * 0.45 + t * 0.8).sin() + 0.5 * (x as f32 * 0.17 - t * 0.5).sin();
            let ch = if v > 0.6 {
                '~'
            } else if v > -0.4 {
                '-'
            } else {
                ' '
            };
            self.layer.put(g, x, 0, ch, 0x3a6a8c);
        }

        // wodorosty: naprzemienne ( ) z falą wędrującą w górę łodygi
        for p in &self.plants {
            for r in 0..p.h {
                let y = self.sand - 1 - r;
                let ph = (t * p.speed + p.ph - r as f32 * 0.45).floor() as i32;
                let odd = ph.rem_euclid(2) == 1;
                let c = color::lerp(color::scale(p.c, 0.55), p.c, r as f32 / p.h as f32);
                self.layer.put(g, p.x + odd as i32, y, if odd { ')' } else { '(' }, c);
            }
        }

        // ryby
        for fi in 0..self.fish.len() {
            let mut f = self.fish[fi];
            f.x += f.vx * dt;
            f.y += 0.25 * (t * 0.5 + f.ph).sin() * dt;
            let len = if f.big { 7.0 } else { 3.0 };
            let gone = (f.vx > 0.0 && f.x > cols as f32 + 1.0) || (f.vx < 0.0 && f.x < -len - 1.0);
            if gone {
                f = self.new_fish(&mut cx.rng, false);
            } else if t > f.next_turn {
                // czasem zawraca (tylko w pełni widoczna)
                f.next_turn = t + cx.rng.range(6.0, 25.0);
                if f.x > 1.0 && f.x + len < cols as f32 - 1.0 && cx.rng.chance(0.35) {
                    f.vx = -f.vx;
                }
            }
            self.fish[fi] = f;
            let shape = if f.vx > 0.0 { FISH_R[f.big as usize] } else { FISH_L[f.big as usize] };
            let (x0, y) = (f.x.floor() as i32, f.y.round() as i32);
            for (k, ch) in shape.chars().enumerate() {
                let c = if ch == 'º' { 0xe8e8e0 } else { f.c };
                self.layer.put(g, x0 + k as i32, y, ch, c);
            }
        }

        // bąbelki z jednego miejsca
        self.next_bub -= dt;
        if self.next_bub <= 0.0 {
            self.next_bub = cx.rng.range(0.25, 0.8);
            if let Some(b) = self.bubbles.iter_mut().find(|b| !b.on) {
                *b = Bub { x: self.bx as f32 + 0.5, y: (self.sand - 2) as f32 + 0.9, vy: cx.rng.range(3.0, 5.0), ph: cx.rng.range(0.0, 6.3), on: true };
            }
        }
        let depth = self.sand.max(1) as f32;
        for b in self.bubbles.iter_mut().filter(|b| b.on) {
            b.y -= b.vy * dt;
            if b.y < 1.0 {
                b.on = false;
                continue;
            }
            let h = 1.0 - b.y / depth;
            let x = b.x + 0.7 * (t * 3.0 + b.ph).sin() * h.min(1.0);
            let ch = if h < 0.2 {
                '.'
            } else if h < 0.45 {
                '°'
            } else if h < 0.75 {
                'o'
            } else {
                'O'
            };
            self.layer.put(g, x.floor() as i32, b.y.floor() as i32, ch, color::lerp(0x5a88b0, 0xa0cce8, h));
        }
    }
}

// ===========================================================================
// Bąbelki
// ===========================================================================

pub fn bubbles() -> Box<dyn Effect> {
    Box::new(Bubbles { layer: Layer::new(), ray: Vec::new(), lv: Vec::new(), pal: Vec::new(), bubs: Vec::new(), vents: Vec::new() })
}

/// Poziomy jasności smug światła.
const RAY_LV: usize = 6;
/// Nachylenie smug (kolumny na wiersz).
const RAY_SLOPE: f32 = 0.55;

#[derive(Clone, Copy, Default)]
struct Bubble {
    x0: f32,
    y: f32,
    size0: f32,
    amp: f32,
    w: f32,
    ph: f32,
    pop_y: f32,
    pop: f32,
}

struct Bubbles {
    layer: Layer,
    /// Profil smug światła wzdłuż osi u = x + y·slope (liczony co klatkę).
    ray: Vec<f32>,
    /// Bieżący poziom światła w komórce.
    lv: Vec<u8>,
    /// Kolory tła: [wiersz][poziom].
    pal: Vec<[u32; RAY_LV]>,
    bubs: Vec<Bubble>,
    vents: Vec<f32>,
}

impl Bubbles {
    fn respawn(&self, b: &mut Bubble, rng: &mut Rng, fresh: bool) {
        let (cols, rows) = (self.layer.cols as f32, self.layer.rows as f32);
        b.x0 = if !self.vents.is_empty() && rng.chance(0.5) { rng.pick(&self.vents) + rng.range(-1.0, 1.0) } else { rng.range(0.0, cols) };
        b.y = if fresh { rng.range(0.0, rows) } else { rows + rng.range(0.0, 4.0) };
        b.size0 = rng.range(0.0, 0.4);
        b.amp = rng.range(0.3, 1.4);
        b.w = rng.range(1.5, 3.0);
        b.ph = rng.range(0.0, 6.3);
        b.pop_y = rng.range(0.0, rows * 0.22);
        b.pop = -1.0;
    }
}

impl Effect for Bubbles {
    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (cols, rows) = (g.cols as i32, g.rows as i32);
        paint_vgrad(g, &[(0.0, 0x082040), (0.5, 0x051530), (1.0, 0x020814)]);
        // ciemne skały na dnie
        let seed = (cx.rng.next_u32() & 0xFFFF) as i32;
        self.vents.clear();
        for x in 0..cols {
            let h = (fbm(x as f32 * 0.06, 0.7, 3, seed) * rows as f32 * 0.12).round() as i32 - 1;
            for y in (rows - h).max(0)..rows {
                g.set(x, y, Cell::new(' ', 0x02060e, 0x02060e));
            }
        }
        for _ in 0..(cols / 40).max(1) {
            self.vents.push(cx.rng.range(0.0, cols as f32));
        }
        self.layer.capture(g);
        // paleta tła z rozjaśnieniem od smug (płytsze = jaśniejsze)
        self.pal.clear();
        for y in 0..rows {
            let base = self.layer.bg[(y * cols) as usize].bg;
            let mut p = [0u32; RAY_LV];
            for (l, c) in p.iter_mut().enumerate() {
                *c = color::lerp(base, 0x2a5a80, l as f32 / (RAY_LV - 1) as f32 * 0.3);
            }
            self.pal.push(p);
        }
        self.ray.clear();
        self.ray.resize((cols as f32 + rows as f32 * RAY_SLOPE) as usize + 2, 0.0);
        self.lv.clear();
        self.lv.resize(g.cells.len(), 0);
        let n = ((cols * rows) as usize / 110).max(4);
        self.bubs.clear();
        for _ in 0..n {
            let mut b = Bubble::default();
            self.respawn(&mut b, &mut cx.rng, true);
            self.bubs.push(b);
        }
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (dt, t) = (cx.dt, cx.t);
        self.layer.restore(g);
        let (cols, rows) = (self.layer.cols, self.layer.rows);

        // smugi światła z góry – profil 1D, potem tylko odczyt per komórka
        for (u, r) in self.ray.iter_mut().enumerate() {
            let u = u as f32;
            let v = 0.5 * (u * 0.07 + t * 0.05).sin() + 0.35 * (u * 0.13 - t * 0.08 + 1.3).sin() + 0.4 * (u * 0.031 + t * 0.03).sin();
            *r = ((v - 0.2) * 1.2).clamp(0.0, 1.0);
        }
        for y in 0..rows {
            let fall = (1.0 - y as f32 / rows as f32).powf(1.4);
            let shift = (rows - 1 - y) as f32 * RAY_SLOPE;
            for x in 0..cols {
                let u = (x as f32 + shift) as usize;
                let i = (y * cols + x) as usize;
                if self.layer.bg[i].ch != ' ' || self.layer.bg[i].bg == 0x02060e {
                    continue;
                }
                let l = ((self.ray[u.min(self.ray.len() - 1)] * fall * (RAY_LV - 1) as f32).round() as usize).min(RAY_LV - 1);
                if self.lv[i] as usize != l {
                    self.lv[i] = l as u8;
                    let c = self.pal[y as usize][l];
                    self.layer.set_bg(g, i, Cell::new(' ', c, c));
                }
            }
        }

        // bąbelki: rosną, wznosząc się, i pękają u góry
        for bi in 0..self.bubs.len() {
            let mut b = self.bubs[bi];
            let x = b.x0 + b.amp * (b.w * t + b.ph).sin();
            if b.pop >= 0.0 {
                b.pop += dt;
                let (xi, yi) = (x.floor() as i32, b.y.floor() as i32);
                if b.pop < 0.12 {
                    self.layer.put(g, xi, yi, '*', 0x8ab8dc);
                } else if b.pop < 0.32 {
                    self.layer.put(g, xi - 1, yi, '·', 0x4c7aa0);
                    self.layer.put(g, xi + 1, yi, '·', 0x4c7aa0);
                } else {
                    self.respawn(&mut b, &mut cx.rng, false);
                }
                self.bubs[bi] = b;
                continue;
            }
            let h = (1.0 - b.y / rows as f32).clamp(0.0, 1.0);
            let size = b.size0 + h * 0.7;
            b.y -= (2.0 + 3.5 * size) * dt;
            if b.y < b.pop_y {
                b.pop = 0.0;
            }
            let (ch, c) = if size < 0.3 {
                ('·', 0x3a6890)
            } else if size < 0.55 {
                ('°', 0x5a8ab4)
            } else if size < 0.8 {
                ('o', 0x78a8d0)
            } else {
                ('O', 0x96c2e4)
            };
            self.layer.put(g, x.floor() as i32, b.y.floor() as i32, ch, c);
            self.bubs[bi] = b;
        }
    }
}

// ===========================================================================
// Meduzy
// ===========================================================================

pub fn jellyfish() -> Box<dyn Effect> {
    Box::new(Jellyfish { layer: Layer::new(), jellies: Vec::new(), plankton: Vec::new() })
}

/// Kopuły: [mała, duża][rozprężona, skurczona][wiersz].
const DOME: [[[&str; 2]; 2]; 2] = [
    [[" .-~~-. ", "(      )"], ["  .--.  ", "  (  )  "]],
    [[" .-~~~~-. ", "(        )"], ["  .-~~-.  ", "  (    )  "]],
];
/// Przesunięcia macek względem środka: [mała, duża].
const TENTACLES: [&[f32]; 2] = [&[-2.0, 0.0, 2.0], &[-3.0, -1.0, 1.0, 3.0]];
const JELLY_PAL: [u32; 5] = [0xd078b4, 0xa07ce0, 0x58ccc4, 0x7aa8e8, 0xe08aa0];

#[derive(Clone, Copy)]
struct Jelly {
    x: f32,
    y: f32,
    big: bool,
    c: u32,
    /// Częstość pulsowania (rad/s) i faza.
    f: f32,
    ph: f32,
    len: i32,
}

#[derive(Clone, Copy)]
struct Speck {
    x: f32,
    y: f32,
    seed: f32,
    ch: char,
    c: u32,
}

struct Jellyfish {
    layer: Layer,
    jellies: Vec<Jelly>,
    plankton: Vec<Speck>,
}

fn new_jelly(rng: &mut Rng, cols: f32, rows: f32, anywhere: bool) -> Jelly {
    let big = rng.chance(0.5);
    Jelly {
        x: rng.range(4.0f32.min(cols * 0.5), (cols - 4.0).max(cols * 0.5)),
        y: if anywhere { rng.range(0.0, rows) } else { rows + rng.range(1.0, rows * 0.3 + 2.0) },
        big,
        c: rng.pick(&JELLY_PAL),
        f: rng.range(1.8, 2.8),
        ph: rng.range(0.0, 6.3),
        len: if big { rng.below(4) as i32 + 5 } else { rng.below(3) as i32 + 3 },
    }
}

impl Effect for Jellyfish {
    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (cols, rows) = (g.cols as i32, g.rows as i32);
        paint_vgrad(g, &[(0.0, 0x07142c), (0.45, 0x040b1c), (1.0, 0x01040b)]);
        self.layer.capture(g);
        let n = ((cols * rows) / 2600).clamp(2, 12) as usize;
        self.jellies.clear();
        for i in 0..n {
            let mut j = new_jelly(&mut cx.rng, cols as f32, rows as f32, true);
            // rozłożone w pionie, żeby nie startowały razem
            j.y = (i as f32 + cx.rng.range(0.0, 0.8)) * rows as f32 / n as f32;
            self.jellies.push(j);
        }
        let np = ((cols * rows) as usize / 110).max(3);
        let pal = [0x1c3244, 0x284256, 0x345468, 0x24443c, 0x3a5a6c];
        self.plankton.clear();
        for _ in 0..np {
            self.plankton.push(Speck {
                x: cx.rng.range(0.0, cols as f32),
                y: cx.rng.range(0.0, rows as f32),
                seed: cx.rng.range(0.0, 300.0),
                ch: cx.rng.pick(&['·', '·', '.', '·', '°']),
                c: cx.rng.pick(&pal),
            });
        }
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (dt, t) = (cx.dt, cx.t);
        self.layer.restore(g);
        let (cols, rows) = (self.layer.cols as f32, self.layer.rows as f32);

        // ruch meduz: wypchnięcie przy skurczu kopuły
        for j in self.jellies.iter_mut() {
            let s = (t * j.f + j.ph).sin();
            j.y -= (0.45 + 2.2 * s.max(0.0).powi(2)) * dt;
            j.x += 0.35 * (t * 0.11 + j.ph).sin() * dt;
            if j.y + 3.0 + (j.len as f32) < 0.0 {
                *j = new_jelly(&mut cx.rng, cols, rows, false);
            }
        }

        // poświata wokół kopuł
        for j in &self.jellies {
            let (cx0, cy0) = (j.x, j.y + 1.0);
            let (rx, ry) = (if j.big { 9.0 } else { 7.0 }, 3.2 + j.len as f32 * 0.35);
            let (x0, x1) = ((cx0 - rx).floor() as i32, (cx0 + rx).ceil() as i32);
            let (y0, y1) = ((cy0 - 2.5).floor() as i32, (cy0 + ry).ceil() as i32);
            for y in y0..=y1 {
                for x in x0..=x1 {
                    let dx = (x as f32 + 0.5 - cx0) / rx;
                    let dy = (y as f32 + 0.5 - cy0) / if (y as f32) < cy0 { 2.5 } else { ry };
                    let d = dx * dx + dy * dy;
                    if d < 1.0 {
                        if let Some(i) = self.layer.idx(x, y) {
                            let k = quant(1.0 - d, 4) * 0.16;
                            if k > 0.0 {
                                let bg = color::lerp(self.layer.bg[i].bg, j.c, k);
                                let c = g.cells[i];
                                self.layer.put_cell(g, x, y, Cell::new(c.ch, c.fg, bg));
                            }
                        }
                    }
                }
            }
        }

        // plankton dryfujący z prądem
        for p in self.plankton.iter_mut() {
            p.x += (noise2(t * 0.08 + p.seed, 0.3, 41) - 0.5) * 1.6 * dt + 0.15 * dt;
            p.y += (noise2(t * 0.08 + p.seed, 5.3, 42) - 0.5) * 0.8 * dt;
            p.x = p.x.rem_euclid(cols.max(1.0));
            p.y = p.y.rem_euclid(rows.max(1.0));
            self.layer.put_over(g, p.x.floor() as i32, p.y.floor() as i32, p.ch, p.c);
        }

        // kopuły i macki
        for (ji, j) in self.jellies.iter().enumerate() {
            let s = (t * j.f + j.ph).sin();
            let contracted = s > 0.25;
            let dome = &DOME[j.big as usize][contracted as usize];
            let w = dome[0].chars().count() as i32;
            let (xc, y0) = (j.x.round() as i32, j.y.round() as i32);
            let left = xc - w / 2;
            let body = color::scale(j.c, 0.9);
            let fill = color::scale(j.c, 0.3);
            for (r, row) in dome.iter().enumerate() {
                let first = row.find(|c: char| c != ' ').unwrap_or(0);
                let last = row.rfind(|c: char| c != ' ').unwrap_or(0);
                for (k, ch) in row.chars().enumerate() {
                    if k < first || k > last {
                        continue;
                    }
                    let (x, y) = (left + k as i32, y0 + r as i32);
                    if ch == ' ' {
                        if let Some(i) = self.layer.idx(x, y) {
                            let bg = color::lerp(g.cells[i].bg, j.c, 0.22);
                            self.layer.put_cell(g, x, y, Cell::new(' ', fill, bg));
                        }
                    } else {
                        self.layer.put_over(g, x, y, ch, body);
                    }
                }
            }
            let spread = if contracted { 0.6 } else { 1.0 };
            for (si, &off) in TENTACLES[j.big as usize].iter().enumerate() {
                for r in 0..j.len {
                    let w = (t * 1.8 + r as f32 * 0.8 + si as f32 * 1.7 + j.ph + ji as f32).sin();
                    let ch = if w > 0.45 {
                        ')'
                    } else if w < -0.45 {
                        '('
                    } else {
                        '|'
                    };
                    let sway = (w * 0.7 * r as f32 / j.len as f32).round() as i32;
                    let x = (j.x + off * spread).round() as i32 + sway;
                    let c = color::lerp(color::scale(j.c, 0.75), color::scale(j.c, 0.2), r as f32 / j.len as f32);
                    self.layer.put_over(g, x, y0 + 2 + r, ch, c);
                }
            }
        }
    }
}
