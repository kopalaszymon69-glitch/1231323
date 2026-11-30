//! Animacja obrazów użytkownika: GIF (klatki przeliczone raz przy wczytaniu)
//! oraz efekty nakładane na obraz/tekst: deszcz Matrix, migotanie, fale.

use super::{Ctx, Effect, Rng};
use crate::color;
use crate::grid::{Cell, Grid};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Overlay {
    None,
    Rain,
    Flicker,
    Waves,
}

/// (id w ustawieniach, nazwa w menu)
pub const OVERLAYS: &[(&str, &str)] =
    &[("none", "Brak (0% CPU)"), ("rain", "Deszcz znaków (Matrix)"), ("flicker", "Delikatne migotanie"), ("waves", "Powolne fale")];

impl Overlay {
    pub fn from_id(s: &str) -> Overlay {
        match s {
            "rain" => Overlay::Rain,
            "flicker" => Overlay::Flicker,
            "waves" => Overlay::Waves,
            _ => Overlay::None,
        }
    }
}

/// Zmiana jednej komórki między klatkami GIF-a (tło jest wspólne).
#[derive(Clone, Copy)]
pub struct Delta {
    pub idx: u32,
    pub ch: char,
    pub fg: u32,
}

/// Klatki GIF-a: pierwsza w całości, kolejne jako różnice.
/// `deltas[i]` zamienia klatkę i w klatkę i+1 (ostatnia wraca do pierwszej).
pub struct Frames {
    pub first: Grid,
    pub deltas: Vec<Vec<Delta>>,
    pub delays_ms: Vec<u32>,
}

impl Frames {
    pub fn len(&self) -> usize {
        self.delays_ms.len()
    }
}

/// Składa klatki GIF-a jedna po drugiej (bez trzymania wszystkich w pamięci).
pub struct FramesBuilder {
    first: Option<Grid>,
    prev: Option<Grid>,
    deltas: Vec<Vec<Delta>>,
    delays: Vec<u32>,
    total: usize,
    max_cells: usize,
}

impl FramesBuilder {
    /// `max_cells` ogranicza pamięć: po przekroczeniu dalsze klatki są pomijane.
    pub fn new(max_cells: usize) -> FramesBuilder {
        FramesBuilder { first: None, prev: None, deltas: Vec::new(), delays: Vec::new(), total: 0, max_cells }
    }

    /// Dodaje klatkę; zwraca `false`, gdy nie warto dekodować dalszych.
    pub fn push(&mut self, g: Grid, delay_ms: u32) -> bool {
        match &self.prev {
            None => {
                self.first = Some(g.clone());
                self.prev = Some(g);
                self.delays.push(delay_ms);
                true
            }
            Some(prev) => {
                if g.cells.len() != prev.cells.len() {
                    return false;
                }
                let delta = diff(prev, &g);
                self.total += delta.len();
                if self.total > self.max_cells {
                    return false;
                }
                self.deltas.push(delta);
                self.delays.push(delay_ms);
                self.prev = Some(g);
                true
            }
        }
    }

    pub fn finish(mut self) -> Option<Frames> {
        let first = self.first.take()?;
        let prev = self.prev.take()?;
        // Domknięcie pętli: z ostatniej klatki z powrotem do pierwszej.
        self.deltas.push(diff(&prev, &first));
        Some(Frames { first, deltas: self.deltas, delays_ms: self.delays })
    }
}

fn diff(a: &Grid, b: &Grid) -> Vec<Delta> {
    a.cells
        .iter()
        .zip(b.cells.iter())
        .enumerate()
        .filter(|(_, (x, y))| x != y)
        .map(|(i, (_, y))| Delta { idx: i as u32, ch: y.ch, fg: y.fg })
        .collect()
}

struct Drop {
    x: i32,
    y: f32,
    speed: f32,
    len: i32,
}

/// Obraz/GIF/tekst z opcjonalnym efektem nakładanym.
pub struct MediaAnim {
    base: Grid,
    frames: Option<Frames>,
    frame: usize,
    frame_t: f32,
    overlay: Overlay,
    /// Komórki zmienione przez efekt w poprzedniej klatce (do przywrócenia).
    touched: Vec<u32>,
    drops: Vec<Drop>,
    flicker: Vec<(u32, f32, f32)>,
    offsets: Vec<i32>,
    row_dirty: Vec<bool>,
}

const RAIN_CHARS: &[char] = &['0', '1', '7', 'Z', ':', '=', '*', '+', '<', '>', '|', 'ｱ', 'ｶ', 'ﾂ', 'ﾐ', 'ﾘ', 'ﾈ'];

