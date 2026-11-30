//! Tapety: Kwiaty i ornamenty.

#![allow(unused_imports)]

use super::*;
use crate::color;
use crate::grid::{Cell, Grid};

pub fn bloom() -> Box<dyn Effect> {
    Box::new(Placeholder("Rozkwitający kwiat"))
}

pub fn halftone_blossoms() -> Box<dyn Effect> {
    Box::new(Placeholder("Kwiaty wiśni w rastrze"))
}

pub fn higanbana() -> Box<dyn Effect> {
    Box::new(Placeholder("Pajęcze lilie"))
}

pub fn rose_halftone() -> Box<dyn Effect> {
    Box::new(Placeholder("Róża w rastrze"))
}

pub fn lotus() -> Box<dyn Effect> {
    Box::new(Placeholder("Lotos na wodzie"))
}

pub fn wisteria() -> Box<dyn Effect> {
    Box::new(Placeholder("Glicynia"))
}

pub fn dandelion() -> Box<dyn Effect> {
    Box::new(Placeholder("Dmuchawiec"))
}

pub fn butterflies() -> Box<dyn Effect> {
    Box::new(Placeholder("Motyle"))
}
