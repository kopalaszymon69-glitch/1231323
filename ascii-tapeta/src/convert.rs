//! Zamiana obrazu (albo tekstu) na siatkę znaków ASCII.

use crate::color;
use crate::grid::{Cell, Grid};
use crate::raster::Atlas;
use serde::{Deserialize, Serialize};

/// Obraz RGBA: piksele 0xAARRGGBB.
#[derive(Clone)]
pub struct Image {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u32>,
}

/// Jak dopasować obraz do ekranu.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Fit {
    /// Wypełnij ekran (przytnij brzegi obrazu).
    #[default]
    Fill,
    /// Zmieść cały obraz (puste pasy po bokach).
    Fit,
    /// Rozciągnij (zniekształca proporcje).
    Stretch,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ColorMode {
    /// Jeden kolor znaków + kolor tła.
    #[default]
    Mono,
    /// Kolory z oryginalnego obrazu.
    Original,
}

#[derive(Clone, Debug)]
pub struct Params {
    /// -1..1
    pub brightness: f32,
    /// -1..1
    pub contrast: f32,
    pub invert: bool,
    pub color_mode: ColorMode,
    pub fg: u32,
    pub bg: u32,
    pub fit: Fit,
}

impl Default for Params {
    fn default() -> Self {
        Params { brightness: 0.0, contrast: 0.0, invert: false, color_mode: ColorMode::Mono, fg: 0x33FF66, bg: 0x000000, fit: Fit::Fill }
    }
}

/// Tablica: jasność 0..255 → znak o najbardziej pasującej ilości "atramentu".
pub fn build_lut(chars: &[char], atlas: &mut Atlas) -> Vec<char> {
    let covs: Vec<(char, f32)> = chars.iter().map(|&c| (c, atlas.coverage(c))).collect();
    let min = covs.iter().map(|x| x.1).fold(f32::MAX, f32::min);
    let max = covs.iter().map(|x| x.1).fold(0.0f32, f32::max);
    let span = (max - min).max(1e-6);
    (0..256)
        .map(|l| {
            let t = l as f32 / 255.0;
            covs.iter()
                .min_by(|a, b| {
                    let da = ((a.1 - min) / span - t).abs();
                    let db = ((b.1 - min) / span - t).abs();
                    da.partial_cmp(&db).unwrap()
                })
                .map(|x| x.0)
                .unwrap_or(' ')
        })
        .collect()
}

#[inline]
fn adjust(v: f32, b: f32, c: f32) -> f32 {
    let k = if c >= 0.0 { 1.0 / (1.0 - c.min(0.95)) } else { 1.0 + c.max(-1.0) };
    ((v - 0.5) * k + 0.5 + b).clamp(0.0, 1.0)
}

/// Zamienia obraz na siatkę `cols` × `rows` komórek o rozmiarze `cw` × `ch` px.
pub fn image_to_grid(img: &Image, cols: usize, rows: usize, cw: usize, ch: usize, p: &Params, lut: &[char]) -> Grid {
    let blank = Cell::new(' ', p.fg, p.bg);
    let mut grid = Grid::new(cols, rows, blank);
    if img.w == 0 || img.h == 0 || cols == 0 || rows == 0 {
        return grid;
    }
    let sw = (cols * cw) as f64;
    let sh = (rows * ch) as f64;
    let (iw, ih) = (img.w as f64, img.h as f64);
    let (sx, sy) = match p.fit {
        Fit::Fill => {
            let s = (sw / iw).max(sh / ih);
            (s, s)
        }
        Fit::Fit => {
            let s = (sw / iw).min(sh / ih);
            (s, s)
        }
        Fit::Stretch => (sw / iw, sh / ih),
    };
    let ox = (sw - iw * sx) / 2.0;
    let oy = (sh - ih * sy) / 2.0;

    // W trybie jednokolorowym: jeśli znak jest ciemniejszy niż tło
    // (np. czarny na białym), gęste znaki mają oznaczać ciemne miejsca.
    let auto_invert = p.color_mode == ColorMode::Mono && color::luminance(p.fg) < color::luminance(p.bg);
    let invert = p.invert ^ auto_invert;

    for r in 0..rows {
        let y0 = ((r * ch) as f64 - oy) / sy;
        let y1 = (((r + 1) * ch) as f64 - oy) / sy;
        for c in 0..cols {
            let x0 = ((c * cw) as f64 - ox) / sx;
            let x1 = (((c + 1) * cw) as f64 - ox) / sx;
            // Część komórki, która leży na obrazie (tryb "zmieść").
            let cx0 = x0.max(0.0);
            let cx1 = x1.min(iw);
            let cy0 = y0.max(0.0);
            let cy1 = y1.min(ih);
            if cx1 <= cx0 || cy1 <= cy0 {
                continue;
            }
            let frac = ((cx1 - cx0) * (cy1 - cy0)) / ((x1 - x0) * (y1 - y0));
            let (mut pr, mut pg, mut pb, mut n) = (0f64, 0f64, 0f64, 0f64);
            let px0 = cx0.floor() as usize;
            let py0 = cy0.floor() as usize;
            let px1 = (cx1.ceil() as usize).min(img.w).max(px0 + 1);
            let py1 = (cy1.ceil() as usize).min(img.h).max(py0 + 1);
            // Przy bardzo dużych obrazach wystarczy co któryś piksel.
            let step = (((px1 - px0) * (py1 - py0)) as f64 / 256.0).sqrt().floor().max(1.0) as usize;
            let mut yy = py0;
            while yy < py1 {
                let row = &img.px[yy * img.w..(yy + 1) * img.w];
                let mut xx = px0;
                while xx < px1 {
                    let v = row[xx];
                    let a = (v >> 24) as f64 / 255.0;
                    pr += ((v >> 16) & 0xFF) as f64 * a;
                    pg += ((v >> 8) & 0xFF) as f64 * a;
                    pb += (v & 0xFF) as f64 * a;
                    n += 1.0;
                    xx += step;
                }
                yy += step;
            }
            let k = frac / (n * 255.0);
            let (fr, fgc, fb) = ((pr * k) as f32, (pg * k) as f32, (pb * k) as f32);
            let mut lum = 0.2126 * fr + 0.7152 * fgc + 0.0722 * fb;
            lum = adjust(lum, p.brightness, p.contrast);
            if invert {
                lum = 1.0 - lum;
            }
            let chr = lut[(lum * 255.0 + 0.5) as usize];
            let fg = match p.color_mode {
                ColorMode::Mono => p.fg,
                ColorMode::Original => {
                    let (mut r1, mut g1, mut b1) = (
                        adjust(fr, p.brightness, p.contrast),
                        adjust(fgc, p.brightness, p.contrast),
                        adjust(fb, p.brightness, p.contrast),
                    );
                    if p.invert {
                        r1 = 1.0 - r1;
                        g1 = 1.0 - g1;
                        b1 = 1.0 - b1;
                    }
                    // Jasność oddaje już gęstość znaku, więc kolor znaku
                    // rozjaśniamy prawie do pełnej intensywności – inaczej
                    // obraz byłby ciemny "podwójnie".
                    let m = r1.max(g1).max(b1);
                    let boost = if m > 0.004 { 1.0 + (1.0 / m.max(0.22) - 1.0) * 0.9 } else { 1.0 };
                    color::rgbf(r1 * boost, g1 * boost, b1 * boost)
                }
            };
            grid.cells[r * cols + c] = Cell::new(chr, fg, p.bg);
        }
    }
    grid
}

