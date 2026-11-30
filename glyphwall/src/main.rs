//! Glyphwall – lekka tapeta ASCII dla Windows 10/11.
#![cfg_attr(windows, windows_subsystem = "windows")]
#![allow(clippy::too_many_arguments)]

#[allow(unused_imports)]
use glyphwall::{builtin, charsets, color, config, convert, decode, effects, grid, hud, raster, render};

#[cfg(windows)]
mod win;

fn main() {
    #[cfg(windows)]
    win::run();
    #[cfg(not(windows))]
    eprintln!("Glyphwall runs on Windows only. Preview: cargo run --example preview");
}
