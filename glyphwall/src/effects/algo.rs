//! Tapety: Algorytmy.

#![allow(unused_imports)]

use super::*;
use crate::color;
use crate::grid::{Cell, Grid};
use super::space::{apply_colors, slot_defaults, tint};
use std::f32::consts::{PI, TAU};

/// Kierunki: 0 prawo, 1 dół, 2 lewo, 3 góra.
const DX: [i32; 4] = [1, 0, -1, 0];
const DY: [i32; 4] = [0, 1, 0, -1];

/// Znak ramki łączący boki z maski (bit 0 prawo, 1 dół, 2 lewo, 3 góra).
fn box_char(mask: u8, double: bool) -> char {
    const SINGLE: [char; 16] = [' ', '─', '│', '┌', '─', '─', '┐', '┬', '│', '└', '│', '├', '┘', '┴', '┤', '┼'];
    // rozgałęzień podwójnych nie używamy (rury mają zawsze dwa końce)
    const DOUBLE: [char; 16] = [' ', '═', '║', '╔', '═', '═', '╗', '═', '║', '╚', '║', '║', '╝', '═', '║', '═'];
    let m = mask & 15;
    if double {
        DOUBLE[m as usize]
    } else {
        SINGLE[m as usize]
    }
}

// ===========================================================================
// Gra w życie
// ===========================================================================

/// Kolor żywej komórki wg wieku (młode jasne, stare przygaszone) – domyślnie.
const LIFE_AGE: [u32; 8] = [0x9cf2d2, 0x78dcc4, 0x5cc0c8, 0x4ea2d0, 0x4c84c8, 0x5070b8, 0x5a62a8, 0x5e5698];
/// Wygasające komórki: (znak, kolor domyślny) dla poziomów 1..3 (3 = właśnie umarła).
const LIFE_GHOST: [(char, u32); 3] = [('.', 0x152030), ('·', 0x1c3040), ('•', 0x26445a)];

static LIFE_SLOTS: [ColorSlot; 4] = [
    ColorSlot { id: "bg", name: "Background", default: 0x05070b },
    ColorSlot { id: "young", name: "Live cells – young", default: LIFE_AGE[0] },
    ColorSlot { id: "old", name: "Live cells – old", default: LIFE_AGE[7] },
    ColorSlot { id: "dying", name: "Dying cells", default: LIFE_GHOST[2].1 },
];

#[derive(Default)]
struct Life {
    col: [u32; 4],
    /// Gotowe komórki: żywe wg wieku i wygasające (0 = puste tło).
    alive: Vec<Cell>,
    ghosts: Vec<Cell>,
    w: usize,
    h: usize,
    cur: Vec<u8>,
    nxt: Vec<u8>,
    age: Vec<u8>,
    ghost: Vec<u8>,
    acc: f32,
    hist: [u64; 24],
    hpos: usize,
    stale: u32,
    gens: u32,
    pop_ref: usize,
    pop_same: u32,
}

impl Life {
    const RATE: f32 = 6.0; // pokolenia na sekundę

    fn seed(&mut self, rng: &mut Rng) {
        let dens = rng.range(0.14, 0.22);
        for i in 0..self.cur.len() {
            if self.cur[i] == 1 {
                self.ghost[i] = 3;
            }
            self.cur[i] = rng.chance(dens) as u8;
            self.age[i] = 0;
        }
        self.hist = [0; 24];
        self.stale = 0;
        self.gens = 0;
        self.pop_ref = 0;
        self.pop_same = 0;
    }

    /// Jedno pokolenie (torus). Zwraca (hash stanu, populację).
    fn generation(&mut self) -> (u64, usize) {
        let (w, h) = (self.w, self.h);
        let mut hash = 0u64;
        let mut pop = 0usize;
        for y in 0..h {
            let ym = (if y == 0 { h - 1 } else { y - 1 }) * w;
            let yp = (if y + 1 == h { 0 } else { y + 1 }) * w;
            let r0 = y * w;
            for x in 0..w {
                let xm = if x == 0 { w - 1 } else { x - 1 };
                let xp = if x + 1 == w { 0 } else { x + 1 };
                let c = &self.cur;
                let n = c[ym + xm] + c[ym + x] + c[ym + xp] + c[r0 + xm] + c[r0 + xp] + c[yp + xm] + c[yp + x] + c[yp + xp];
                let i = r0 + x;
                let alive = c[i] == 1;
                let next = n == 3 || (alive && n == 2);
                self.nxt[i] = next as u8;
                if next {
                    self.age[i] = if alive { self.age[i].saturating_add(1) } else { 0 };
                    self.ghost[i] = 0;
                    hash ^= (i as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(17);
                    pop += 1;
                } else if alive {
                    self.ghost[i] = 3;
                } else {
                    self.ghost[i] = self.ghost[i].saturating_sub(1);
                }
            }
        }
        std::mem::swap(&mut self.cur, &mut self.nxt);
        (hash ^ pop as u64, pop)
    }

    fn render(&self, g: &mut Grid) {
        for i in 0..self.cur.len() {
            g.cells[i] = if self.cur[i] == 1 {
                let a = self.age[i] as u32;
                // przedziały wieku: 0, 1, 2–3, 4–7, 8–15, 16–31, 32–63, 64+
                let k = (32 - a.leading_zeros()).min(7) as usize;
                self.alive[k]
            } else {
                self.ghosts[self.ghost[i] as usize]
            };
        }
    }
}

impl Effect for Life {
    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        self.w = g.cols;
        self.h = g.rows;
        let n = g.cols * g.rows;
        self.cur = vec![0; n];
        self.nxt = vec![0; n];
        self.age = vec![0; n];
        self.ghost = vec![0; n];
        self.acc = 0.0;
        self.hpos = 0;
        // kolory: wiek = przejście od „młodych” do „starych”
        let [bg, young, old, dying] = self.col;
        let d = slot_defaults(&LIFE_SLOTS);
        self.alive = LIFE_AGE
            .iter()
            .enumerate()
            .map(|(k, &c)| Cell::new('●', color::lerp(tint(c, d[1], young), tint(c, d[2], old), k as f32 / 7.0), bg))
            .collect();
        self.ghosts = std::iter::once(Cell::new(' ', bg, bg)).chain(LIFE_GHOST.iter().map(|&(ch, c)| Cell::new(ch, tint(c, d[3], dying), bg))).collect();
        self.seed(&mut cx.rng);
        clear(g, bg);
        self.render(g);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        self.acc += cx.dt * Self::RATE;
        let mut ran = false;
        let mut k = 0;
        while self.acc >= 1.0 && k < 3 {
            self.acc -= 1.0;
            k += 1;
            ran = true;
            let (hash, pop) = self.generation();
            self.gens += 1;
            // powtórzenie stanu z ostatnich pokoleń = układ stoi albo oscyluje
            if self.hist.contains(&hash) {
                self.stale += 1;
            } else {
                self.stale = 0;
            }
            self.hist[self.hpos] = hash;
            self.hpos = (self.hpos + 1) % self.hist.len();
            // populacja prawie stała przez 30 s = zostały tylko szybowce i martwe kształty
            if pop.abs_diff(self.pop_ref) > (self.pop_ref / 40).max(3) {
                self.pop_ref = pop;
                self.pop_same = 0;
            } else {
                self.pop_same += 1;
            }
            let cells = self.w * self.h;
            if self.stale > 30 || pop * 70 < cells || self.pop_same > 180 || self.gens > 2400 {
                self.seed(&mut cx.rng);
            }
        }
        if self.acc > 1.0 {
            self.acc = 0.0; // nie nadrabiaj zaległości po długiej przerwie
        }
        if ran {
            self.render(g);
        }
    }

