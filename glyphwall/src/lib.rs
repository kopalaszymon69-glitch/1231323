//! Rdzeń AsciiTapety niezależny od systemu: konwersja obrazów na ASCII,
//! siatka znaków, efekty, ustawienia. Część dla Windows jest w `src/win`.
#![allow(clippy::too_many_arguments)]

pub mod builtin;
pub mod charsets;
pub mod color;
pub mod config;
pub mod convert;
pub mod decode;
pub mod effects;
pub mod grid;
pub mod hud;
pub mod raster;
pub mod render;
