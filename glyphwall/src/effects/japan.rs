//! Tapety: Sakura i Japonia.

#![allow(unused_imports)]

use super::*;
use crate::color;
use crate::grid::{Cell, Grid};

pub fn sakura_tree() -> Box<dyn Effect> {
    Box::new(Placeholder("Sakura Tree"))
}

pub fn sakura_moon() -> Box<dyn Effect> {
    Box::new(Placeholder("Sakura Moon"))
}

pub fn katana_flowers() -> Box<dyn Effect> {
    Box::new(Placeholder("Blade in Bloom"))
}

pub fn koi_pond() -> Box<dyn Effect> {
    Box::new(Placeholder("Koi Pond"))
}

pub fn bamboo() -> Box<dyn Effect> {
    Box::new(Placeholder("Bamboo Forest"))
}

pub fn lanterns() -> Box<dyn Effect> {
    Box::new(Placeholder("Floating Lanterns"))
}

pub fn torii_mist() -> Box<dyn Effect> {
    Box::new(Placeholder("Torii in the Mist"))
}

pub fn paper_cranes() -> Box<dyn Effect> {
    Box::new(Placeholder("Paper Cranes"))
}