    fn colors(&self) -> &'static [ColorSlot] {
        &LIFE_SLOTS
    }

    fn set_colors(&mut self, colors: &[u32]) {
        apply_colors(&mut self.col, &LIFE_SLOTS, colors);
    }
}

pub fn life() -> Box<dyn Effect> {
    Box::new(Life { col: slot_defaults(&LIFE_SLOTS), ..Default::default() })
}

// ===========================================================================
// Reguła 30 (i 90 / 110)
// ===========================================================================

const R30_RULES: [u8; 3] = [30, 90, 110];
const R30_HUES: usize = 21; // kroki odcienia między barwą 1 a 2
const R30_LV: usize = 16; // poziomy jasności (wiek wiersza)

static R30_SLOTS: [ColorSlot; 3] = [
    ColorSlot { id: "bg", name: "Background", default: 0x050609 },
    ColorSlot { id: "hue_a", name: "Pattern – hue 1", default: 0x73e6dc },
    ColorSlot { id: "hue_b", name: "Pattern – hue 2", default: 0x8f73e6 },
];

#[derive(Default)]
struct Rule30 {
    col: [u32; 3],
    /// Kolory: [krok odcienia][poziom jasności].
    pal: Vec<u32>,
    w: usize,
    rows: usize,
    cap: usize,
    ring: Vec<u8>,
    gen_of: Vec<u32>,
    n: usize,
    acc: f32,
    rule: u8,
    rule_i: usize,
    left: usize,
    gap: u32,
    gen: u32,
}

impl Rule30 {
    const RATE: f32 = 3.5; // wiersze automatu na sekundę

    fn row(&self, a: usize) -> &[u8] {
        let s = (a % self.cap) * self.w;
        &self.ring[s..s + self.w]
    }

    /// Wiersz startowy dla bieżącej reguły.
    fn seed_row(&mut self, rng: &mut Rng) {
        let s = (self.n % self.cap) * self.w;
        let w = self.w;
        let row = &mut self.ring[s..s + w];
        row.iter_mut().for_each(|c| *c = 0);
        match self.rule {
            110 => row.iter_mut().for_each(|c| *c = rng.chance(0.5) as u8),
            _ => row[w / 2] = 1,
        }
        self.gen_of[self.n % self.cap] = self.gen;
        self.n += 1;
    }

    fn next_row(&mut self, rng: &mut Rng) {
        self.gen = self.gen.wrapping_add(1);
        if self.gap > 0 {
            // przerwa między epokami: puste wiersze, potem nowa reguła
            self.gap -= 1;
            let s = (self.n % self.cap) * self.w;
            self.ring[s..s + self.w].iter_mut().for_each(|c| *c = 0);
            self.gen_of[self.n % self.cap] = self.gen;
            self.n += 1;
            if self.gap == 0 {
                self.seed_row(rng);
            }
            return;
        }
        if self.left == 0 {
            self.rule_i = (self.rule_i + 1) % R30_RULES.len();
            self.rule = R30_RULES[self.rule_i];
            self.left = self.cap * 2;
            self.gap = 5;
            self.next_row(rng);
            return;
        }
        self.left -= 1;
        let w = self.w;
        let prev = ((self.n - 1) % self.cap) * w;
        let cur = (self.n % self.cap) * w;
        for x in 0..w {
            let l = self.ring[prev + if x == 0 { w - 1 } else { x - 1 }];
            let c = self.ring[prev + x];
            let r = self.ring[prev + if x + 1 == w { 0 } else { x + 1 }];
            self.ring[cur + x] = (self.rule >> (l << 2 | c << 1 | r)) & 1;
        }
        self.gen_of[self.n % self.cap] = self.gen;
        self.n += 1;
    }

    /// Kolor wiersza: odcień zależny od pokolenia, jasność od wieku (pozycji).
    fn color(&self, gen: u32, r: usize) -> u32 {
        let hi = ((0.5 + 0.5 * (gen as f32 * 0.008).sin()) * (R30_HUES - 1) as f32).round() as usize;
        let f = (r + 1) as f32 / self.rows as f32;
        let vi = ((0.22 + 0.68 * f.powf(1.3)) * (R30_LV - 1) as f32).round() as usize;
        self.pal[hi.min(R30_HUES - 1) * R30_LV + vi.min(R30_LV - 1)]
    }

    /// Rysuje wiersze znakowe od `from` do końca: każdy znak = 2 wiersze automatu (▀ ▄ █).
    fn render(&self, g: &mut Grid, from: usize) {
        if self.n == 0 {
            return;
        }
        let bg = self.col[0];
        let last_pair = (self.n - 1) / 2;
        for r in from..self.rows {
            let back = self.rows - 1 - r;
            let row_cells = &mut g.cells[r * self.w..(r + 1) * self.w];
            if back > last_pair || (last_pair - back) * 2 + self.cap < self.n + 1 {
                row_cells.iter_mut().for_each(|c| *c = Cell::new(' ', bg, bg));
                continue;
            }
            let top = (last_pair - back) * 2;
            let bot = top + 1;
            let has_bot = bot < self.n;
            let fg = self.color(self.gen_of[top % self.cap], r);
            let (tr, br) = (self.row(top), if has_bot { Some(self.row(bot)) } else { None });
            for x in 0..self.w {
                let t = tr[x] == 1;
                let b = br.map(|b| b[x] == 1).unwrap_or(false);
                let ch = match (t, b) {
                    (true, true) => '█',
                    (true, false) => '▀',
                    (false, true) => '▄',
                    _ => ' ',
                };
                row_cells[x] = Cell::new(ch, fg, bg);
            }
        }
    }
}

