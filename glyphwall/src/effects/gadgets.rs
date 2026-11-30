//! Tapety: Gadżety.

#![allow(unused_imports)]

use super::*;
use crate::color;
use crate::grid::{Cell, Grid};

pub fn radar() -> Box<dyn Effect> {
    Box::new(Placeholder("Radar"))
}

pub fn ekg() -> Box<dyn Effect> {
    Box::new(Placeholder("EKG"))
}

pub fn digital_clock() -> Box<dyn Effect> {
    Box::new(Placeholder("Zegar cyfrowy"))
}

pub fn analog_clock() -> Box<dyn Effect> {
    Box::new(Placeholder("Zegar analogowy"))
}

pub fn equalizer() -> Box<dyn Effect> {
    Box::new(Placeholder("Equalizer"))
}
