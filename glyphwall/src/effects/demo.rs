//! Tapety: Demoscena i geometria.

#![allow(unused_imports)]

use super::*;
use crate::color;
use crate::grid::{Cell, Grid};

pub fn plasma() -> Box<dyn Effect> {
    Box::new(Placeholder("Plazma"))
}

pub fn tunnel() -> Box<dyn Effect> {
    Box::new(Placeholder("Tunel"))
}

pub fn cube() -> Box<dyn Effect> {
    Box::new(Placeholder("Wirujący sześcian"))
}

pub fn donut() -> Box<dyn Effect> {
    Box::new(Placeholder("Pączek 3D"))
}

pub fn interference() -> Box<dyn Effect> {
    Box::new(Placeholder("Fale interferencyjne"))
}

pub fn spiral() -> Box<dyn Effect> {
    Box::new(Placeholder("Hipnotyczna spirala"))
}

pub fn kaleidoscope() -> Box<dyn Effect> {
    Box::new(Placeholder("Kalejdoskop"))
}

pub fn dna() -> Box<dyn Effect> {
    Box::new(Placeholder("Helisa DNA"))
}

pub fn oscilloscope() -> Box<dyn Effect> {
    Box::new(Placeholder("Oscyloskop"))
}

pub fn mandelbrot() -> Box<dyn Effect> {
    Box::new(Placeholder("Fraktal Mandelbrota"))
}

pub fn synthwave() -> Box<dyn Effect> {
    Box::new(Placeholder("Synthwave"))
}

pub fn lava_lamp() -> Box<dyn Effect> {
    Box::new(Placeholder("Lampa lava"))
}