impl Effect for Rule30 {
    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        self.w = g.cols;
        self.rows = g.rows;
        self.cap = g.rows * 2 + 4;
        self.ring = vec![0; self.cap * self.w];
        self.gen_of = vec![0; self.cap];
        self.n = 0;
        self.acc = 0.0;
        self.rule_i = 0;
        self.rule = R30_RULES[0];
        self.left = self.cap * 2;
        self.gap = 0;
        self.gen = 0;
        // paleta: odcień od barwy 1 do 2 (wg pokolenia), jasność wg wieku wiersza
        let [bg, a, b] = self.col;
        let d = slot_defaults(&R30_SLOTS);
        self.pal.clear();
        for hi in 0..R30_HUES {
            let f = hi as f32 / (R30_HUES - 1) as f32;
            for vi in 0..R30_LV {
                let c = color::hsv(175.0 + 80.0 * f, 0.5, vi as f32 / (R30_LV - 1) as f32);
                self.pal.push(color::lerp(tint(c, d[1], a), tint(c, d[2], b), f));
            }
        }
        clear(g, bg);
        self.seed_row(&mut cx.rng);
        self.render(g, 0);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        self.acc += cx.dt * Self::RATE;
        let mut scrolled = false;
        let mut any = false;
        let mut k = 0;
        while self.acc >= 1.0 && k < 4 {
            self.acc -= 1.0;
            k += 1;
            self.next_row(&mut cx.rng);
            any = true;
            // nowa para wierszy = przewinięcie ekranu o jeden wiersz znaków
            if self.n % 2 == 1 {
                scrolled = true;
            }
        }
        if self.acc > 1.0 {
            self.acc = 0.0;
        }
        if scrolled {
            self.render(g, 0);
        } else if any {
            self.render(g, self.rows.saturating_sub(1));
        }
    }

    fn colors(&self) -> &'static [ColorSlot] {
        &R30_SLOTS
    }

    fn set_colors(&mut self, colors: &[u32]) {
        apply_colors(&mut self.col, &R30_SLOTS, colors);
    }
}

pub fn rule30() -> Box<dyn Effect> {
    Box::new(Rule30 { col: slot_defaults(&R30_SLOTS), ..Default::default() })
}

// ===========================================================================
// Labirynt
// ===========================================================================

const MZ_UNSEEN: u32 = u32::MAX;
const MZ_BFS_LV: usize = 11; // poziomy koloru odległości (0..=MZ_BFS_LV)

static MAZE_SLOTS: [ColorSlot; 5] = [
    ColorSlot { id: "bg", name: "Background", default: 0x05070c },
    ColorSlot { id: "walls", name: "Walls", default: 0x42587a },
    ColorSlot { id: "head", name: "Generator head", default: 0x9ee6ff },
    ColorSlot { id: "search", name: "Search", default: 0x1f5a58 },
    ColorSlot { id: "path", name: "Solution path", default: 0xe0a848 },
];

#[derive(Default)]
struct Maze {
    col: [u32; 5],
    // kolory wyliczone w `init`
    c_bg: u32,
    c_wall: u32,
    c_dim: u32,
    c_head: u32,
    c_stack: u32,
    c_path: u32,
    c_bfs: [u32; MZ_BFS_LV + 1],
    mw: usize,
    mh: usize,
    ox: i32,
    oy: i32,
    wr: Vec<bool>,
    wb: Vec<bool>,
    vis: Vec<bool>,
    stack: Vec<u32>,
    dist: Vec<u32>,
    par: Vec<u32>,
    queue: Vec<u32>,
    qh: usize,
    path: Vec<u32>,
    pi: usize,
    phase: u8, // 0 odsłanianie, 1 generowanie, 2 BFS, 3 ścieżka, 4 pauza
    acc: f32,
    timer: f32,
    wipe: usize,
}

impl Maze {
    #[inline]
    fn hwall(&self, i: usize, j: usize) -> bool {
        if j == 0 {
            i != 0 // wejście w lewym górnym rogu
        } else if j == self.mh {
            i != self.mw - 1 // wyjście w prawym dolnym rogu
        } else {
            self.wb[(j - 1) * self.mw + i]
        }
    }

    #[inline]
    fn vwall(&self, i: usize, j: usize) -> bool {
        i == 0 || i == self.mw || self.wr[j * self.mw + i - 1]
    }

    #[inline]
    fn seen(&self, i: isize, j: isize) -> bool {
        i >= 0 && j >= 0 && (i as usize) < self.mw && (j as usize) < self.mh && self.vis[j as usize * self.mw + i as usize]
    }

    fn draw_junction(&self, g: &mut Grid, i: usize, j: usize) {
        let mut m = 0u8;
        if i < self.mw && self.hwall(i, j) {
            m |= 1;
        }
        if j < self.mh && self.vwall(i, j) {
            m |= 2;
        }
        if i > 0 && self.hwall(i - 1, j) {
            m |= 4;
        }
        if j > 0 && self.vwall(i, j - 1) {
            m |= 8;
        }
        // samotne końcówki rysujemy pełną kreską
        let m = match m {
            1 | 4 => 5,
            2 | 8 => 10,
            _ => m,
        };
        let (ii, jj) = (i as isize, j as isize);
        let lit = self.seen(ii - 1, jj - 1) || self.seen(ii, jj - 1) || self.seen(ii - 1, jj) || self.seen(ii, jj);
        let c = if lit { self.c_wall } else { self.c_dim };
        g.set(self.ox + 4 * i as i32, self.oy + 2 * j as i32, Cell::new(box_char(m, false), c, self.c_bg));
    }

    fn draw_hseg(&self, g: &mut Grid, i: usize, j: usize) {
        let lit = self.seen(i as isize, j as isize - 1) || self.seen(i as isize, j as isize);
        let ch = if self.hwall(i, j) { '─' } else { ' ' };
        let cell = Cell::new(ch, if lit { self.c_wall } else { self.c_dim }, self.c_bg);
        for k in 1..4 {
            g.set(self.ox + 4 * i as i32 + k, self.oy + 2 * j as i32, cell);
        }
    }

