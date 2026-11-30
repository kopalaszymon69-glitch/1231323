//! Tapety: Pod wodą.

use super::nature::{grey, hue_rot, mix, mix_fast, paint_vgrad, set_slots, shifted, slot_defaults, Layer, RowCursor};
use super::*;
use crate::color;
use crate::grid::{Cell, Grid};

// ===========================================================================
// Akwarium
// ===========================================================================

pub fn aquarium() -> Box<dyn Effect> {
    Box::new(Aquarium {
        layer: Layer::new(),
        fish: Vec::new(),
        plants: Vec::new(),
        bubbles: Vec::new(),
        sand: 0,
        bx: 0,
        next_bub: 0.0,
        pal: slot_defaults(AQUA_SLOTS),
        fish_pal: [0; 8],
        surf: 0,
        eye: 0,
        bub: [0; 2],
        cur: RowCursor::default(),
    })
}

const AQUA_SLOTS: &[ColorSlot] = &[
    ColorSlot { id: "bg", name: "Background", default: 0x0a1f35 },
    ColorSlot { id: "sand", name: "Sand", default: 0x231e15 },
    ColorSlot { id: "plants", name: "Seaweed", default: 0x36804a },
    ColorSlot { id: "fish", name: "Fish", default: 0xd88a48 },
    ColorSlot { id: "fish2", name: "Fish 2", default: 0x4cb4b4 },
    ColorSlot { id: "bubbles", name: "Bubbles", default: 0xa0cce8 },
];

/// Kształty ryb: [mała, duża] płynąca w prawo / w lewo.
const FISH_R: [&str; 2] = ["><>", "><(((º>"];
const FISH_L: [&str; 2] = ["<><", "<º)))><"];
/// Znak i kolor w komórce (o ile mieści się w siatce), tło bez zmian.
fn ink(g: &mut Grid, x: i32, y: i32, ch: char, fg: u32) {
    if x >= 0 && y >= 0 && (x as usize) < g.cols && (y as usize) < g.rows {
        let bg = g.get(x as usize, y as usize).bg;
        g.set(x, y, Cell::new(ch, fg, bg));
    }
}

#[derive(Clone, Copy)]
struct Fish {
    x: f32,
    y: f32,
    vx: f32,
    big: bool,
    c: u32,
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
    pal: [u32; 6],
    /// Kolory wyliczone ze slotów: ryby, powierzchnia, oko, bąbelki [nisko, wysoko].
    fish_pal: [u32; 8],
    surf: u32,
    eye: u32,
    bub: [u32; 2],
    /// Kursor kolumn powierzchni wody.
    cur: RowCursor,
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
        // tor (wiersz) z najmniejszą liczbą innych ryb – mniej nakładania
        let (ymin, ymax) = (2.min(self.sand - 2).max(0), (self.sand - 2).max(1));
        let mut y = ymin;
        let mut best = usize::MAX;
        for _ in 0..6 {
            let c = ymin + rng.below((ymax - ymin).max(1) as usize) as i32;
            let n = self.fish.iter().filter(|f| f.y as i32 == c).count();
            if n < best {
                best = n;
                y = c;
            }
        }
        Fish {
            x,
            y: y as f32,
            vx: if right { speed } else { -speed },
            big,
            c: color::scale(rng.pick(&self.fish_pal), rng.range(0.75, 0.95)),
            next_turn: rng.range(5.0, 25.0),
        }
    }
}

