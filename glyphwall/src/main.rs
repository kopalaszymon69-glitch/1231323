//! Glyphwall – lekka tapeta ASCII dla Windows 10/11.
#![cfg_attr(windows, windows_subsystem = "windows")]
#![allow(clippy::too_many_arguments)]

#[allow(unused_imports)]
use glyphwall::{builtin, charsets, color, config, convert, decode, effects, grid, raster, render};

#[cfg(windows)]
mod win;

fn main() {
    #[cfg(windows)]
    win::run();
    #[cfg(not(windows))]
    eprintln!("Glyphwall działa tylko w systemie Windows. Podgląd: cargo run --example preview");
}