    fn draw_vseg(&self, g: &mut Grid, i: usize, j: usize) {
        let lit = self.seen(i as isize - 1, j as isize) || self.seen(i as isize, j as isize);
        let ch = if self.vwall(i, j) { '│' } else { ' ' };
        g.set(self.ox + 4 * i as i32, self.oy + 2 * j as i32 + 1, Cell::new(ch, if lit { self.c_wall } else { self.c_dim }, self.c_bg));
    }

    /// Środek komórki labiryntu.
    fn draw_center(&self, g: &mut Grid, c: usize, ch: char, col: u32) {
        let (i, j) = ((c % self.mw) as i32, (c / self.mw) as i32);
        g.set(self.ox + 4 * i + 2, self.oy + 2 * j + 1, Cell::new(ch, col, self.c_bg));
    }

    /// Przerysowuje ściany wokół komórki.
    fn refresh(&self, g: &mut Grid, c: usize) {
        let (i, j) = (c % self.mw, c / self.mw);
        self.draw_hseg(g, i, j);
        self.draw_hseg(g, i, j + 1);
        self.draw_vseg(g, i, j);
        self.draw_vseg(g, i + 1, j);
        for (a, b) in [(i, j), (i + 1, j), (i, j + 1), (i + 1, j + 1)] {
            self.draw_junction(g, a, b);
        }
    }

    /// Wiersz znaków `y` od nowa ze stanu (do odsłaniania nowego labiryntu).
    fn draw_row(&self, g: &mut Grid, y: usize) {
        for x in 0..g.cols {
            g.set(x as i32, y as i32, Cell::new(' ', self.c_bg, self.c_bg));
        }
        let ry = y as i32 - self.oy;
        if ry < 0 || ry > 2 * self.mh as i32 {
            return;
        }
        let j = (ry / 2) as usize;
        if ry % 2 == 0 {
            for i in 0..=self.mw {
                self.draw_junction(g, i, j);
            }
            for i in 0..self.mw {
                self.draw_hseg(g, i, j);
            }
        } else {
            for i in 0..=self.mw {
                self.draw_vseg(g, i, j);
            }
        }
    }

    fn reset(&mut self) {
        self.wr.iter_mut().for_each(|w| *w = true);
        self.wb.iter_mut().for_each(|w| *w = true);
        self.vis.iter_mut().for_each(|v| *v = false);
        self.dist.iter_mut().for_each(|d| *d = MZ_UNSEEN);
        self.stack.clear();
        self.queue.clear();
        self.path.clear();
        self.qh = 0;
        self.pi = 0;
        self.phase = 0;
        self.wipe = 0;
        self.acc = 0.0;
        self.timer = 0.0;
    }

    /// Usuwa ścianę między sąsiednimi komórkami a i b.
    fn open(&mut self, a: usize, b: usize) {
        let (lo, hi) = (a.min(b), a.max(b));
        if hi == lo + 1 {
            self.wr[lo] = false;
        } else {
            self.wb[lo] = false;
        }
    }

    /// Czy z komórki c można przejść w kierunku d.
    fn passable(&self, c: usize, d: usize) -> Option<usize> {
        let (i, j) = ((c % self.mw) as i32 + DX[d], (c / self.mw) as i32 + DY[d]);
        if i < 0 || j < 0 || i >= self.mw as i32 || j >= self.mh as i32 {
            return None;
        }
        let n = j as usize * self.mw + i as usize;
        let wall = match d {
            0 => self.wr[c],
            1 => self.wb[c],
            2 => self.wr[n],
            _ => self.wb[n],
        };
        (!wall).then_some(n)
    }

    /// Krok algorytmu z nawrotami (recursive backtracker).
    fn gen_step(&mut self, g: &mut Grid, rng: &mut Rng) {
        let Some(&top) = self.stack.last() else {
            self.phase = 2;
            self.dist[0] = 0;
            self.queue.push(0);
            return;
        };
        let top = top as usize;
        let (i, j) = ((top % self.mw) as i32, (top / self.mw) as i32);
        let mut cand = [0usize; 4];
        let mut n = 0;
        for d in 0..4 {
            let (a, b) = (i + DX[d], j + DY[d]);
            if a >= 0 && b >= 0 && a < self.mw as i32 && b < self.mh as i32 {
                let c = b as usize * self.mw + a as usize;
                if !self.vis[c] {
                    cand[n] = c;
                    n += 1;
                }
            }
        }
        if n == 0 {
            self.stack.pop();
            self.draw_center(g, top, ' ', self.c_bg);
            if let Some(&nt) = self.stack.last() {
                self.draw_center(g, nt as usize, '●', self.c_head);
            }
            return;
        }
        let nxt = cand[rng.below(n)];
        self.open(top, nxt);
        self.vis[nxt] = true;
        self.stack.push(nxt as u32);
        self.refresh(g, top);
        self.refresh(g, nxt);
        self.draw_center(g, top, '·', self.c_stack);
        self.draw_center(g, nxt, '●', self.c_head);
    }

    /// Krok przeszukiwania wszerz od wejścia.
    fn bfs_step(&mut self, g: &mut Grid) {
        if self.qh >= self.queue.len() {
            // ścieżka od wyjścia do wejścia po rodzicach
            let mut c = self.mw * self.mh - 1;
            self.path.clear();
            if self.dist[c] != MZ_UNSEEN {
                while self.path.len() < self.path.capacity() {
                    self.path.push(c as u32);
                    if c == 0 {
                        break;
                    }
                    c = self.par[c] as usize;
                }
                self.path.reverse();
            }
            self.phase = 3;
            self.pi = 0;
            return;
        }
        let u = self.queue[self.qh] as usize;
        self.qh += 1;
        let total = (self.mw + self.mh) as f32 * 1.4;
        let f = (self.dist[u] as f32 / total).min(1.0);
        let col = self.c_bfs[(f * MZ_BFS_LV as f32).round() as usize];
        self.draw_center(g, u, '·', col);
        for d in 0..4 {
            if let Some(v) = self.passable(u, d) {
                if self.dist[v] == MZ_UNSEEN {
                    self.dist[v] = self.dist[u] + 1;
                    self.par[v] = u as u32;
                    self.queue.push(v as u32);
                }
            }
        }
    }

    /// Kierunek z komórki a do sąsiedniej b.
    fn dir_to(&self, a: usize, b: usize) -> usize {
        if b == a + 1 {
            0
        } else if b == a + self.mw {
            1
        } else if b + 1 == a {
            2
        } else {
            3
        }
    }

