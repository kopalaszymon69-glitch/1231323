//! Zamiana źródła (wbudowana tapeta / obraz / .txt) na siatkę znaków
//! i zapis gotowej tapety do PNG w rozdzielczości monitora.
//! Część wspólna – czcionki dostarcza Windows (GDI) albo narzędzie podglądu.

use crate::builtin;
use crate::charsets;
use crate::config::{Config, Source};
use crate::convert::{self, text_size};
use crate::decode::{self, Kind};
use crate::effects::overlay::{FramesBuilder, MediaAnim, Overlay};
use crate::effects::{Clock, Effect};
use crate::grid::Grid;
use crate::raster::Atlas;
use std::io::BufWriter;
use std::path::Path;

/// Funkcja tworząca cache glifów dla czcionki o danej wysokości (px).
pub type AtlasFactory<'a> = &'a mut dyn FnMut(i32) -> Result<Atlas, String>;

/// Buduje siatkę znaków dla obszaru `w`×`h` pikseli (czcionka `px`).
/// Dla tapet animowanych zwraca jeden kadr (tryb statyczny).
pub fn build_grid(src: &Source, w: usize, h: usize, px: i32, cfg: &Config, clock: Clock, make_atlas: AtlasFactory) -> Result<(Grid, Atlas), String> {
    match src {
        Source::Builtin { id } => {
            let atlas = make_atlas(px)?;
            let (cols, rows) = (w / atlas.cw, h / atlas.ch);
            let colors = crate::effects::find(id).map(|e| cfg.colors_for(id, (e.make)().colors()));
            Ok((builtin::static_grid(id, cols.max(1), rows.max(1), clock, colors.as_deref()), atlas))
        }
        Source::File { path } => {
            let p = Path::new(path);
            match decode::detect(p)? {
                Kind::Text => text_grid(p, w, h, px, cfg, make_atlas),
                _ => {
                    let img = decode::load_image(p)?;
                    let (mut atlas, lut) = image_atlas(px, cfg, make_atlas)?;
                    let (cols, rows) = (w / atlas.cw, h / atlas.ch);
                    let grid = convert::image_to_grid(&img, cols, rows, atlas.cw, atlas.ch, &cfg.params(), &lut);
                    let _ = &mut atlas;
                    Ok((grid, atlas))
                }
            }
        }
    }
}

fn image_atlas(px: i32, cfg: &Config, make_atlas: AtlasFactory) -> Result<(Atlas, Vec<char>), String> {
    let mut atlas = make_atlas(px)?;
    let chars = charsets::chars_for(&cfg.charset, &cfg.custom_charset);
    let lut = convert::build_lut(&chars, &mut atlas);
    Ok((atlas, lut))
}

fn text_grid(p: &Path, w: usize, h: usize, px: i32, cfg: &Config, make_atlas: AtlasFactory) -> Result<(Grid, Atlas), String> {
    let lines = decode::load_text(p)?;
    let (tw, th) = text_size(&lines);
    // Rozmiar czcionki: przy "dopasuj automatycznie" tekst wypełnia ok. 80%
    // ekranu; w przeciwnym razie tylko zmniejszamy czcionkę, gdy się nie mieści.
    let (mw, mh) = if cfg.text_autosize { (w * 8 / 10, h * 8 / 10) } else { (w, h) };
    let fits = |a: &Atlas| tw * a.cw <= mw && th * a.ch <= mh;
    let mut fpx = px;
    let mut atlas = make_atlas(fpx)?;
    if cfg.text_autosize && fits(&atlas) {
        // Szacujemy od razu rozmiar docelowy, potem poprawiamy.
        let scale = ((mw as f32 / (tw.max(1) * atlas.cw) as f32).min(mh as f32 / (th.max(1) * atlas.ch) as f32)).min(8.0);
        let mut try_px = ((fpx as f32) * scale) as i32;
        while try_px > fpx {
            let a = make_atlas(try_px)?;
            if fits(&a) {
                atlas = a;
                fpx = try_px;
                break;
            }
            try_px -= 1;
        }
    }
    while fpx > 4 && !fits(&atlas) {
        fpx -= 1;
        atlas = make_atlas(fpx)?;
    }
    let (cols, rows) = (w / atlas.cw, h / atlas.ch);
    Ok((convert::text_to_grid(&lines, cols, rows, cfg.fg(), cfg.bg()), atlas))
}

/// Limit pamięci na klatki GIF-a (liczba zmienionych komórek, ok. 12 B każda).
const GIF_MAX_CELLS: usize = 900_000;

