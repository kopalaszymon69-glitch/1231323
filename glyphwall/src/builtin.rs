//! Wbudowane tapety: ekran powitalny + 50 tapet animowanych (`effects`).

use crate::effects::{self, Clock, Ctx, Effect};
use crate::grid::{Cell, Grid};

pub struct BuiltinInfo {
    pub id: &'static str,
    pub name: &'static str,
}

pub const BUILTINS: &[BuiltinInfo] = &[BuiltinInfo { id: "welcome", name: "Glyphwall (ekran powitalny)" }];

pub fn name_of(id: &str) -> &'static str {
    if let Some(e) = effects::find(id) {
        return e.name;
    }
    BUILTINS.iter().find(|b| b.id == id).map(|b| b.name).unwrap_or("Glyphwall")
}

/// Statyczny obraz wbudowanej tapety (dla tapet animowanych – jeden kadr
/// z kolorami `colors` w kolejności z `Effect::colors`, jeśli podane).
pub fn static_grid(id: &str, cols: usize, rows: usize, clock: Clock, colors: Option<&[u32]>) -> Grid {
    effects::snapshot(id, cols, rows, clock, colors).unwrap_or_else(|| welcome(cols, rows).0)
}

/// Animowana wersja wbudowanej tapety.
pub fn effect(id: &str) -> Box<dyn Effect> {
    match effects::find(id) {
        Some(e) => (e.make)(),
        None => Box::new(Welcome { cursor: (0, 0), t: 0.0, on: true }),
    }
}

/// Ekran powitalny z migającym kursorem (2 zmiany komórki na sekundę).
struct Welcome {
    cursor: (i32, i32),
    t: f32,
    on: bool,
}

impl Effect for Welcome {
    fn init(&mut self, g: &mut Grid, _cx: &mut Ctx) {
        let (w, cur) = welcome(g.cols, g.rows);
        g.cells.copy_from_slice(&w.cells);
        self.cursor = cur;
        self.on = true;
        self.t = 0.0;
    }
    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        self.t += cx.dt;
        let on = (self.t / 0.6) as u32 % 2 == 0;
        if on != self.on {
            self.on = on;
            g.set(self.cursor.0, self.cursor.1, Cell::new(if on { '_' } else { ' ' }, 0x33FF66, 0x0C0E10));
        }
    }
}

fn hash(x: u32, y: u32) -> u32 {
    let mut h = x.wrapping_mul(374761393) ^ y.wrapping_mul(668265263);
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    h ^ (h >> 16)
}

/// Minimalistyczny ekran powitalny: ciemne tło z delikatną siatką kropek,
/// nazwa programu z zielonym kursorem i cienka linia.
fn welcome(cols: usize, rows: usize) -> (Grid, (i32, i32)) {
    let bg = 0x0C0E10;
    let mut g = Grid::new(cols, rows, Cell::new(' ', 0x000000, bg));
    // Siatka kropek – ledwo widoczna faktura.
    for y in (1..rows).step_by(3) {
        for x in (2..cols).step_by(6) {
            let c = if hash(x as u32, y as u32) % 23 == 0 { 0x22272C } else { 0x15181B };
            g.set(x as i32, y as i32, Cell::new('·', c, bg));
        }
    }
    let title = "g l y p h w a l l";
    let tw = title.chars().count() as i32 + 2;
    let tx = (cols as i32 - tw) / 2;
    let cy = rows as i32 / 2 - 1;
    // Wolne miejsce wokół napisu (bez kropek).
    for y in cy - 1..cy + 3 {
        for x in tx - 3..tx + tw + 3 {
            g.set(x, y, Cell::new(' ', 0, bg));
        }
    }
    g.put_str(tx, cy, title, 0xE6E8EA, bg);
    g.set(tx + tw - 1, cy, Cell::new('_', 0x33FF66, bg));
    let line: String = std::iter::repeat('─').take(tw as usize).collect();
    g.put_str(tx, cy + 1, &line, 0x2A2F34, bg);
    (g, (tx + tw - 1, cy))
}

#[cfg(test)]
mod tests {
    #[test]
    fn welcome_fits_small_and_large() {
        let g = super::static_grid("welcome", 10, 5, Default::default(), None);
        assert_eq!(g.cells.len(), 50);
        let g = super::static_grid("welcome", 240, 70, Default::default(), None);
        assert!(g.cells.iter().any(|c| c.ch == '_'));
    }
}