/// Umieszcza tekst (ASCII art) na środku siatki.
pub fn text_to_grid(lines: &[Vec<char>], cols: usize, rows: usize, fg: u32, bg: u32) -> Grid {
    let mut grid = Grid::new(cols, rows, Cell::new(' ', fg, bg));
    let (tw, th) = text_size(lines);
    let ox = (cols as i32 - tw as i32) / 2;
    let oy = (rows as i32 - th as i32) / 2;
    for (y, line) in lines.iter().enumerate() {
        for (x, &chr) in line.iter().enumerate() {
            grid.set(ox + x as i32, oy + y as i32, Cell::new(chr, fg, bg));
        }
    }
    grid
}

/// Szerokość i wysokość tekstu w znakach.
pub fn text_size(lines: &[Vec<char>]) -> (usize, usize) {
    (lines.iter().map(|l| l.len()).max().unwrap_or(0), lines.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raster::TestGlyphs;

    fn gradient(w: usize, h: usize) -> Image {
        let mut px = vec![0u32; w * h];
        for y in 0..h {
            for x in 0..w {
                let v = (x * 255 / (w - 1)) as u32;
                px[y * w + x] = 0xFF000000 | v << 16 | v << 8 | v;
            }
        }
        Image { w, h, px }
    }

    #[test]
    fn gradient_goes_dark_to_light() {
        let mut atlas = Atlas::new(Box::new(TestGlyphs));
        let chars = crate::charsets::chars_for("standard", "");
        let lut = build_lut(&chars, &mut atlas);
        assert_eq!(lut[0], ' ');
        assert_eq!(lut[255], '@');
        let img = gradient(200, 50);
        let g = image_to_grid(&img, 40, 10, 4, 8, &Params { fit: Fit::Stretch, ..Default::default() }, &lut);
        assert_eq!(g.get(0, 5).ch, ' ');
        assert_eq!(g.get(39, 5).ch, '@');
    }

    #[test]
    fn fit_leaves_margins() {
        let mut atlas = Atlas::new(Box::new(TestGlyphs));
        let lut = build_lut(&crate::charsets::chars_for("standard", ""), &mut atlas);
        let mut img = gradient(10, 10);
        img.px.iter_mut().for_each(|p| *p = 0xFFFFFFFF);
        let g = image_to_grid(&img, 40, 10, 4, 8, &Params { fit: Fit::Fit, ..Default::default() }, &lut);
        assert_eq!(g.get(0, 5).ch, ' ');
        assert_eq!(g.get(20, 5).ch, '@');
    }

    #[test]
    fn mono_dark_on_light_auto_inverts() {
        let mut atlas = Atlas::new(Box::new(TestGlyphs));
        let lut = build_lut(&crate::charsets::chars_for("standard", ""), &mut atlas);
        let img = gradient(200, 50);
        let p = Params { fit: Fit::Stretch, fg: 0x000000, bg: 0xFFFFFF, ..Default::default() };
        let g = image_to_grid(&img, 40, 10, 4, 8, &p, &lut);
        assert_eq!(g.get(0, 5).ch, '@');
        assert_eq!(g.get(39, 5).ch, ' ');
    }

    #[test]
    fn text_centered() {
        let lines = vec!["ab".chars().collect::<Vec<_>>()];
        let g = text_to_grid(&lines, 6, 3, 1, 0);
        assert_eq!(g.get(2, 1).ch, 'a');
        assert_eq!(g.get(3, 1).ch, 'b');
    }
}