impl Effect for Aquarium {
    fn colors(&self) -> &'static [ColorSlot] {
        AQUA_SLOTS
    }

    fn set_colors(&mut self, colors: &[u32]) {
        set_slots(&mut self.pal, colors);
    }

    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (cols, rows) = (g.cols as i32, g.rows as i32);
        let [bg, sand_c, plant_c, f1, f2, bub_c] = self.pal;
        self.eye = color::scale(grey(bub_c), 1.2);
        self.fish_pal = [f1, hue_rot(f1, 20.0), f2, hue_rot(f1, -35.0), hue_rot(f2, 50.0), hue_rot(f1, 55.0), hue_rot(f1, -12.0), mix(f2, self.eye, 0.45)];
        self.surf = mix(bg, bub_c, 0.42);
        self.bub = [mix(bg, bub_c, 0.55), bub_c];
        let rock = color::scale(grey(mix(bg, sand_c, 0.5)), 1.25);
        paint_vgrad(g, &shifted([(0.0, 0x0e2b45), (0.5, 0x0a1f35), (1.0, 0x061426)], 0x0a1f35, bg));
        // piasek
        let sand_h = if rows >= 10 { 2 } else { 1 };
        self.sand = rows - sand_h;
        for y in self.sand..rows {
            for x in 0..cols {
                let bg = if y == self.sand { sand_c } else { color::scale(sand_c, 0.8) };
                let h = hash2(x, y);
                let ch = match h % 9 {
                    0 => '.',
                    1 => ',',
                    2 => '`',
                    3 => '.',
                    _ => ' ',
                };
                g.set(x, y, Cell::new(ch, color::scale(sand_c, 2.55), bg));
            }
        }
        // kamienie na piasku i kamyk, z którego lecą bąbelki
        self.bx = (cols as f32 * 0.16) as i32;
        let sy = self.sand - 1;
        for _ in 0..(cols / 45).max(1) {
            let (x, w) = (cx.rng.below(cols as usize) as i32, 1 + cx.rng.below(3) as i32);
            let c = cx.rng.pick(&[rock, mix(rock, sand_c, 0.3), mix(rock, bg, 0.3)]);
            for dx in -w..=w {
                ink(g, x + dx, sy, if dx.abs() == w { '▄' } else { '█' }, c);
            }
            for dx in -w + 2..=w - 2 {
                ink(g, x + dx, sy - 1, '▄', c);
            }
        }
        for (dx, ch) in [(-1, '▄'), (0, '█'), (1, '▄')] {
            ink(g, self.bx + dx, sy, ch, mix(rock, bub_c, 0.08));
        }
        self.layer.capture(g);
        // wodorosty
        self.plants.clear();
        let np = (cols / 12).max(1);
        let greens = [color::scale(plant_c, 0.82), plant_c, color::scale(hue_rot(plant_c, -35.0), 0.9), color::scale(hue_rot(plant_c, 25.0), 0.78)];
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
        let nf = ((cols * rows) as usize / 420).max(2);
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

        // powierzchnia wody (część tła; zmienia się wolno – 15 przejść/s)
        let (start, n) = self.cur.advance(dt, 15.0, cols);
        for k in 0..n {
            let x = (start + k) % cols;
            let v = (x as f32 * 0.45 + t * 0.8).sin() + 0.5 * (x as f32 * 0.17 - t * 0.5).sin();
            let ch = if v > 0.6 {
                '~'
            } else if v > -0.4 {
                '-'
            } else {
                ' '
            };
            let i = x as usize;
            let bg = self.layer.bg[i].bg;
            self.layer.set_bg(g, i, Cell::new(ch, self.surf, bg));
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
            let (x0, y) = (f.x.floor() as i32, f.y as i32);
            for (k, ch) in shape.chars().enumerate() {
                let c = if ch == 'º' { self.eye } else { f.c };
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
            self.layer.put(g, x.floor() as i32, b.y.floor() as i32, ch, mix(self.bub[0], self.bub[1], h));
        }
    }
}

// ===========================================================================
// Bąbelki
// ===========================================================================

pub fn bubbles() -> Box<dyn Effect> {
    Box::new(Bubbles {
        layer: Layer::new(),
        ray: Vec::new(),
        lv: Vec::new(),
        pal: Vec::new(),
        bubs: Vec::new(),
        vents: Vec::new(),
        slots: slot_defaults(BUB_SLOTS),
        bcol: [0; 6],
        cur: RowCursor::default(),
    })
}