impl MediaAnim {
    pub fn new(base: Grid, frames: Option<Frames>, overlay: Overlay) -> MediaAnim {
        let base = match &frames {
            Some(f) => f.first.clone(),
            None => base,
        };
        MediaAnim {
            base,
            frames,
            frame: 0,
            frame_t: 0.0,
            overlay,
            touched: Vec::new(),
            drops: Vec::new(),
            flicker: Vec::new(),
            offsets: Vec::new(),
            row_dirty: Vec::new(),
        }
    }

    /// Czy obraz w ogóle się zmienia (jeśli nie – program nie budzi się co klatkę).
    pub fn is_static(&self) -> bool {
        self.overlay == Overlay::None && self.frames.as_ref().is_none_or(|f| f.len() < 2)
    }

    fn restore(&mut self, g: &mut Grid) {
        for &i in &self.touched {
            if let (Some(dst), Some(src)) = (g.cells.get_mut(i as usize), self.base.cells.get(i as usize)) {
                *dst = *src;
            }
        }
        self.touched.clear();
    }

    fn advance_gif(&mut self, g: &mut Grid, dt: f32) {
        let Some(f) = &self.frames else { return };
        if f.len() < 2 {
            return;
        }
        self.frame_t += dt * 1000.0;
        let mut guard = 0;
        while self.frame_t >= f.delays_ms[self.frame] as f32 && guard < 8 {
            self.frame_t -= f.delays_ms[self.frame] as f32;
            for d in &f.deltas[self.frame] {
                let i = d.idx as usize;
                if let Some(c) = self.base.cells.get_mut(i) {
                    c.ch = d.ch;
                    c.fg = d.fg;
                    if self.overlay == Overlay::Waves {
                        if let Some(r) = self.row_dirty.get_mut(i / self.base.cols.max(1)) {
                            *r = true;
                        }
                    } else if let Some(dst) = g.cells.get_mut(i) {
                        *dst = *c;
                    }
                }
            }
            self.frame = (self.frame + 1) % f.len();
            guard += 1;
        }
    }

    fn rain(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (cols, rows) = (g.cols as i32, g.rows as i32);
        let target = ((cols as f32) * 0.12).max(1.0) as usize;
        while self.drops.len() < target {
            self.drops.push(new_drop(&mut cx.rng, cols, rows, true));
        }
        for i in 0..self.drops.len() {
            let d = &mut self.drops[i];
            d.y += d.speed * cx.dt;
            if d.y as i32 - d.len > rows {
                *d = new_drop(&mut cx.rng, cols, rows, false);
            }
        }
        let rng = &mut cx.rng;
        for d in &self.drops {
            let head = d.y as i32;
            for k in 0..d.len {
                let y = head - k;
                if y < 0 || y >= rows || d.x >= cols {
                    continue;
                }
                let idx = (y * cols + d.x) as usize;
                let b = self.base.cells[idx];
                let fade = 1.0 - k as f32 / d.len as f32;
                let (ch, fg) = if k == 0 {
                    (RAIN_CHARS[(super::hash2(d.x, head) as usize) % RAIN_CHARS.len()], 0xD8FFE4)
                } else if b.ch == ' ' {
                    let c = RAIN_CHARS[(super::hash2(d.x, y) as usize + (rng.next_u32() as usize & 1)) % RAIN_CHARS.len()];
                    (c, color::scale(0x33FF66, super::quant(fade * 0.7, 8)))
                } else {
                    (b.ch, color::lerp(b.fg, 0x7CFF9A, super::quant(fade * 0.8, 8)))
                };
                g.cells[idx] = Cell::new(ch, fg, b.bg);
                self.touched.push(idx as u32);
            }
        }
    }

    fn flicker(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let n = g.cells.len();
        if n == 0 {
            return;
        }
        // Nowe migające komórki (tylko te, na których coś jest narysowane).
        let want = (n as f32 * 0.004).max(1.0) as usize;
        let mut tries = 0;
        while self.flicker.len() < want && tries < want * 4 {
            tries += 1;
            let i = cx.rng.below(n);
            if self.base.cells[i].ch != ' ' {
                let k = if cx.rng.chance(0.5) { cx.rng.range(0.35, 0.6) } else { cx.rng.range(1.3, 1.7) };
                self.flicker.push((i as u32, cx.rng.range(0.15, 0.6), k));
            }
        }
        let dt = cx.dt;
        self.flicker.retain_mut(|f| {
            f.1 -= dt;
            f.1 > 0.0
        });
        for &(i, _, k) in &self.flicker {
            let b = self.base.cells[i as usize];
            let fg = color::scale(b.fg, k);
            g.cells[i as usize] = Cell::new(b.ch, fg, b.bg);
            self.touched.push(i);
        }
    }

