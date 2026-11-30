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

const BANNER: &[&str] = &[
    r"    _             _ _ _____                _        ",
    r"   / \   ___  ___(_|_)_   _|_ _ _ __   ___| |_ __ _ ",
    r"  / _ \ / __|/ __| | | | |/ _` | '_ \ / _ \ __/ _` |",
    r" / ___ \\__ \ (__| | | | | (_| | |_) |  __/ || (_| |",
    r"/_/   \_\___/\___|_|_| |_|\__,_| .__/ \___|\__\__,_|",
    r"                               |_|                  ",
];

const TEXT: &[(&str, u32)] = &[
    ("Tapeta ASCII działa!", 0xFFFFFF),
    ("", 0),
    ("1. Kliknij PRAWYM przyciskiem myszy ikonę AsciiTapeta w zasobniku", 0xC8D0C8),
    ("   (prawy dolny róg ekranu, obok zegara – czasem ukryta pod strzałką ^).", 0x8A948A),
    ("2. Wybierz „Wczytaj obraz / GIF / TXT…” i wskaż swój plik.", 0xC8D0C8),
    ("", 0),
    ("Możesz też przeciągnąć obraz albo plik .txt na plik AsciiTapeta.exe.", 0x8A948A),
    ("„Wyjście” w menu przywraca Twoją poprzednią tapetę.", 0x8A948A),
];

fn hash(x: u32, y: u32) -> u32 {
    let mut h = x.wrapping_mul(374761393) ^ y.wrapping_mul(668265263);
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    h ^ (h >> 16)
}

fn welcome(cols: usize, rows: usize) -> Grid {
    let bg = 0x050805;
    let mut g = Grid::new(cols, rows, Cell::new(' ', 0x1A4D26, bg));
    // Delikatne tło: rzadkie, przygaszone znaki "deszczu".
    const RAIN: &[char] = &['0', '1', '7', ':', '.', '=', '*', '+', '<', '>', 'ｱ', 'ｶ', 'ﾂ', 'ﾐ'];
    for y in 0..rows {
        for x in 0..cols {
            let h = hash(x as u32, y as u32);
            let col = hash(x as u32, 9999);
            // Kolumny o różnej gęstości, jaśniejsze w dół – jak zastygły deszcz.
            if col % 3 == 0 && h % 5 < 2 {
                let fade = ((y as u32 + col % 17) % 23) as f32 / 23.0;
                let c = crate::color::lerp(0x061A0B, 0x1F7A3A, fade * fade);
                g.set(x as i32, y as i32, Cell::new(RAIN[(h >> 8) as usize % RAIN.len()], c, bg));
            }
        }
    }
    let banner_w = BANNER.iter().map(|l| l.chars().count()).max().unwrap_or(0);
    let text_w = TEXT.iter().map(|l| l.0.chars().count()).max().unwrap_or(0);
    let inner_w = banner_w.max(text_w) + 6;
    let inner_h = BANNER.len() + TEXT.len() + 5;
    let box_w = inner_w as i32 + 2;
    let box_h = inner_h as i32 + 2;
    let x0 = (cols as i32 - box_w) / 2;
    let y0 = (rows as i32 - box_h) / 2;
    let frame = 0x2EE66B;
    let panel = 0x020402;
    for y in 0..box_h {
        for x in 0..box_w {
            let ch = match (x, y) {
                (0, 0) => '╔',
                (x, 0) if x == box_w - 1 => '╗',
                (0, y) if y == box_h - 1 => '╚',
                (x, y) if x == box_w - 1 && y == box_h - 1 => '╝',
                (_, 0) => '═',
                (_, y) if y == box_h - 1 => '═',
                (0, _) => '║',
                (x, _) if x == box_w - 1 => '║',
                _ => ' ',
            };
            g.set(x0 + x, y0 + y, Cell::new(ch, frame, panel));
        }
    }
    let bx = x0 + (box_w - banner_w as i32) / 2;
    for (i, l) in BANNER.iter().enumerate() {
        let c = crate::color::lerp(0x7CFFA0, 0x22C55E, i as f32 / BANNER.len() as f32);
        g.put_str(bx, y0 + 2 + i as i32, l, c, panel);
    }
    let ty = y0 + 3 + BANNER.len() as i32 + 1;
    let tx = x0 + 4;
    for (i, (l, c)) in TEXT.iter().enumerate() {
        g.put_str(tx, ty + i as i32, l, *c, panel);
    }
    g
}

#[cfg(test)]
mod tests {
    #[test]
    fn welcome_fits_small_and_large() {
        let g = super::static_grid("welcome", 10, 5);
        assert_eq!(g.cells.len(), 50);
        let g = super::static_grid("welcome", 240, 70);
        assert!(g.cells.iter().any(|c| c.ch == '╔'));
    }
}
