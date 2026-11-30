//! Tapety: Kod i terminale.

#![allow(unused_imports)]

use super::*;
use crate::color;
use crate::grid::{Cell, Grid};

pub fn matrix() -> Box<dyn Effect> {
    Box::new(Placeholder("Matrix"))
}

pub fn matrix_katakana() -> Box<dyn Effect> {
    Box::new(Placeholder("Matrix Katakana"))
}

pub fn red_alert() -> Box<dyn Effect> {
    Box::new(Placeholder("Czerwony alarm"))
}

pub fn binary_falls() -> Box<dyn Effect> {
    Box::new(Placeholder("Binarny wodospad"))
}

pub fn amber_crt() -> Box<dyn Effect> {
    Box::new(Placeholder("Bursztynowy CRT"))
}

pub fn hex_dump() -> Box<dyn Effect> {
    Box::new(Placeholder("Hex dump"))
}

pub fn boot_log() -> Box<dyn Effect> {
    Box::new(Placeholder("Boot log"))
}
