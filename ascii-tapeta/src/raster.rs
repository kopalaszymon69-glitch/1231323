//! Cache glifów i rysowanie komórek do bufora pikseli.
//!
//! Każdy znak jest rasteryzowany przez czcionkę systemową **tylko raz**
//! (do 8-bitowej maski przezroczystości). Potem rysowanie komórki to już
//! tylko mieszanie dwóch kolorów według maski – bardzo tanie.

use crate::grid::Cell;
use std::collections::HashMap;

/// Źródło kształtów znaków (na Windows: GDI).
pub trait GlyphSource {
    /// Rozmiar komórki w pikselach (szerokość, wysokość).
    fn cell_size(&self) -> (usize, usize);
    /// Rysuje znak `c` do `out` (cw*ch bajtów, 0 = tło, 255 = znak).
    /// Zwraca `false`, gdy żadna czcionka nie ma tego znaku.
    fn rasterize(&mut self, c: char, out: &mut [u8]) -> bool;
}

pub struct Atlas {
    pub cw: usize,
    pub ch: usize,
    masks: Vec<u8>,
    empty: Vec<bool>,
    cov: Vec<f32>,
    map: HashMap<char, u32>,
    src: Box<dyn GlyphSource>,
}

impl Atlas {
    pub fn new(src: Box<dyn GlyphSource>) -> Self {
        let (cw, ch) = src.cell_size();
        Atlas { cw: cw.max(1), ch: ch.max(1), masks: Vec::new(), empty: Vec::new(), cov: Vec::new(), map: HashMap::new(), src }
    }

    /// Indeks glifu w cache (rasteryzuje przy pierwszym użyciu).
    pub fn index(&mut self, c: char) -> usize {
        if let Some(&i) = self.map.get(&c) {
            return i as usize;
        }
        let n = self.cw * self.ch;
        let mut buf = vec![0u8; n];
        let ok = c == ' ' || c == '\u{3000}' || self.src.rasterize(c, &mut buf);
        if !ok && c != '?' {
            let i = self.index('?');
            self.map.insert(c, i as u32);
            return i;
        }
        let sum: u64 = buf.iter().map(|&v| v as u64).sum();
        let i = self.empty.len();
        self.empty.push(sum == 0);
        self.cov.push(sum as f32 / (255.0 * n as f32));
        self.masks.extend_from_slice(&buf);
        self.map.insert(c, i as u32);
        i
    }

    /// Ile "atramentu" ma znak (0..1).
    pub fn coverage(&mut self, c: char) -> f32 {
        let i = self.index(c);
        self.cov[i]
    }

    pub fn cached_glyphs(&self) -> usize {
        self.empty.len()
    }

    /// Rysuje ciąg komórek w jednym rzędzie.
    /// `out` to bufor o wysokości co najmniej `ch` wierszy po `stride` pikseli
    /// (0x00RRGGBB); rysowanie zaczyna się od piksela `x0` w wierszu `y0`.
    pub fn draw_cells(&mut self, cells: &[Cell], out: &mut [u32], stride: usize, x0: usize, y0: usize) {
        let (cw, ch) = (self.cw, self.ch);
        let n = cw * ch;
        for (i, cell) in cells.iter().enumerate() {
            let gi = self.index(cell.ch);
            let px = x0 + i * cw;
            if px + cw > stride {
                break;
            }
            if self.empty[gi] {
                for y in 0..ch {
                    let o = (y0 + y) * stride + px;
                    out[o..o + cw].fill(cell.bg);
                }
            } else {
                let mask = &self.masks[gi * n..(gi + 1) * n];
                let (fg, bg) = (cell.fg, cell.bg);
                for y in 0..ch {
                    let o = (y0 + y) * stride + px;
                    let row = &mut out[o..o + cw];
                    let m = &mask[y * cw..(y + 1) * cw];
                    for x in 0..cw {
                        row[x] = blend(bg, fg, m[x]);
                    }
                }
            }
        }
    }
}

/// Miesza tło i kolor znaku według przezroczystości `a`.
#[inline(always)]
pub fn blend(bg: u32, fg: u32, a: u8) -> u32 {
    match a {
        0 => bg,
        255 => fg,
        _ => {
            let a = a as u32 + 1;
            let ia = 256 - a;
            let rb = (((fg & 0xFF00FF) * a + (bg & 0xFF00FF) * ia) >> 8) & 0xFF00FF;
            let g = (((fg & 0x00FF00) * a + (bg & 0x00FF00) * ia) >> 8) & 0x00FF00;
            rb | g
        }
    }
}

/// Prosty rasteryzator do testów (bez czcionek systemowych):
/// "atrament" znaku zależy od jego pozycji w podanym ciągu.
#[doc(hidden)]
pub struct TestGlyphs;

impl GlyphSource for TestGlyphs {
    fn cell_size(&self) -> (usize, usize) {
        (4, 8)
    }
    fn rasterize(&mut self, c: char, out: &mut [u8]) -> bool {
        let ink = " .:-=+*#%@".find(c).unwrap_or(5);
        for (i, p) in out.iter_mut().enumerate() {
            *p = if i % 10 < ink { 255 } else { 0 };
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn blend_edges() {
        assert_eq!(blend(0x000000, 0xFFFFFF, 0), 0);
        assert_eq!(blend(0x000000, 0xFFFFFF, 255), 0xFFFFFF);
        let m = blend(0x000000, 0xFFFFFF, 128);
        assert!((0x7E..=0x81).contains(&(m & 0xFF)));
    }
    #[test]
    fn atlas_caches() {
        let mut a = Atlas::new(Box::new(TestGlyphs));
        let i = a.index('@');
        assert_eq!(a.index('@'), i);
        assert!(a.coverage('@') > a.coverage('.'));
        assert_eq!(a.coverage(' '), 0.0);
        let cells = [Cell::new('@', 0xFFFFFF, 0), Cell::new(' ', 0, 0x123456)];
        let mut buf = vec![0u32; 8 * 8];
        a.draw_cells(&cells, &mut buf, 8, 0, 0);
        assert_eq!(buf[4], 0x123456);
    }
}