    /// Rysuje k-tą komórkę ścieżki rozwiązania (linią z ramek).
    fn path_step(&self, g: &mut Grid, k: usize) {
        let c = self.path[k] as usize;
        let din = if k == 0 { 3 } else { self.dir_to(c, self.path[k - 1] as usize) };
        let dout = if k + 1 == self.path.len() { 1 } else { self.dir_to(c, self.path[k + 1] as usize) };
        let m = (1u8 << din) | (1u8 << dout);
        let (i, j) = ((c % self.mw) as i32, (c / self.mw) as i32);
        let (cx, cy) = (self.ox + 4 * i + 2, self.oy + 2 * j + 1);
        let p = |ch| Cell::new(ch, self.c_path, self.c_bg);
        g.set(cx, cy, p(box_char(m, false)));
        for d in [din, dout] {
            match d {
                0 => {
                    g.set(cx + 1, cy, p('─'));
                    g.set(cx + 2, cy, p('─'));
                }
                1 => g.set(cx, cy + 1, p('│')),
                2 => {
                    g.set(cx - 1, cy, p('─'));
                    g.set(cx - 2, cy, p('─'));
                }
                _ => g.set(cx, cy - 1, p('│')),
            }
        }
    }
}

impl Effect for Maze {
    fn init(&mut self, g: &mut Grid, _cx: &mut Ctx) {
        self.mw = g.cols.saturating_sub(1) / 4;
        self.mh = g.rows.saturating_sub(1) / 2;
        let n = self.mw * self.mh;
        self.ox = (g.cols as i32 - (4 * self.mw as i32 + 1)) / 2;
        self.oy = (g.rows as i32 - (2 * self.mh as i32 + 1)) / 2;
        self.wr = vec![true; n];
        self.wb = vec![true; n];
        self.vis = vec![false; n];
        self.dist = vec![MZ_UNSEEN; n];
        self.par = vec![0; n];
        self.stack = Vec::with_capacity(n);
        self.queue = Vec::with_capacity(n);
        self.path = Vec::with_capacity(n);
        let [bg, walls, head, search, path] = self.col;
        let d = slot_defaults(&MAZE_SLOTS);
        (self.c_bg, self.c_wall, self.c_head, self.c_path) = (bg, walls, head, path);
        self.c_dim = tint(0x161d2a, d[1], walls);
        self.c_stack = tint(0x2e6276, d[2], head);
        let far = tint(0x4a3a80, d[3], search);
        for (i, c) in self.c_bfs.iter_mut().enumerate() {
            *c = color::lerp(search, far, i as f32 / MZ_BFS_LV as f32);
        }
        clear(g, self.c_bg);
        self.reset();
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        if self.mw == 0 || self.mh == 0 {
            return;
        }
        let cells = (self.mw * self.mh) as f32;
        match self.phase {
            0 => {
                // odsłanianie nowej siatki od góry
                self.acc += cx.dt * g.rows as f32 / 1.2;
                while self.acc >= 1.0 && self.wipe < g.rows {
                    self.acc -= 1.0;
                    self.draw_row(g, self.wipe);
                    self.wipe += 1;
                }
                if self.wipe >= g.rows {
                    self.phase = 1;
                    self.acc = 0.0;
                    self.vis[0] = true;
                    self.stack.push(0);
                    self.refresh(g, 0);
                    self.draw_center(g, 0, '●', self.c_head);
                }
            }
            1 => {
                // ok. 30 s na wygenerowanie
                self.acc += cx.dt * (cells * 2.0 / 30.0).max(12.0);
                let mut k = 0;
                while self.acc >= 1.0 && self.phase == 1 && k < 2000 {
                    self.acc -= 1.0;
                    k += 1;
                    self.gen_step(g, &mut cx.rng);
                }
            }
            2 => {
                self.acc += cx.dt * (cells / 10.0).max(20.0);
                let mut k = 0;
                while self.acc >= 1.0 && self.phase == 2 && k < 2000 {
                    self.acc -= 1.0;
                    k += 1;
                    self.bfs_step(g);
                }
            }
            3 => {
                let rate = (self.path.len() as f32 / 6.0).max(25.0);
                self.acc += cx.dt * rate;
                while self.acc >= 1.0 && self.pi < self.path.len() {
                    self.acc -= 1.0;
                    self.path_step(g, self.pi);
                    self.pi += 1;
                }
                if self.pi >= self.path.len() {
                    self.phase = 4;
                    self.timer = 6.0;
                }
            }
            _ => {
                self.timer -= cx.dt;
                if self.timer <= 0.0 {
                    self.reset();
                }
            }
        }
    }

    fn colors(&self) -> &'static [ColorSlot] {
        &MAZE_SLOTS
    }

    fn set_colors(&mut self, colors: &[u32]) {
        apply_colors(&mut self.col, &MAZE_SLOTS, colors);
    }
}

pub fn maze() -> Box<dyn Effect> {
    Box::new(Maze { col: slot_defaults(&MAZE_SLOTS), ..Default::default() })
}

// ===========================================================================
// Rury
// ===========================================================================

/// Znacznik zajętej komórki w `occ` (kolor może być czarny).
const PIPE_OCC: u32 = 1 << 24;

static PIPE_SLOTS: [ColorSlot; 6] = [
    ColorSlot { id: "bg", name: "Background", default: 0x05060a },
    ColorSlot { id: "pipe1", name: "Pipes – color 1", default: 0x56b4b4 },
    ColorSlot { id: "pipe2", name: "Pipes – color 2", default: 0xd09c52 },
    ColorSlot { id: "pipe3", name: "Pipes – color 3", default: 0xc47490 },
    ColorSlot { id: "pipe4", name: "Pipes – color 4", default: 0x749ad8 },
    ColorSlot { id: "pipe5", name: "Pipes – color 5", default: 0x90bc72 },
];

#[derive(Clone, Copy, Default)]
struct Pipe {
    x: i32,
    y: i32,
    dir: usize,
    from: usize,
    col: u32,
    dbl: bool,
    acc: f32,
    live: bool,
    first: bool,
    wait: f32,
}

#[derive(Default)]
struct Pipes {
    col: [u32; 6],
    /// Kolory rur: 5 ze slotów + 2 pochodne (dla większej różnorodności).
    pal: [u32; 7],
    occ: Vec<u32>,
    filled: usize,
    pipes: [Pipe; 5],
    n: usize,
    fade: i32,
    fade_t: f32,
    fails: u32,
}

impl Pipes {
    const SPEED: f32 = 11.0; // komórki/s w poziomie