    fn waves(&mut self, g: &mut Grid, cx: &mut Ctx) {
        let (cols, rows) = (g.cols, g.rows);
        if self.offsets.len() != rows {
            self.offsets = vec![i32::MIN; rows];
            self.row_dirty = vec![true; rows];
        }
        let amp = (cols as f32 * 0.006).clamp(1.0, 3.0);
        for y in 0..rows {
            let off = (amp * (y as f32 * 0.16 + cx.t * 0.9).sin() + 0.5 * (y as f32 * 0.05 - cx.t * 0.4).sin()).round() as i32;
            if off == self.offsets[y] && !self.row_dirty[y] {
                continue;
            }
            self.offsets[y] = off;
            self.row_dirty[y] = false;
            let src = &self.base.cells[y * cols..(y + 1) * cols];
            let bg = src.first().map(|c| c.bg).unwrap_or(0);
            for x in 0..cols {
                let sx = x as i32 - off;
                g.cells[y * cols + x] = if sx >= 0 && (sx as usize) < cols { src[sx as usize] } else { Cell::new(' ', bg, bg) };
            }
        }
    }
}

fn new_drop(rng: &mut Rng, cols: i32, rows: i32, anywhere: bool) -> Drop {
    let len = 6 + rng.below(14) as i32;
    Drop {
        x: rng.below(cols.max(1) as usize) as i32,
        y: if anywhere { rng.range(-(rows as f32), rows as f32) } else { -(rng.range(0.0, rows as f32 * 0.5)) },
        speed: rng.range(8.0, 22.0),
        len,
    }
}

impl Effect for MediaAnim {
    fn init(&mut self, g: &mut Grid, _cx: &mut Ctx) {
        if g.cols != self.base.cols || g.rows != self.base.rows {
            // Inny rozmiar niż obraz – kopiujemy, co się mieści.
            let mut nb = Grid::new(g.cols, g.rows, self.base.cells.first().copied().unwrap_or(Cell::new(' ', 0, 0)));
            for y in 0..g.rows.min(self.base.rows) {
                for x in 0..g.cols.min(self.base.cols) {
                    nb.cells[y * g.cols + x] = self.base.get(x, y);
                }
            }
            self.base = nb;
            self.frames = None;
        }
        g.cells.copy_from_slice(&self.base.cells);
        self.touched.clear();
        self.drops.clear();
        self.flicker.clear();
        self.offsets.clear();
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        if self.overlay != Overlay::Waves {
            self.restore(g);
        }
        self.advance_gif(g, cx.dt);
        match self.overlay {
            Overlay::None => {}
            Overlay::Rain => self.rain(g, cx),
            Overlay::Flicker => self.flicker(g, cx),
            Overlay::Waves => self.waves(g, cx),
        }
    }

    fn is_static(&self) -> bool {
        MediaAnim::is_static(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::{Clock, Runner};

    fn img(cols: usize, rows: usize, seed: u32) -> Grid {
        let mut g = Grid::new(cols, rows, Cell::new(' ', 0xFFFFFF, 0));
        for (i, c) in g.cells.iter_mut().enumerate() {
            if (i as u32 + seed) % 3 == 0 {
                c.ch = '#';
            }
        }
        g
    }

    #[test]
    fn overlays_restore_base() {
        for ov in [Overlay::Rain, Overlay::Flicker, Overlay::Waves] {
            let base = img(40, 20, 0);
            let mut r = Runner::with_effect(Box::new(MediaAnim::new(base.clone(), None, ov)), 40, 20, 3, Clock::default());
            for _ in 0..200 {
                r.step(1.0 / 12.0, Clock::default());
            }
            assert_eq!(r.grid.cells.len(), 800);
        }
    }

    #[test]
    fn gif_frames_loop() {
        let mut b = FramesBuilder::new(1_000_000);
        for n in 1..=3 {
            b.push(img(10, 5, n), 100);
        }
        let f = b.finish().unwrap();
        assert_eq!(f.len(), 3);
        let mut r = Runner::with_effect(Box::new(MediaAnim::new(Grid::new(1, 1, Cell::new(' ', 0, 0)), Some(f), Overlay::None)), 10, 5, 3, Clock::default());
        let g0 = r.grid.cells.clone();
        r.step(0.1, Clock::default());
        assert_ne!(r.grid.cells, g0);
        r.step(0.1, Clock::default());
        r.step(0.1, Clock::default());
        assert_eq!(r.grid.cells, g0);
    }
}
