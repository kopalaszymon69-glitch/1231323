//! Narzędzie podglądu (Linux/Windows): renderuje tapetę do PNG bez zmiany
//! pulpitu, używając czcionek TTF przez bibliotekę fontdue.
//!
//! cargo run --release --example preview -- <plik|builtin:id> <wyjście.png> <szer> <wys> [klucz=wartość…]
//! cargo run --release --example preview -- anim <id|all> <wyjście.png|folder> [szer wys czcionka]

use glyphwall::config::{Config, Source};
use glyphwall::raster::{Atlas, GlyphSource};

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

/// Rysuje siatkę do bufora pikseli w×h.
fn render_grid(grid: &glyphwall::grid::Grid, atlas: &mut Atlas, w: usize, h: usize) -> Vec<u32> {
    let mut buf = vec![grid.cells.first().map(|c| c.bg).unwrap_or(0); w * h];
    for r in 0..grid.rows {
        if (r + 1) * atlas.ch > h {
            break;
        }
        let cols = grid.cols.min(w / atlas.cw);
        atlas.draw_cells(&grid.row(r)[..cols], &mut buf, w, 0, r * atlas.ch);
    }
    buf
}

fn save_png(path: &str, w: usize, h: usize, px: &[u32]) {
    let f = std::fs::File::create(path).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(f), w as u32, h as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let mut wr = enc.write_header().unwrap();
    let bytes: Vec<u8> = px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
    wr.write_image_data(&bytes).unwrap();
}

/// Tryb animacji: arkusz 4 klatek (t = 1.5 s, 4 s, 8 s, 15 s) + statystyki wydajności.
/// preview anim <id|all> <wyjście.png|folder> [szer_klatki wys_klatki czcionka]
fn anim(args: &[String]) {
    use glyphwall::effects::{Clock, Runner, EFFECTS};
    let ids: Vec<&str> = if args[0] == "all" { EFFECTS.iter().map(|e| e.id).collect() } else { vec![args[0].as_str()] };
    let fw: usize = args.get(2).and_then(|v| v.parse().ok()).unwrap_or(960);
    let fh: usize = args.get(3).and_then(|v| v.parse().ok()).unwrap_or(540);
    let font: i32 = args.get(4).and_then(|v| v.parse().ok()).unwrap_or(12);
    let mut atlas = Atlas::new(Box::new(TtfGlyphs::new(font)));
    let clock = |t: f32| Clock { h: 21, m: (37 + (t as u32) / 60) % 60, s: (12 + t as u32) % 60, ms: ((t.fract()) * 1000.0) as u32 };
    for id in ids {
        // 1) arkusz klatek
        let (cols, rows) = (fw / atlas.cw, fh / atlas.ch);
        let mut run = Runner::new(id, cols, rows, 42, clock(0.0)).expect("nieznany id");
        let mut sheet = vec![0u32; fw * 2 * fh * 2];
        let shots = [1.5f32, 4.0, 8.0, 15.0];
        let dt = 1.0 / 12.0;
        let mut t = 0.0f32;
        for (i, &st) in shots.iter().enumerate() {
            while t < st {
                t += dt;
                run.step(dt, clock(t));
            }
            let mut shown = run.grid.clone();
            if std::env::var("HUD").is_ok() {
                let hc = glyphwall::hud::HudConfig {
                    clock: true,
                    seconds: false,
                    size: std::env::var("HUD").unwrap(),
                    date: true,
                    system: true,
                    text: String::new(),
                    pos: glyphwall::hud::Pos::from_id(&std::env::var("HUD_POS").unwrap_or_default()),
                    color: if std::env::var("HUD_INV").is_ok() { 0xFFFFFF } else { 0xD9D9D9 },
                    panel: std::env::var("HUD_INV").is_err(),
                    invert: std::env::var("HUD_INV").is_ok(),
                    weather: true,
                    music: true,
                };
                let d = glyphwall::hud::HudData { h: 21, m: 37, s: 5, weekday: 1, day: 30, month: 11, year: 2026, cpu: 0.07, ram_used_gb: 9.8, ram_total_gb: 16.0, weather: glyphwall::hud::weather_line(4.2, 61, "Warsaw", false), music: glyphwall::hud::music_line("Daft Punk", "Something About Us (Official Audio) – Discovery 2001 Remaster") };
                glyphwall::hud::stamp(&mut shown, &hc, &d);
            }
            let px = render_grid(&shown, &mut atlas, fw, fh);
            let (ox, oy) = ((i % 2) * fw, (i / 2) * fh);
            for y in 0..fh {
                sheet[(oy + y) * fw * 2 + ox..(oy + y) * fw * 2 + ox + fw].copy_from_slice(&px[y * fw..(y + 1) * fw]);
            }
        }
        let out = if args[0] == "all" { format!("{}/{}.png", args[1], id) } else { args[1].clone() };
        save_png(&out, fw * 2, fh * 2, &sheet);
        // 2) wydajność na siatce 1080p (240×65)
        let mut run = Runner::new(id, 240, 65, 7, clock(0.0)).unwrap();
        let (mut sum_us, mut max_us, mut changed, n) = (0u128, 0u128, 0usize, 240);
        let mut t = 0.0f32;
        for _ in 0..n {
            let prev = run.grid.cells.clone();
            t += dt;
            let t0 = std::time::Instant::now();
            run.step(dt, clock(t));
            let us = t0.elapsed().as_micros();
            sum_us += us;
            max_us = max_us.max(us);
            changed += prev.iter().zip(run.grid.cells.iter()).filter(|(a, b)| a != b).count();
        }
        println!(
            "{:<16} krok śr. {:>5} µs, maks. {:>6} µs, zmienione komórki śr. {:>5.1}%",
            id,
            sum_us / n as u128,
            max_us,
            changed as f64 * 100.0 / (n as f64 * 240.0 * 65.0)
        );
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(|s| s.as_str()) == Some("anim") {
        anim(&args[1..]);
        return;
    }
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
    let (grid, mut atlas) = glyphwall::render::build_grid(&src, w, h, cfg.font_size as i32, &cfg, Default::default(), &mut mk).unwrap();
    glyphwall::render::write_png(&grid, &mut atlas, w, h, cfg.bg(), std::path::Path::new(&args[1])).unwrap();
    println!("{}x{} → siatka {}x{}, komórka {}x{}, {} ms", w, h, grid.cols, grid.rows, atlas.cw, atlas.ch, t0.elapsed().as_millis());
}
