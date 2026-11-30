//! Tapety: Sakura i Japonia.

#![allow(unused_imports)]

use super::*;
use crate::color;
use crate::grid::{Cell, Grid};

pub fn sakura_tree() -> Box<dyn Effect> {
    Box::new(Placeholder("Drzewo sakury"))
}

pub fn sakura_moon() -> Box<dyn Effect> {
    Box::new(Placeholder("Sakura w pełni księżyca"))
}

pub fn katana_flowers() -> Box<dyn Effect> {
    Box::new(Placeholder("Ostrze w kwiatach"))
}

pub fn koi_pond() -> Box<dyn Effect> {
    Box::new(Placeholder("Staw z karpiami koi"))
}

pub fn bamboo() -> Box<dyn Effect> {
    Box::new(Placeholder("Bambusowy las"))
}

pub fn lanterns() -> Box<dyn Effect> {
    Box::new(Placeholder("Lampiony na wodzie"))
}

pub fn torii_mist() -> Box<dyn Effect> {
    Box::new(Placeholder("Brama torii we mgle"))
}

pub fn paper_cranes() -> Box<dyn Effect> {
    Box::new(Placeholder("Papierowe żurawie"))
}
