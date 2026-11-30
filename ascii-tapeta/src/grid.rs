//! Siatka komórek znakowych – wspólny format dla wszystkich źródeł tapet
//! (obrazy, pliki .txt, GIF-y i efekty animowane).

/// Jedna komórka: znak + kolor znaku + kolor tła (0x00RRGGBB).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cell {
    pub ch: char,
    pub fg: u32,
    pub bg: u32,
}

impl Cell {
    pub const fn new(ch: char, fg: u32, bg: u32) -> Self {
        Cell { ch, fg, bg }
    }
}

#[derive(Clone, Debug)]
pub struct Grid {
    pub cols: usize,
    pub rows: usize,
    pub cells: Vec<Cell>,
}

impl Grid {
    pub fn new(cols: usize, rows: usize, fill: Cell) -> Self {
        Grid { cols, rows, cells: vec![fill; cols * rows] }
    }

    #[inline]
    pub fn get(&self, x: usize, y: usize) -> Cell {
        self.cells[y * self.cols + x]
    }

    #[inline]
    pub fn set(&mut self, x: i32, y: i32, c: Cell) {
        if x >= 0 && y >= 0 && (x as usize) < self.cols && (y as usize) < self.rows {
            self.cells[y as usize * self.cols + x as usize] = c;
        }
    }

    #[inline]
    pub fn row(&self, y: usize) -> &[Cell] {
        &self.cells[y * self.cols..(y + 1) * self.cols]
    }

    pub fn fill(&mut self, c: Cell) {
        self.cells.iter_mut().for_each(|x| *x = c);
    }

    /// Wpisuje tekst od pozycji (x, y); znaki poza siatką są pomijane.
    pub fn put_str(&mut self, x: i32, y: i32, s: &str, fg: u32, bg: u32) {
        for (i, ch) in s.chars().enumerate() {
            self.set(x + i as i32, y, Cell::new(ch, fg, bg));
        }
    }
}
