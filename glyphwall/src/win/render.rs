//! Czcionki Windows (GDI) dla wspólnego renderera.

use super::glyphs::GdiGlyphs;
use crate::config::{Config, Source};
use crate::grid::Grid;
use crate::raster::Atlas;
pub use crate::render::write_png;

/// Rozmiar czcionki w pikselach z uwzględnieniem skalowania ekranu (DPI).
pub fn font_px(cfg: &Config, dpi: u32) -> i32 {
    ((cfg.font_size as f32) * dpi as f32 / 96.0).round().max(4.0) as i32
}

pub fn make_atlas(cfg: &Config, px: i32) -> Result<Atlas, String> {
    let g = GdiGlyphs::new(&cfg.font, px).ok_or("Nie udało się utworzyć czcionki")?;
    Ok(Atlas::new(Box::new(g)))
}

pub fn build_grid(src: &Source, w: usize, h: usize, dpi: u32, cfg: &Config) -> Result<(Grid, Atlas), String> {
    let mut f = |px: i32| make_atlas(cfg, px);
    crate::render::build_grid(src, w, h, font_px(cfg, dpi), cfg, super::util::local_clock(), &mut f)
}

pub fn build_anim(src: &Source, w: usize, h: usize, dpi: u32, cfg: &Config) -> Result<(Box<dyn crate::effects::Effect>, Atlas), String> {
    let mut f = |px: i32| make_atlas(cfg, px);
    crate::render::build_anim(src, w, h, font_px(cfg, dpi), cfg, &mut f)
}
