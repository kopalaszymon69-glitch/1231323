//! Tapety: Pogoda i natura.

#![allow(unused_imports)]

use super::*;
use crate::color;
use crate::grid::{Cell, Grid};

pub fn night_rain() -> Box<dyn Effect> {
    Box::new(Placeholder("Deszcz nocą"))
}

pub fn storm() -> Box<dyn Effect> {
    Box::new(Placeholder("Burza"))
}

pub fn blizzard() -> Box<dyn Effect> {
    Box::new(Placeholder("Śnieżyca"))
}

pub fn winter_calm() -> Box<dyn Effect> {
    Box::new(Placeholder("Zimowa cisza"))
}

pub fn ocean() -> Box<dyn Effect> {
    Box::new(Placeholder("Ocean"))
}

pub fn campfire() -> Box<dyn Effect> {
    Box::new(Placeholder("Ognisko"))
}

pub fn meadow() -> Box<dyn Effect> {
    Box::new(Placeholder("Łąka na wietrze"))
}

pub fn fireflies() -> Box<dyn Effect> {
    Box::new(Placeholder("Świetliki"))
}

pub fn fog() -> Box<dyn Effect> {
    Box::new(Placeholder("Mgła"))
}

pub fn autumn_leaves() -> Box<dyn Effect> {
    Box::new(Placeholder("Jesienne liście"))
}