const BUB_SLOTS: &[ColorSlot] = &[
    ColorSlot { id: "bg", name: "Background", default: 0x051530 },
    ColorSlot { id: "bubbles", name: "Bubbles", default: 0x96c2e4 },
    ColorSlot { id: "light", name: "Light rays", default: 0x2a5a80 },
    ColorSlot { id: "seabed", name: "Seabed", default: 0x02060e },
];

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
    slots: [u32; 4],
    /// Bąbelki wg wielkości (· ° o O) i pękanie (* ·).
    bcol: [u32; 6],
    cur: RowCursor,
}

/// Odświeżanie smug światła (pełne przejścia na sekundę) – płyną bardzo wolno.
const RAY_HZ: f32 = 4.0;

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
    fn colors(&self) -> &'static [ColorSlot] {
        BUB_SLOTS
    }

    fn set_colors(&mut self, colors: &[u32]) {
        set_slots(&mut self.slots, colors);
    }

    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (cols, rows) = (g.cols as i32, g.rows as i32);
        let [bg, bub, light, seabed] = self.slots;
        self.bcol = [mix(bg, bub, 0.47), mix(bg, bub, 0.67), mix(bg, bub, 0.84), bub, mix(bg, bub, 0.92), mix(bg, bub, 0.57)];
        paint_vgrad(g, &shifted([(0.0, 0x082040), (0.5, 0x051530), (1.0, 0x020814)], 0x051530, bg));
        // ciemne skały na dnie
        let seed = (cx.rng.next_u32() & 0xFFFF) as i32;
        self.vents.clear();
        for x in 0..cols {
            let h = (fbm(x as f32 * 0.06, 0.7, 3, seed) * rows as f32 * 0.12).round() as i32 - 1;
            for y in (rows - h).max(0)..rows {
                g.set(x, y, Cell::new(' ', seabed, seabed));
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
                *c = mix(base, light, l as f32 / (RAY_LV - 1) as f32 * 0.3);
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

        // smugi światła z góry – profil 1D, potem tylko odczyt per komórka;
        // płyną bardzo wolno, więc wiersze odświeżamy po kilka na klatkę
        let (start, n) = self.cur.advance(dt, RAY_HZ, rows);
        if n > 0 {
            for (u, r) in self.ray.iter_mut().enumerate() {
                let u = u as f32;
                let v = 0.5 * (u * 0.07 + t * 0.05).sin() + 0.35 * (u * 0.13 - t * 0.08 + 1.3).sin() + 0.4 * (u * 0.031 + t * 0.03).sin();
                *r = ((v - 0.2) * 1.2).clamp(0.0, 1.0);
            }
        }
        for k in 0..n {
            let y = (start + k) % rows;
            let fall = (1.0 - y as f32 / rows as f32).powf(1.4);
            let shift = (rows - 1 - y) as f32 * RAY_SLOPE;
            for x in 0..cols {
                let u = (x as f32 + shift) as usize;
                let i = (y * cols + x) as usize;
                if self.layer.bg[i].ch != ' ' || self.layer.bg[i].bg == self.slots[3] {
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
                    self.layer.put(g, xi, yi, '*', self.bcol[4]);
                } else if b.pop < 0.32 {
                    self.layer.put(g, xi - 1, yi, '·', self.bcol[5]);
                    self.layer.put(g, xi + 1, yi, '·', self.bcol[5]);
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
                ('·', self.bcol[0])
            } else if size < 0.55 {
                ('°', self.bcol[1])
            } else if size < 0.8 {
                ('o', self.bcol[2])
            } else {
                ('O', self.bcol[3])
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
    Box::new(Jellyfish { layer: Layer::new(), jellies: Vec::new(), plankton: Vec::new(), pal: slot_defaults(JELLY_SLOTS), jpal: [0; 5] })
}

const JELLY_SLOTS: &[ColorSlot] = &[
    ColorSlot { id: "bg", name: "Background", default: 0x040b1c },
    ColorSlot { id: "jelly", name: "Jellyfish", default: 0xe07cc0 },
    ColorSlot { id: "jelly2", name: "Jellyfish 2", default: 0xa884f0 },
    ColorSlot { id: "jelly3", name: "Jellyfish 3", default: 0x5cd8cc },
    ColorSlot { id: "plankton", name: "Plankton", default: 0x345468 },
];

/// Kopuły (parasole): [mała, duża][rozprężona, skurczona][wiersz].
const DOME: [[[&str; 3]; 2]; 2] = [
    [["  .-~-.  ", " /     \\ ", "'~^~^~^~'"], ["   .-.   ", "  (   )  ", "  '^~^'  "]],
    [["   .-~~~-.   ", " .'       '. ", "'~^~^~^~^~^~'"], ["    .-~-.    ", "   (     )   ", "   '^~^~^'   "]],
];
/// Macki: (przesunięcie od środka, względna długość) – [mała, duża].
const TENTACLES: [&[(f32, f32)]; 2] = [&[(-2.0, 0.7), (0.0, 1.0), (2.0, 0.7)], &[(-4.0, 0.6), (-2.0, 0.85), (0.0, 1.0), (2.0, 0.85), (4.0, 0.6)]];
/// Poziomy poświaty.
const HALO_LV: u32 = 6;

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
    pal: [u32; 5],
    /// Kolory meduz rozpięte z trzech slotów.
    jpal: [u32; 5],
}

fn new_jelly(rng: &mut Rng, pal: &[u32; 5], cols: f32, rows: f32, anywhere: bool) -> Jelly {
    let big = rng.chance(0.55);
    Jelly {
        x: rng.range(6.0f32.min(cols * 0.5), (cols - 6.0).max(cols * 0.5)),
        y: if anywhere { rng.range(0.0, rows) } else { rows + rng.range(1.0, rows * 0.3 + 2.0) },
        big,
        c: rng.pick(pal),
        f: rng.range(1.7, 2.6),
        ph: rng.range(0.0, 6.3),
        len: if big { rng.below(4) as i32 + 6 } else { rng.below(3) as i32 + 4 },
    }
}

impl Effect for Jellyfish {
    fn colors(&self) -> &'static [ColorSlot] {
        JELLY_SLOTS
    }

    fn set_colors(&mut self, colors: &[u32]) {
        set_slots(&mut self.pal, colors);
    }

    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (cols, rows) = (g.cols as i32, g.rows as i32);
        let [bg, j1, j2, j3, pl] = self.pal;
        self.jpal = [j1, j2, j3, mix(j2, j3, 0.5), hue_rot(j1, 15.0)];
        paint_vgrad(g, &shifted([(0.0, 0x07142c), (0.45, 0x040b1c), (1.0, 0x01040b)], 0x040b1c, bg));
        self.layer.capture(g);
        let n = ((cols * rows) / 1500).clamp(3, 14) as usize;
        self.jellies.clear();
        for i in 0..n {
            let mut j = new_jelly(&mut cx.rng, &self.jpal, cols as f32, rows as f32, true);
            // rozłożone w pionie, żeby nie startowały razem
            j.y = (i as f32 + cx.rng.range(0.0, 0.8)) * rows as f32 / n as f32 - 2.0;
            self.jellies.push(j);
        }
        let np = ((cols * rows) as usize / 110).max(3);
        let pal = [mix(bg, pl, 0.55), mix(bg, pl, 0.78), pl, hue_rot(mix(bg, pl, 0.75), -45.0), color::scale(pl, 1.12)];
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

        // ruch meduz: wypchnięcie przy skurczu parasola
        for j in self.jellies.iter_mut() {
            let s = (t * j.f + j.ph).sin();
            j.y -= (0.4 + 2.0 * s.max(0.0).powi(2)) * dt;
            j.x += 0.35 * (t * 0.11 + j.ph).sin() * dt;
            if j.y + 4.0 + (j.len as f32) < 0.0 {
                *j = new_jelly(&mut cx.rng, &self.jpal, cols, rows, false);
            }
        }

        // miękka poświata wokół parasoli
        for j in &self.jellies {
            let (cx0, cy0) = (j.x, j.y.round() + 1.5);
            let (rx, ry_up, ry_dn) = (if j.big { 11.0 } else { 8.0 }, 3.0, 2.5 + j.len as f32 * 0.4);
            let (x0, x1) = ((cx0 - rx).floor() as i32, (cx0 + rx).ceil() as i32);
            let (y0, y1) = ((cy0 - ry_up).floor() as i32, (cy0 + ry_dn).ceil() as i32);
            for y in y0..=y1 {
                let ry = if (y as f32 + 0.5) < cy0 { ry_up } else { ry_dn };
                let dy = (y as f32 + 0.5 - cy0) / ry;
                for x in x0..=x1 {
                    let dx = (x as f32 + 0.5 - cx0) / rx;
                    let d = dx * dx + dy * dy;
                    if d >= 1.0 {
                        continue;
                    }
                    if let Some(i) = self.layer.idx(x, y) {
                        let e = 1.0 - d;
                        let k = (quant(e * e.sqrt(), HALO_LV) * 0.13 * 256.0) as u32;
                        if k > 0 {
                            let bg = mix_fast(self.layer.bg[i].bg, j.c, k);
                            let c = g.cells[i];
                            self.layer.put_cell(g, x, y, Cell::new(c.ch, c.fg, bg));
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

        // parasole i macki
        for (ji, j) in self.jellies.iter().enumerate() {
            let s = (t * j.f + j.ph).sin();
            let contracted = s > 0.25;
            let dome = &DOME[j.big as usize][contracted as usize];
            let w = dome[0].chars().count() as i32;
            let (xc, y0) = (j.x.round() as i32, j.y.round() as i32);
            let left = xc - w / 2;
            let body = color::scale(j.c, 0.88);
            let rim = color::scale(j.c, 0.7);
            for (r, row) in dome.iter().enumerate() {
                let first = row.find(|c: char| c != ' ').unwrap_or(0);
                let last = row.rfind(|c: char| c != ' ').unwrap_or(0);
                for (k, ch) in row.chars().enumerate() {
                    if k < first || k > last {
                        continue;
                    }
                    let (x, y) = (left + k as i32, y0 + r as i32);
                    if ch == ' ' {
                        // wnętrze parasola: delikatnie podświetlone
                        if let Some(i) = self.layer.idx(x, y) {
                            let bg = color::lerp(g.cells[i].bg, j.c, 0.07);
                            self.layer.put_cell(g, x, y, Cell::new(' ', bg, bg));
                        }
                    } else {
                        self.layer.put_over(g, x, y, ch, if r == 2 { rim } else { body });
                    }
                }
            }
            let spread = if contracted { 0.55 } else { 1.0 };
            for (si, &(off, lf)) in TENTACLES[j.big as usize].iter().enumerate() {
                let len = ((j.len as f32 * lf).round() as i32).max(2);
                for r in 0..len {
                    let wv = (t * 1.8 + r as f32 * 0.8 + si as f32 * 1.7 + j.ph + ji as f32).sin();
                    let ch = if r == len - 1 {
                        ':'
                    } else if wv > 0.45 {
                        ')'
                    } else if wv < -0.45 {
                        '('
                    } else {
                        '|'
                    };
                    let sway = (wv * 0.8 * r as f32 / len as f32).round() as i32;
                    let x = (j.x + off * spread).round() as i32 + sway;
                    let c = color::lerp(color::scale(j.c, 0.72), color::scale(j.c, 0.22), r as f32 / len as f32);
                    self.layer.put_over(g, x, y0 + 3 + r, ch, c);
                }
            }
        }
    }
}
