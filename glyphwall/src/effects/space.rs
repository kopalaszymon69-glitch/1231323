//! Tapety: Kosmos.

#![allow(unused_imports)]

use super::*;
use crate::color;
use crate::grid::{Cell, Grid};

pub fn starry_sky() -> Box<dyn Effect> {
    Box::new(Placeholder("Gwiaździste niebo"))
}

pub fn hyperspace() -> Box<dyn Effect> {
    Box::new(Placeholder("Hiperprzestrzeń"))
}

pub fn meteor_shower() -> Box<dyn Effect> {
    Box::new(Placeholder("Deszcz meteorów"))
}

pub fn galaxy() -> Box<dyn Effect> {
    Box::new(Placeholder("Galaktyka spiralna"))
}

pub fn black_hole() -> Box<dyn Effect> {
    Box::new(Placeholder("Czarna dziura"))
}

pub fn solar_system() -> Box<dyn Effect> {
    Box::new(Placeholder("Układ planetarny"))
}

pub fn aurora() -> Box<dyn Effect> {
    Box::new(Placeholder("Zorza polarna"))
}

pub fn planet() -> Box<dyn Effect> {
    Box::new(Placeholder("Obracająca się planeta"))
}