    #[inline]
    fn free(&self, g: &Grid, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && x < g.cols as i32 && y < g.rows as i32 && self.occ[y as usize * g.cols + x as usize] == 0
    }

    fn put(&mut self, g: &mut Grid, x: i32, y: i32, ch: char, col: u32) {
        let i = y as usize * g.cols + x as usize;
        if self.occ[i] == 0 {
            self.filled += 1;
        }
        self.occ[i] = col | PIPE_OCC;
        // przyciemnione tło w kolorze rury – rura wygląda na grubszą
        g.cells[i] = Cell::new(ch, col, color::lerp(self.col[0], col, 0.13));
    }

    fn spawn(&mut self, k: usize, g: &mut Grid, rng: &mut Rng) {
        let (w, h) = (g.cols as i32, g.rows as i32);
        for _ in 0..30 {
            // połowa rur startuje od krawędzi, reszta w losowym miejscu
            let (x, y, dir) = if rng.chance(0.5) {
                match rng.below(4) {
                    0 => (0, rng.below(h as usize) as i32, 0),
                    1 => (rng.below(w as usize) as i32, 0, 1),
                    2 => (w - 1, rng.below(h as usize) as i32, 2),
                    _ => (rng.below(w as usize) as i32, h - 1, 3),
                }
            } else {
                (rng.below(w as usize) as i32, rng.below(h as usize) as i32, rng.below(4))
            };
            if !self.free(g, x, y) || !self.free(g, x + DX[dir], y + DY[dir]) {
                continue;
            }
            let col = self.pal[rng.below(self.pal.len())];
            let p = Pipe { x, y, dir, from: (dir + 2) % 4, col, dbl: rng.chance(0.7), acc: 0.0, live: true, first: true, wait: 0.0 };
            self.put(g, x, y, '●', color::lerp(col, 0xffffff, 0.15));
            self.pipes[k] = p;
            self.fails = 0;
            return;
        }
        self.fails += 1;
        self.pipes[k].live = false;
        self.pipes[k].wait = 0.5;
    }

    /// Jeden krok rury k.
    fn advance(&mut self, k: usize, g: &mut Grid, rng: &mut Rng) {
        let mut p = self.pipes[k];
        let (l, r) = ((p.dir + 3) % 4, (p.dir + 1) % 4);
        let mut opts = [p.dir, l, r];
        if rng.chance(0.13) {
            // losowy zakręt
            opts = if rng.chance(0.5) { [l, r, p.dir] } else { [r, l, p.dir] };
        } else if rng.chance(0.5) {
            opts.swap(1, 2);
        }
        let Some(nd) = opts.into_iter().find(|&d| self.free(g, p.x + DX[d], p.y + DY[d])) else {
            // ślepy zaułek – zakończ kulą
            self.put(g, p.x, p.y, '●', p.col);
            p.live = false;
            p.wait = rng.range(0.3, 1.2);
            self.pipes[k] = p;
            return;
        };
        if !p.first {
            let turn = nd != p.dir;
            // na niektórych zakrętach kulisty łącznik
            let ch = if turn && rng.chance(0.2) { '●' } else { box_char((1 << p.from) | (1 << nd), p.dbl) };
            self.put(g, p.x, p.y, ch, p.col);
        } else {
            let c = p.col;
            self.put(g, p.x, p.y, '●', c);
        }
        p.first = false;
        p.x += DX[nd];
        p.y += DY[nd];
        p.from = (nd + 2) % 4;
        p.dir = nd;
        // głowa – jaśniejsza
        let head = color::lerp(p.col, 0xffffff, 0.35);
        self.put(g, p.x, p.y, box_char((1 << p.from) | (1 << nd), p.dbl), head);
        self.occ[p.y as usize * g.cols + p.x as usize] = p.col | PIPE_OCC;
        self.pipes[k] = p;
    }

    fn restart(&mut self, g: &mut Grid, rng: &mut Rng) {
        clear(g, self.col[0]);
        self.occ.iter_mut().for_each(|c| *c = 0);
        self.filled = 0;
        self.fade = -1;
        self.fails = 0;
        for k in 0..self.n {
            self.pipes[k].live = false;
            self.pipes[k].wait = rng.range(0.0, 1.5);
        }
    }
}

impl Effect for Pipes {
    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let d = slot_defaults(&PIPE_SLOTS);
        let c = self.col;
        self.pal = [c[1], c[2], c[3], c[4], c[5], tint(0xa68cd2, d[4], c[4]), tint(0xd2be62, d[2], c[2])];
        self.occ = vec![0; g.cols * g.rows];
        self.n = if g.cols * g.rows > 3000 { 4 } else { 2 };
        self.restart(g, &mut cx.rng);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let cells = g.cols * g.rows;
        if self.fade >= 0 {
            // wygaszanie zapełnionego ekranu w kilku krokach
            self.fade_t -= cx.dt;
            if self.fade_t <= 0.0 {
                self.fade += 1;
                self.fade_t = 0.3;
                if self.fade >= 6 {
                    self.restart(g, &mut cx.rng);
                    return;
                }
                let f = 1.0 - self.fade as f32 / 6.0;
                for i in 0..cells {
                    if self.occ[i] != 0 {
                        let c = color::scale(self.occ[i] & 0xFFFFFF, f);
                        g.cells[i].fg = c;
                        g.cells[i].bg = color::lerp(self.col[0], c, 0.13);
                    }
                }
            }
            return;
        }
        for k in 0..self.n {
            if !self.pipes[k].live {
                self.pipes[k].wait -= cx.dt;
                if self.pipes[k].wait <= 0.0 {
                    self.spawn(k, g, &mut cx.rng);
                }
                continue;
            }
            self.pipes[k].acc += cx.dt * Self::SPEED;
            let mut guard = 0;
            loop {
                let p = self.pipes[k];
                // ruch w pionie kosztuje więcej (komórka jest wyższa niż szersza)
                let cost = if p.dir % 2 == 1 { ASPECT } else { 1.0 };
                if !p.live || p.acc < cost || guard > 50 {
                    break;
                }
                self.pipes[k].acc -= cost;
                guard += 1;
                self.advance(k, g, &mut cx.rng);
            }
        }
        if self.filled * 100 > cells * 55 || self.fails > 20 {
            self.fade = 0;
            self.fade_t = 0.8;
        }
    }

    fn colors(&self) -> &'static [ColorSlot] {
        &PIPE_SLOTS
    }

    fn set_colors(&mut self, colors: &[u32]) {
        apply_colors(&mut self.col, &PIPE_SLOTS, colors);
    }
}

