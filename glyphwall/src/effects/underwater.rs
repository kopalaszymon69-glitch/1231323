//! Tapety: Pod wodą.

#![allow(unused_imports)]

use super::*;
use crate::color;
use crate::grid::{Cell, Grid};

pub fn aquarium() -> Box<dyn Effect> {
    Box::new(Placeholder("Akwarium"))
}

pub fn bubbles() -> Box<dyn Effect> {
    Box::new(Placeholder("Bąbelki"))
}

pub fn jellyfish() -> Box<dyn Effect> {
    Box::new(Placeholder("Meduzy"))
}
