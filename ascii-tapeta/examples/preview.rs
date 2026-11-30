//! Narzędzie podglądu (Linux/Windows): renderuje tapetę do PNG bez zmiany
//! pulpitu, używając czcionek TTF przez bibliotekę fontdue.
//!
//! cargo run --release --example preview -- <plik|builtin:id> <wyjście.png> <szer> <wys> [klucz=wartość…]

use ascii_tapeta::config::{Config, Source};
use ascii_tapeta::raster::{Atlas, GlyphSource};

struct TtfGlyphs {
    fonts: Vec<fontdue::Font>,
    px: f32,
    cw: usize,
    ch: usize,
    ascent: f32,
}

impl TtfGlyphs {
    fn new(px: i32) -> TtfGlyphs {
        let paths = [
            "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
            "/usr/share/fonts/truetype/fonts-japanese-gothic.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        ];
        let fonts: Vec<fontdue::Font> = paths
            .iter()
            .filter_map(|p| std::fs::read(p).ok())
            .filter_map(|d| fontdue::Font::from_bytes(d, fontdue::FontSettings::default()).ok())
            .collect();
        let px = px as f32;
        let lm = fonts[0].horizontal_line_metrics(px).unwrap();
        let m = fonts[0].metrics('M', px);
        TtfGlyphs { cw: m.advance_width.round().max(1.0) as usize, ch: lm.new_line_size.ceil() as usize, ascent: lm.ascent, fonts, px }
    }
}

impl GlyphSource for TtfGlyphs {
    fn cell_size(&self) -> (usize, usize) {
        (self.cw, self.ch)
    }
    fn rasterize(&mut self, c: char, out: &mut [u8]) -> bool {
        let Some((fi, f)) = self.fonts.iter().enumerate().find(|(_, f)| f.lookup_glyph_index(c) != 0) else { return false };
        let (m, bmp) = f.rasterize(c, self.px);
        let xoff = if fi == 0 { m.xmin } else { (self.cw as i32 - m.width as i32) / 2 };
        let top = self.ascent.round() as i32 - (m.ymin + m.height as i32);
        for y in 0..m.height {
            for x in 0..m.width {
                let (ox, oy) = (x as i32 + xoff, y as i32 + top);
                if ox >= 0 && oy >= 0 && (ox as usize) < self.cw && (oy as usize) < self.ch {
                    out[oy as usize * self.cw + ox as usize] = bmp[y * m.width + x];
                }
            }
        }
        true
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 4 {
        eprintln!("użycie: preview <plik|builtin:id> <wyjście.png> <szer> <wys> [klucz=wartość…]");
        std::process::exit(2);
    }
    let mut cfg = Config::default();
    for kv in &args[4..] {
        let Some((k, v)) = kv.split_once('=') else { continue };
        let mut j = serde_json::to_value(&cfg).unwrap();
        j[k] = serde_json::from_str(v).unwrap_or(serde_json::Value::String(v.to_string()));
        cfg = serde_json::from_value(j).expect("zła wartość");
    }
    let src = match args[0].strip_prefix("builtin:") {
        Some(id) => Source::Builtin { id: id.into() },
        None => Source::File { path: args[0].clone() },
    };
    let (w, h): (usize, usize) = (args[2].parse().unwrap(), args[3].parse().unwrap());
    let t0 = std::time::Instant::now();
    let mut mk = |px: i32| Ok(Atlas::new(Box::new(TtfGlyphs::new(px))));
    let (grid, mut atlas) = ascii_tapeta::render::build_grid(&src, w, h, cfg.font_size as i32, &cfg, &mut mk).unwrap();
    ascii_tapeta::render::write_png(&grid, &mut atlas, w, h, cfg.bg(), std::path::Path::new(&args[1])).unwrap();
    println!("{}x{} → siatka {}x{}, komórka {}x{}, {} ms", w, h, grid.cols, grid.rows, atlas.cw, atlas.ch, t0.elapsed().as_millis());
}
