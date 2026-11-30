//! Tapety: Algorytmy.

#![allow(unused_imports)]

use super::*;
use crate::color;
use crate::grid::{Cell, Grid};

pub fn life() -> Box<dyn Effect> {
    Box::new(Placeholder("Gra w życie"))
}

pub fn rule30() -> Box<dyn Effect> {
    Box::new(Placeholder("Reguła 30"))
}

pub fn maze() -> Box<dyn Effect> {
    Box::new(Placeholder("Labirynt"))
}

pub fn pipes() -> Box<dyn Effect> {
    Box::new(Placeholder("Rury"))
}

pub fn vines() -> Box<dyn Effect> {
    Box::new(Placeholder("Pnącza"))
}
