//! Tapety: Kwiaty i ornamenty.

#![allow(unused_imports)]

use super::*;
use crate::color;
use crate::grid::{Cell, Grid};

pub fn bloom() -> Box<dyn Effect> {
    Box::new(Placeholder("Blooming Flower"))
}

pub fn halftone_blossoms() -> Box<dyn Effect> {
    Box::new(Placeholder("Halftone Blossoms"))
}

pub fn higanbana() -> Box<dyn Effect> {
    Box::new(Placeholder("Spider Lilies"))
}

pub fn rose_halftone() -> Box<dyn Effect> {
    Box::new(Placeholder("Halftone Rose"))
}

pub fn lotus() -> Box<dyn Effect> {
    Box::new(Placeholder("Lotus Pond"))
}

pub fn wisteria() -> Box<dyn Effect> {
    Box::new(Placeholder("Wisteria"))
}

pub fn dandelion() -> Box<dyn Effect> {
    Box::new(Placeholder("Dandelion"))
}

pub fn butterflies() -> Box<dyn Effect> {
    Box::new(Placeholder("Butterflies"))
}