pub fn pipes() -> Box<dyn Effect> {
    Box::new(Pipes { col: slot_defaults(&PIPE_SLOTS), ..Default::default() })
}

// ===========================================================================
// Pnącza
// ===========================================================================

const VN_STEM: [u32; 4] = [0x5c8a3c, 0x678f42, 0x739848, 0x7ea252];
const VN_LEAF: [u32; 5] = [0x2e7a40, 0x3c8e46, 0x4fa04a, 0x68b052, 0x84bc5e];
const VN_LEAF_CH: [char; 4] = ['&', '*', '%', '&'];
const VN_FLOWER: [u32; 5] = [0xe07a9a, 0xe8c060, 0xb08ae0, 0xf0a070, 0xf0e0f0];
const VN_AUTUMN: [u32; 5] = [0xb8742a, 0xc89a3a, 0x9a4a22, 0x8a6a2a, 0xa85a30];
/// Zwiędła łodyga i kwiat (pochodne koloru jesieni).
const VN_WITHER: [u32; 2] = [0x6a4a2c, 0x7a5a4a];

static VINE_SLOTS: [ColorSlot; 5] = [
    ColorSlot { id: "bg", name: "Background", default: 0x050806 },
    ColorSlot { id: "stems", name: "Stems", default: VN_STEM[1] },
    ColorSlot { id: "leaves", name: "Leaves", default: VN_LEAF[2] },
    ColorSlot { id: "flowers", name: "Flowers", default: VN_FLOWER[0] },
    ColorSlot { id: "autumn", name: "Wilting (autumn)", default: VN_AUTUMN[0] },
];

const K_EMPTY: u8 = 0;
const K_STEM: u8 = 1;
const K_LEAF: u8 = 2;
const K_FLOWER: u8 = 3;

#[derive(Clone, Copy, Default)]
struct Tip {
    x: f32,
    y: f32,
    a: f32,
    base: f32,
    seed: f32,
    curv: f32,
    len: f32,
    max: f32,
    tgt: f32,
    depth: u8,
    live: bool,
    last: i32,
    leaf_in: f32,
}

#[derive(Default)]
struct Vines {
    col: [u32; 5],
    // kolory wyliczone w `init`
    stem: [u32; 4],
    leaf: [u32; 5],
    flower: [u32; 5],
    autumn: [u32; 5],
    wither: [u32; 2],
    kind: Vec<u8>,
    order: Vec<u32>,
    tips: [Tip; 32],
    phase: u8, // 0 wzrost, 1 więdnięcie, 2 opadanie, 3 odpoczynek
    timer: f32,
    done: usize,
    spawn_t: f32,
    age: f32,
}

impl Vines {
    const SPEED: f32 = 5.0; // jednostki wizualne (szerokości komórki) na sekundę

    fn active(&self) -> usize {
        self.tips.iter().filter(|t| t.live).count()
    }

    fn add_tip(&mut self, t: Tip) -> bool {
        if let Some(s) = self.tips.iter_mut().find(|s| !s.live) {
            *s = t;
            true
        } else {
            false
        }
    }

    /// Nowe pnącze od dołu albo od krawędzi.
    fn spawn_root(&mut self, g: &Grid, rng: &mut Rng) {
        let (w, h) = (g.cols as f32, g.rows as f32);
        let r = rng.f32();
        let (x, y, a, tgt) = if r < 0.6 {
            (rng.range(0.0, w), h - 0.5, -PI / 2.0 + rng.range(-0.3, 0.3), -PI / 2.0)
        } else if r < 0.78 {
            (0.3, rng.range(h * 0.4, h), rng.range(-1.1, -0.5), -PI / 2.0)
        } else if r < 0.96 {
            (w - 0.3, rng.range(h * 0.4, h), -PI + rng.range(0.5, 1.1), -PI / 2.0)
        } else {
            // zwisające z góry
            (rng.range(0.0, w), 0.3, PI / 2.0 + rng.range(-0.3, 0.3), PI / 2.0)
        };
        let max = rng.range(0.6, 1.2) * (h * ASPECT).max(w * 0.3);
        let seed = rng.range(0.0, 1000.0);
        self.add_tip(Tip { x, y, a, base: a, seed, curv: 0.0, len: 0.0, max, tgt, depth: 0, live: true, last: -1, leaf_in: rng.range(1.0, 3.0) });
    }

    fn set(&mut self, g: &mut Grid, idx: usize, kind: u8, ch: char, col: u32) {
        if self.kind[idx] == K_EMPTY && self.order.len() < self.order.capacity() {
            self.order.push(idx as u32);
        }
        self.kind[idx] = kind;
        g.cells[idx] = Cell::new(ch, col, self.col[0]);
    }

    /// Znak łodygi dla kierunku (kąt wizualny, y w dół).
    fn stem_char(a: f32, curv: f32) -> char {
        let d = a.to_degrees().rem_euclid(180.0);
        if !(30.0..150.0).contains(&d) {
            '~'
        } else if d < 70.0 {
            '\\'
        } else if d < 110.0 {
            // lekko wygięta łodyga
            // (łuk wygięty w stronę przeciwną do skrętu)
            if curv > 0.12 {
                '('
            } else if curv < -0.12 {
                ')'
            } else {
                '|'
            }
        } else {
            '/'
        }
    }

