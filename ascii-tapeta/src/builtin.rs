//! Wbudowane tapety. W etapie 1: ekran powitalny.
//! (W etapie 2 dochodzi tu 50 tapet animowanych.)

use crate::grid::{Cell, Grid};

pub struct BuiltinInfo {
    pub id: &'static str,
    pub name: &'static str,
}

pub const BUILTINS: &[BuiltinInfo] = &[BuiltinInfo { id: "welcome", name: "Ekran powitalny" }];

pub fn name_of(id: &str) -> &'static str {
    BUILTINS.iter().find(|b| b.id == id).map(|b| b.name).unwrap_or("Ekran powitalny")
}

/// Statyczny obraz wbudowanej tapety.
pub fn static_grid(id: &str, cols: usize, rows: usize) -> Grid {
    match id {
        _ => welcome(cols, rows),
    }
}

fn hash(x: u32, y: u32) -> u32 {
    let mut h = x.wrapping_mul(374761393) ^ y.wrapping_mul(668265263);
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    h ^ (h >> 16)
}

/// Minimalistyczny ekran powitalny: ciemne tło z delikatną siatką kropek,
/// nazwa programu, cienka linia i jedna dyskretna podpowiedź.
fn welcome(cols: usize, rows: usize) -> Grid {
    let bg = 0x0C0E10;
    let mut g = Grid::new(cols, rows, Cell::new(' ', 0x000000, bg));
    // Siatka kropek – ledwo widoczna faktura.
    for y in (1..rows).step_by(3) {
        for x in (2..cols).step_by(6) {
            let c = if hash(x as u32, y as u32) % 23 == 0 { 0x22272C } else { 0x15181B };
            g.set(x as i32, y as i32, Cell::new('·', c, bg));
        }
    }
    let title = "a s c i i   t a p e t a";
    let hint = "prawy przycisk myszy na ikonie w zasobniku  →  wczytaj obraz";
    let tw = title.chars().count() as i32 + 2;
    let cy = rows as i32 / 2 - 2;
    let clear = |g: &mut Grid, y: i32, w: i32| {
        let x0 = (cols as i32 - w) / 2 - 3;
        for x in x0..x0 + w + 6 {
            g.set(x, y, Cell::new(' ', 0, bg));
        }
    };
    for (dy, w) in [(0, tw), (1, tw), (2, tw), (3, hint.chars().count() as i32), (4, hint.chars().count() as i32)] {
        clear(&mut g, cy + dy, w);
    }
    let tx = (cols as i32 - tw) / 2;
    g.put_str(tx, cy, title, 0xE6E8EA, bg);
    g.set(tx + tw - 1, cy, Cell::new('_', 0x33FF66, bg));
    let line: String = std::iter::repeat('─').take(tw as usize).collect();
    g.put_str(tx, cy + 1, &line, 0x2A2F34, bg);
    let hx = (cols as i32 - hint.chars().count() as i32) / 2;
    g.put_str(hx, cy + 3, hint, 0x5C636A, bg);
    g
}

#[cfg(test)]
mod tests {
    #[test]
    fn welcome_fits_small_and_large() {
        let g = super::static_grid("welcome", 10, 5);
        assert_eq!(g.cells.len(), 50);
        let g = super::static_grid("welcome", 240, 70);
        assert!(g.cells.iter().any(|c| c.ch == '_'));
    }
}