/// Przygotowuje animację dla obszaru `w`×`h`: wbudowaną tapetę albo plik
/// użytkownika (GIF – klatki przeliczone raz, teraz; obraz/tekst – z efektem
/// nakładanym z ustawień).
pub fn build_anim(src: &Source, w: usize, h: usize, px: i32, cfg: &Config, make_atlas: AtlasFactory) -> Result<(Box<dyn Effect>, Atlas), String> {
    let overlay = Overlay::from_id(&cfg.overlay_effect);
    match src {
        Source::Builtin { id } => {
            let mut e = builtin::effect(id);
            let slots = e.colors();
            if !slots.is_empty() {
                e.set_colors(&cfg.colors_for(id, slots));
            }
            Ok((e, make_atlas(px)?))
        }
        Source::File { path } => {
            let p = Path::new(path);
            match decode::detect(p)? {
                Kind::Text => {
                    let (grid, atlas) = text_grid(p, w, h, px, cfg, make_atlas)?;
                    Ok((Box::new(MediaAnim::new(grid, None, overlay)), atlas))
                }
                Kind::Gif => {
                    let data = std::fs::read(p).map_err(|e| format!("Nie można otworzyć pliku: {e}"))?;
                    let (atlas, lut) = image_atlas(px, cfg, make_atlas)?;
                    let (cols, rows) = (w / atlas.cw, h / atlas.ch);
                    let params = cfg.params();
                    let mut b = FramesBuilder::new(GIF_MAX_CELLS);
                    decode::decode_gif(&data, |img, delay| {
                        let g = convert::image_to_grid(img, cols, rows, atlas.cw, atlas.ch, &params, &lut);
                        b.push(g, delay)
                    })?;
                    let frames = b.finish().ok_or("Plik GIF nie zawiera klatek")?;
                    let first = frames.first.clone();
                    Ok((Box::new(MediaAnim::new(first, Some(frames), overlay)), atlas))
                }
                _ => {
                    let img = decode::load_image(p)?;
                    let (atlas, lut) = image_atlas(px, cfg, make_atlas)?;
                    let (cols, rows) = (w / atlas.cw, h / atlas.ch);
                    let grid = convert::image_to_grid(&img, cols, rows, atlas.cw, atlas.ch, &cfg.params(), &lut);
                    Ok((Box::new(MediaAnim::new(grid, None, overlay)), atlas))
                }
            }
        }
    }
}

/// Kolor marginesu: tło z rogu siatki.
pub fn margin_color(grid: &Grid, fallback: u32) -> u32 {
    if grid.cells.is_empty() {
        return fallback;
    }
    // Tło z rogów – zwykle to jest tło całej tapety.
    grid.cells[0].bg
}

/// Zapisuje siatkę jako PNG `w`×`h` – wiersz po wierszu, więc nawet tapeta 4K
/// zajmuje w pamięci tylko jeden pasek wysokości znaku.
pub fn write_png(grid: &Grid, atlas: &mut Atlas, w: usize, h: usize, bg: u32, path: &Path) -> Result<(), String> {
    let err = |e: png::EncodingError| format!("Błąd zapisu PNG: {e}");
    let f = std::fs::File::create(path).map_err(|e| format!("Nie można zapisać {}: {e}", path.display()))?;
    let mut enc = png::Encoder::new(BufWriter::new(f), w as u32, h as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.set_compression(png::Compression::Fast);
    let mut writer = enc.write_header().map_err(err)?;
    let mut sw = writer.stream_writer().map_err(err)?;
    use std::io::Write;

    let (cw, ch) = (atlas.cw, atlas.ch);
    let margin = margin_color(grid, bg);
    let ox = (w.saturating_sub(grid.cols * cw)) / 2;
    let oy = (h.saturating_sub(grid.rows * ch)) / 2;
    let mut strip = vec![margin; w * ch];
    let mut bytes = vec![0u8; w * 3];
    let mut write_row = |sw: &mut png::StreamWriter<'_, BufWriter<std::fs::File>>, row: &[u32]| -> Result<(), String> {
        for (i, &p) in row.iter().enumerate() {
            bytes[i * 3] = (p >> 16) as u8;
            bytes[i * 3 + 1] = (p >> 8) as u8;
            bytes[i * 3 + 2] = p as u8;
        }
        sw.write_all(&bytes).map_err(|e| format!("Błąd zapisu PNG: {e}"))
    };
    let blank = vec![margin; w];
    let mut y = 0;
    while y < oy {
        write_row(&mut sw, &blank)?;
        y += 1;
    }
    for r in 0..grid.rows {
        strip.fill(margin);
        atlas.draw_cells(grid.row(r), &mut strip, w, ox, 0);
        for line in 0..ch {
            if y >= h {
                break;
            }
            write_row(&mut sw, &strip[line * w..(line + 1) * w])?;
            y += 1;
        }
    }
    while y < h {
        write_row(&mut sw, &blank)?;
        y += 1;
    }
    sw.finish().map_err(err)?;
    Ok(())
}