    fn grow(&mut self, k: usize, g: &mut Grid, rng: &mut Rng, dt: f32) {
        let (w, h) = (g.cols as i32, g.rows as i32);
        let mut t = self.tips[k];
        let mut dist = Self::SPEED * dt * if t.depth == 0 { 1.0 } else { 0.85 };
        while dist > 0.0 && t.live {
            let ds = dist.min(0.4);
            dist -= ds;
            // kierunek bazowy powoli dąży ku światłu, a wokół niego
            // łodyga łagodnie się wije (szum wzdłuż długości)
            let mut diff = t.tgt - t.base;
            while diff > PI {
                diff -= TAU;
            }
            while diff < -PI {
                diff += TAU;
            }
            t.base += diff * 0.06 * ds;
            let na = t.base + 1.5 * (noise2(t.len * 0.09 + t.seed, t.seed * 0.37, 61) - 0.5);
            t.curv = ((na - t.a) / ds).clamp(-0.5, 0.5);
            t.a = na;
            t.x += t.a.cos() * ds;
            t.y += t.a.sin() * ds / ASPECT;
            t.len += ds;
            let (ix, iy) = (t.x.floor() as i32, t.y.floor() as i32);
            if ix < 0 || iy < 0 || ix >= w || iy >= h || t.len > t.max {
                if t.len > t.max && rng.chance(0.5) && t.last >= 0 {
                    let c = rng.pick(&self.flower);
                    self.set(g, t.last as usize, K_FLOWER, if rng.chance(0.7) { '@' } else { '✦' }, c);
                }
                t.live = false;
                break;
            }
            let idx = iy * w + ix;
            if idx == t.last {
                continue;
            }
            let idx_u = idx as usize;
            if self.kind[idx_u] == K_STEM {
                // trafienie w inną łodygę – czasem koniec, zwykle przejście pod nią
                if rng.chance(0.25) {
                    t.live = false;
                    break;
                }
                t.last = idx;
                continue;
            }
            t.last = idx;
            let col = self.stem[(t.depth as usize).min(VN_STEM.len() - 1)];
            self.set(g, idx_u, K_STEM, Self::stem_char(t.a, t.curv), col);
            // liście po bokach
            t.leaf_in -= 1.0;
            if t.leaf_in <= 0.0 {
                t.leaf_in = rng.range(0.8, 2.4);
                let first = if rng.chance(0.5) { 1.0 } else { -1.0 };
                // czasem liście po obu stronach
                let both = rng.chance(0.3);
                for side in [first, -first] {
                    let (px, py) = (-t.a.sin() * side, t.a.cos() * side);
                    let lx = ix + if px > 0.35 { 1 } else if px < -0.35 { -1 } else { 0 };
                    let ly = iy + if py > 0.6 { 1 } else if py < -0.6 { -1 } else { 0 };
                    if (lx != ix || ly != iy) && lx >= 0 && ly >= 0 && lx < w && ly < h {
                        let li = (ly * w + lx) as usize;
                        if self.kind[li] == K_EMPTY {
                            if rng.chance(0.05) {
                                let c = rng.pick(&self.flower);
                                self.set(g, li, K_FLOWER, if rng.chance(0.6) { '@' } else { '°' }, c);
                            } else {
                                let c = rng.pick(&self.leaf);
                                self.set(g, li, K_LEAF, rng.pick(&VN_LEAF_CH), c);
                            }
                        }
                    }
                    if !both {
                        break;
                    }
                }
            }
            // rozgałęzienie
            if t.depth < 4 && rng.chance(0.045 / (1.0 + t.depth as f32 * 0.5)) {
                let side = if rng.chance(0.5) { 1.0 } else { -1.0 };
                let a = t.a + side * rng.range(0.5, 1.0);
                let child = Tip {
                    a,
                    base: a,
                    seed: rng.range(0.0, 1000.0),
                    curv: 0.0,
                    len: 0.0,
                    max: rng.range(6.0, 24.0),
                    depth: t.depth + 1,
                    leaf_in: rng.range(0.5, 2.0),
                    ..t
                };
                self.add_tip(child);
            }
        }
        self.tips[k] = t;
    }
}

impl Effect for Vines {
    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let n = g.cols * g.rows;
        self.kind = vec![K_EMPTY; n];
        self.order = Vec::with_capacity(n);
        self.tips = [Tip::default(); 32];
        self.phase = 0;
        self.timer = 0.0;
        self.age = 0.0;
        self.spawn_t = 0.0;
        let d = slot_defaults(&VINE_SLOTS);
        let [bg, stem, leaf, flower, autumn] = self.col;
        self.stem = VN_STEM.map(|c| tint(c, d[1], stem));
        self.leaf = VN_LEAF.map(|c| tint(c, d[2], leaf));
        self.flower = VN_FLOWER.map(|c| tint(c, d[3], flower));
        self.autumn = VN_AUTUMN.map(|c| tint(c, d[4], autumn));
        self.wither = VN_WITHER.map(|c| tint(c, d[4], autumn));
        clear(g, bg);
        for _ in 0..3 {
            self.spawn_root(g, &mut cx.rng);
        }
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let cells = self.kind.len();
        match self.phase {
            0 => {
                self.age += cx.dt;
                self.spawn_t -= cx.dt;
                if self.spawn_t <= 0.0 {
                    self.spawn_t = cx.rng.range(0.8, 2.5);
                    if self.active() < 7 {
                        self.spawn_root(g, &mut cx.rng);
                    }
                }
                for k in 0..self.tips.len() {
                    if self.tips[k].live {
                        self.grow(k, g, &mut cx.rng, cx.dt);
                    }
                }
                if self.order.len() * 100 > cells * 27 || self.age > 160.0 {
                    // przetasuj kolejność, w jakiej liście więdną i opadają
                    for i in (1..self.order.len()).rev() {
                        let j = cx.rng.below(i + 1);
                        self.order.swap(i, j);
                    }
                    self.tips.iter_mut().for_each(|t| t.live = false);
                    self.phase = 1;
                    self.done = 0;
                    self.timer = 0.0;
                }
            }
            1 | 2 => {
                // więdnięcie (kolory jesieni), potem opadanie – po kilka sekund
                let dur = if self.phase == 1 { 6.0 } else { 7.0 };
                self.timer += cx.dt;
                let n = self.order.len();
                let target = ((self.timer / dur).min(1.0) * n as f32) as usize;
                while self.done < target {
                    let i = self.order[self.done] as usize;
                    self.done += 1;
                    if self.phase == 1 {
                        let c = match self.kind[i] {
                            K_STEM => self.wither[0],
                            K_FLOWER => self.wither[1],
                            _ => self.autumn[(hash2(i as i32, 3) as usize) % VN_AUTUMN.len()],
                        };
                        g.cells[i].fg = c;
                    } else {
                        g.cells[i] = Cell::new(' ', self.col[0], self.col[0]);
                        self.kind[i] = K_EMPTY;
                    }
                }
                if self.timer >= dur {
                    self.phase += 1;
                    self.done = 0;
                    self.timer = 0.0;
                }
            }
            _ => {
                self.timer += cx.dt;
                if self.timer > 2.0 {
                    self.order.clear();
                    self.phase = 0;
                    self.age = 0.0;
                    self.spawn_t = 0.0;
                }
            }
        }
    }

    fn colors(&self) -> &'static [ColorSlot] {
        &VINE_SLOTS
    }

    fn set_colors(&mut self, colors: &[u32]) {
        apply_colors(&mut self.col, &VINE_SLOTS, colors);
    }
}

pub fn vines() -> Box<dyn Effect> {
    Box::new(Vines { col: slot_defaults(&VINE_SLOTS), ..Default::default() })
}
