//! Silnik tapet animowanych.
//!
//! Każda tapeta to `Effect`, który w każdej klatce aktualizuje trwałą siatkę
//! znaków (`Grid`). Program porównuje siatkę z poprzednią klatką i rysuje
//! na ekranie **tylko zmienione komórki** – dlatego efekty, w których zmienia
//! się mało znaków (deszcz, gwiazdy, zegar), prawie nie zużywają procesora.
//!
//! Zasady dla efektów:
//! * siatka zwykle ma ok. 240×65 komórek (1080p, czcionka 14 px), ale musi
//!   działać od 8×4 do ok. 450×140 (4K, mała czcionka) – zawsze sprawdzaj granice
//!   (`Grid::set` robi to sam);
//! * komórka jest ok. 2× wyższa niż szersza – dla kół mnóż odległość w pionie
//!   przez `ASPECT`;
//! * cel wydajności: `step` < 1 ms dla 240×65; kolory kwantyzuj
//!   (np. `quant`), żeby niepotrzebnie nie "brudzić" komórek co klatkę;
//! * animacja ma zależeć od `cx.dt` (czasu), a nie od liczby klatek – FPS
//!   ustawia użytkownik (domyślnie 12).

use crate::color;
use crate::grid::{Cell, Grid};

mod algo;
mod code;
mod demo;
mod flora;
mod gadgets;
mod japan;
mod nature;
pub mod overlay;
mod space;
mod underwater;

/// Wysokość komórki / szerokość komórki (w przybliżeniu).
pub const ASPECT: f32 = 2.0;

// ---------------------------------------------------------------------------
// Interfejs efektu
// ---------------------------------------------------------------------------

/// Czas lokalny – dla zegarów.
#[derive(Clone, Copy, Debug, Default)]
pub struct Clock {
    pub h: u32,
    pub m: u32,
    pub s: u32,
    pub ms: u32,
}

pub struct Ctx {
    /// Sekundy od startu efektu.
    pub t: f32,
    /// Sekundy od poprzedniej klatki (zwykle 1/12 s).
    pub dt: f32,
    pub frame: u64,
    pub rng: Rng,
    pub clock: Clock,
}

/// Kolor elementu tapety, który użytkownik może zmienić w oknie „Kolory”.
#[derive(Clone, Copy, Debug)]
pub struct ColorSlot {
    /// Stały identyfikator (zapisywany w ustawieniach), np. "head".
    pub id: &'static str,
    /// Nazwa w oknie kolorów, np. "Głowa strumienia".
    pub name: &'static str,
    /// Kolor domyślny 0x00RRGGBB.
    pub default: u32,
}

pub trait Effect {
    /// Wywoływane na starcie i po każdej zmianie rozmiaru. Siatka jest
    /// wtedy wypełniona spacjami na czarnym tle.
    fn init(&mut self, g: &mut Grid, cx: &mut Ctx);
    /// Kolejna klatka: zaktualizuj komórki siatki.
    fn step(&mut self, g: &mut Grid, cx: &mut Ctx);
    /// `true`, jeśli obraz nigdy się nie zmienia (program nie musi się budzić).
    fn is_static(&self) -> bool {
        false
    }
    /// Kolory, które użytkownik może zmienić (kolejność = indeksy w `set_colors`).
    fn colors(&self) -> &'static [ColorSlot] {
        &[]
    }
    /// Ustawia kolory (w kolejności z `colors()`). Zawsze potem wołane jest `init`.
    fn set_colors(&mut self, _colors: &[u32]) {}
    /// Tylko dla tymczasowej zaślepki (tapeta jeszcze niegotowa).
    fn is_placeholder(&self) -> bool {
        false
    }
}

// ---------------------------------------------------------------------------
// Rejestr tapet
// ---------------------------------------------------------------------------

pub struct EffectInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub make: fn() -> Box<dyn Effect>,
}

pub const CAT_CODE: &str = "Kod i terminale";
pub const CAT_NATURE: &str = "Pogoda i natura";
pub const CAT_WATER: &str = "Pod wodą";
pub const CAT_SPACE: &str = "Kosmos";
pub const CAT_DEMO: &str = "Demoscena i geometria";
pub const CAT_ALGO: &str = "Algorytmy";
pub const CAT_GADGETS: &str = "Gadżety";
pub const CAT_FLORA: &str = "Kwiaty i ornamenty";
pub const CAT_JAPAN: &str = "Sakura i Japonia";

pub const CATEGORIES: &[&str] = &[CAT_FLORA, CAT_JAPAN, CAT_CODE, CAT_NATURE, CAT_WATER, CAT_SPACE, CAT_DEMO, CAT_ALGO, CAT_GADGETS];

macro_rules! fx {
    ($id:literal, $name:literal, $cat:expr, $f:path) => {
        EffectInfo { id: $id, name: $name, category: $cat, make: $f }
    };
}

pub const EFFECTS: &[EffectInfo] = &[
    fx!("matrix", "Matrix", CAT_CODE, code::matrix),
    fx!("matrix_katakana", "Matrix Katakana", CAT_CODE, code::matrix_katakana),
    fx!("red_alert", "Czerwony alarm", CAT_CODE, code::red_alert),
    fx!("binary_falls", "Binarny wodospad", CAT_CODE, code::binary_falls),
    fx!("amber_crt", "Bursztynowy CRT", CAT_CODE, code::amber_crt),
    fx!("hex_dump", "Hex dump", CAT_CODE, code::hex_dump),
    fx!("boot_log", "Boot log", CAT_CODE, code::boot_log),
    fx!("night_rain", "Deszcz nocą", CAT_NATURE, nature::night_rain),
    fx!("storm", "Burza", CAT_NATURE, nature::storm),
    fx!("blizzard", "Śnieżyca", CAT_NATURE, nature::blizzard),
    fx!("winter_calm", "Zimowa cisza", CAT_NATURE, nature::winter_calm),
    fx!("ocean", "Ocean", CAT_NATURE, nature::ocean),
    fx!("campfire", "Ognisko", CAT_NATURE, nature::campfire),
    fx!("meadow", "Łąka na wietrze", CAT_NATURE, nature::meadow),
    fx!("fireflies", "Świetliki", CAT_NATURE, nature::fireflies),
    fx!("fog", "Mgła", CAT_NATURE, nature::fog),
    fx!("autumn_leaves", "Jesienne liście", CAT_NATURE, nature::autumn_leaves),
    fx!("aquarium", "Akwarium", CAT_WATER, underwater::aquarium),
    fx!("bubbles", "Bąbelki", CAT_WATER, underwater::bubbles),
    fx!("jellyfish", "Meduzy", CAT_WATER, underwater::jellyfish),
    fx!("starry_sky", "Gwiaździste niebo", CAT_SPACE, space::starry_sky),
    fx!("hyperspace", "Hiperprzestrzeń", CAT_SPACE, space::hyperspace),
    fx!("meteor_shower", "Deszcz meteorów", CAT_SPACE, space::meteor_shower),
    fx!("galaxy", "Galaktyka spiralna", CAT_SPACE, space::galaxy),
    fx!("black_hole", "Czarna dziura", CAT_SPACE, space::black_hole),
    fx!("solar_system", "Układ planetarny", CAT_SPACE, space::solar_system),
    fx!("aurora", "Zorza polarna", CAT_SPACE, space::aurora),
    fx!("planet", "Obracająca się planeta", CAT_SPACE, space::planet),
    fx!("plasma", "Plazma", CAT_DEMO, demo::plasma),
    fx!("tunnel", "Tunel", CAT_DEMO, demo::tunnel),
    fx!("cube", "Wirujący sześcian", CAT_DEMO, demo::cube),
    fx!("donut", "Pączek 3D", CAT_DEMO, demo::donut),
    fx!("interference", "Fale interferencyjne", CAT_DEMO, demo::interference),
    fx!("spiral", "Hipnotyczna spirala", CAT_DEMO, demo::spiral),
    fx!("kaleidoscope", "Kalejdoskop", CAT_DEMO, demo::kaleidoscope),
    fx!("dna", "Helisa DNA", CAT_DEMO, demo::dna),
    fx!("oscilloscope", "Oscyloskop", CAT_DEMO, demo::oscilloscope),
    fx!("mandelbrot", "Fraktal Mandelbrota", CAT_DEMO, demo::mandelbrot),
    fx!("synthwave", "Synthwave", CAT_DEMO, demo::synthwave),
    fx!("lava_lamp", "Lampa lava", CAT_DEMO, demo::lava_lamp),
    fx!("life", "Gra w życie", CAT_ALGO, algo::life),
    fx!("rule30", "Reguła 30", CAT_ALGO, algo::rule30),
    fx!("maze", "Labirynt", CAT_ALGO, algo::maze),
    fx!("pipes", "Rury", CAT_ALGO, algo::pipes),
    fx!("vines", "Pnącza", CAT_ALGO, algo::vines),
    fx!("radar", "Radar", CAT_GADGETS, gadgets::radar),
    fx!("ekg", "EKG", CAT_GADGETS, gadgets::ekg),
    fx!("digital_clock", "Zegar cyfrowy", CAT_GADGETS, gadgets::digital_clock),
    fx!("analog_clock", "Zegar analogowy", CAT_GADGETS, gadgets::analog_clock),
    fx!("equalizer", "Equalizer", CAT_GADGETS, gadgets::equalizer),
    fx!("bloom", "Rozkwitający kwiat", CAT_FLORA, flora::bloom),
    fx!("halftone_blossoms", "Kwiaty wiśni w rastrze", CAT_FLORA, flora::halftone_blossoms),
    fx!("higanbana", "Pajęcze lilie", CAT_FLORA, flora::higanbana),
    fx!("rose_halftone", "Róża w rastrze", CAT_FLORA, flora::rose_halftone),
    fx!("lotus", "Lotos na wodzie", CAT_FLORA, flora::lotus),
    fx!("wisteria", "Glicynia", CAT_FLORA, flora::wisteria),
    fx!("dandelion", "Dmuchawiec", CAT_FLORA, flora::dandelion),
    fx!("butterflies", "Motyle", CAT_FLORA, flora::butterflies),
    fx!("sakura_tree", "Drzewo sakury", CAT_JAPAN, japan::sakura_tree),
    fx!("sakura_moon", "Sakura w pełni księżyca", CAT_JAPAN, japan::sakura_moon),
    fx!("katana_flowers", "Ostrze w kwiatach", CAT_JAPAN, japan::katana_flowers),
    fx!("koi_pond", "Staw z karpiami koi", CAT_JAPAN, japan::koi_pond),
    fx!("bamboo", "Bambusowy las", CAT_JAPAN, japan::bamboo),
    fx!("lanterns", "Lampiony na wodzie", CAT_JAPAN, japan::lanterns),
    fx!("torii_mist", "Brama torii we mgle", CAT_JAPAN, japan::torii_mist),
    fx!("paper_cranes", "Papierowe żurawie", CAT_JAPAN, japan::paper_cranes),
];

pub fn find(id: &str) -> Option<&'static EffectInfo> {
    EFFECTS.iter().find(|e| e.id == id)
}

/// Czy tapeta jest już gotowa (a nie tymczasową zaślepką).
pub fn is_ready(e: &EffectInfo) -> bool {
    !(e.make)().is_placeholder()
}

// ---------------------------------------------------------------------------
// Uruchamianie efektu
// ---------------------------------------------------------------------------

pub struct Runner {
    effect: Box<dyn Effect>,
    pub cx: Ctx,
    pub grid: Grid,
}

impl Runner {
    pub fn new(id: &str, cols: usize, rows: usize, seed: u64, clock: Clock) -> Option<Runner> {
        let info = find(id)?;
        Some(Self::with_effect((info.make)(), cols, rows, seed, clock))
    }

    pub fn with_effect(mut effect: Box<dyn Effect>, cols: usize, rows: usize, seed: u64, clock: Clock) -> Runner {
        let mut cx = Ctx { t: 0.0, dt: 1.0 / 12.0, frame: 0, rng: Rng::new(seed), clock };
        let mut grid = Grid::new(cols.max(1), rows.max(1), Cell::new(' ', 0xFFFFFF, 0));
        effect.init(&mut grid, &mut cx);
        Runner { effect, cx, grid }
    }

    pub fn is_static(&self) -> bool {
        self.effect.is_static()
    }

    pub fn colors(&self) -> &'static [ColorSlot] {
        self.effect.colors()
    }

    /// Nowe kolory: efekt rysuje się od nowa.
    pub fn recolor(&mut self, colors: &[u32]) {
        self.effect.set_colors(colors);
        self.grid.fill(Cell::new(' ', 0xFFFFFF, 0));
        self.effect.init(&mut self.grid, &mut self.cx);
    }

    /// Następna klatka po `dt` sekundach.
    pub fn step(&mut self, dt: f32, clock: Clock) {
        let dt = dt.clamp(0.0, 0.5);
        self.cx.dt = dt;
        self.cx.t += dt;
        self.cx.clock = clock;
        self.effect.step(&mut self.grid, &mut self.cx);
        self.cx.frame += 1;
    }
}

/// Nieruchomy kadr tapety animowanej (do trybu statycznego).
pub fn snapshot(id: &str, cols: usize, rows: usize, clock: Clock, colors: Option<&[u32]>) -> Option<Grid> {
    let mut r = Runner::new(id, cols, rows, 0x5EED, clock)?;
    if let Some(c) = colors {
        r.recolor(c);
    }
    for _ in 0..72 {
        r.step(1.0 / 12.0, clock);
    }
    Some(r.grid)
}

// ---------------------------------------------------------------------------
// Pomocnicze narzędzia dla efektów
// ---------------------------------------------------------------------------

/// Szybki generator liczb pseudolosowych (xorshift64*).
#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E3779B97F4A7C15) | 1)
    }
    #[inline]
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        (x.wrapping_mul(0x2545F4914F6CDD1D) >> 32) as u32
    }
    /// 0..1
    #[inline]
    pub fn f32(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 / (1u32 << 24) as f32
    }
    /// a..b
    #[inline]
    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f32()
    }
    /// 0..n-1 (n > 0)
    #[inline]
    pub fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next_u32() as usize) % n
        }
    }
    #[inline]
    pub fn chance(&mut self, p: f32) -> bool {
        self.f32() < p
    }
    pub fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len())]
    }
}

/// Deterministyczny "losowy" hash dwóch liczb (np. współrzędnych).
#[inline]
pub fn hash2(x: i32, y: i32) -> u32 {
    let mut h = (x as u32).wrapping_mul(374761393) ^ (y as u32).wrapping_mul(668265263);
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    h ^ (h >> 16)
}

/// Szum wartości 2D (gładki, 0..1).
pub fn noise2(x: f32, y: f32, seed: i32) -> f32 {
    let (xi, yi) = (x.floor() as i32, y.floor() as i32);
    let (xf, yf) = (x - x.floor(), y - y.floor());
    let s = |v: f32| v * v * (3.0 - 2.0 * v);
    let h = |a: i32, b: i32| (hash2(a.wrapping_add(seed.wrapping_mul(7919)), b) & 0xFFFF) as f32 / 65535.0;
    let (u, v) = (s(xf), s(yf));
    let a = h(xi, yi) + (h(xi + 1, yi) - h(xi, yi)) * u;
    let b = h(xi, yi + 1) + (h(xi + 1, yi + 1) - h(xi, yi + 1)) * u;
    a + (b - a) * v
}

/// Szum fraktalny (kilka warstw `noise2`), 0..1.
pub fn fbm(x: f32, y: f32, octaves: u32, seed: i32) -> f32 {
    let (mut sum, mut amp, mut freq, mut norm) = (0.0, 0.5, 1.0, 0.0);
    for i in 0..octaves {
        sum += noise2(x * freq, y * freq, seed + i as i32) * amp;
        norm += amp;
        amp *= 0.5;
        freq *= 2.0;
    }
    sum / norm
}

/// Zaokrągla wartość 0..1 do `levels` poziomów (mniej zmian = mniej rysowania).
#[inline]
pub fn quant(v: f32, levels: u32) -> f32 {
    let l = levels.max(2) as f32 - 1.0;
    (v.clamp(0.0, 1.0) * l).round() / l
}

/// Kolor z gradientu: `stops` = [(pozycja 0..1, kolor)], posortowane.
pub fn gradient(stops: &[(f32, u32)], t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    for w in stops.windows(2) {
        if t <= w[1].0 {
            let span = (w[1].0 - w[0].0).max(1e-6);
            return color::lerp(w[0].1, w[1].1, (t - w[0].0) / span);
        }
    }
    stops.last().map(|s| s.1).unwrap_or(0)
}

/// Znak z "rampy" jasności (np. " .:-=+*#%@") dla v = 0..1.
#[inline]
pub fn ramp(chars: &[char], v: f32) -> char {
    let i = (v.clamp(0.0, 1.0) * (chars.len() - 1) as f32).round() as usize;
    chars[i.min(chars.len() - 1)]
}

/// Linia (algorytm Bresenhama) z komórek.
pub fn line(g: &mut Grid, x0: i32, y0: i32, x1: i32, y1: i32, c: Cell) {
    let (dx, dy) = ((x1 - x0).abs(), -(y1 - y0).abs());
    let (sx, sy) = (if x0 < x1 { 1 } else { -1 }, if y0 < y1 { 1 } else { -1 });
    let (mut x, mut y, mut err) = (x0, y0, dx + dy);
    let mut guard = 0;
    loop {
        g.set(x, y, c);
        if (x == x1 && y == y1) || guard > 4000 {
            break;
        }
        guard += 1;
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x += sx;
        }
        if e2 <= dx {
            err += dx;
            y += sy;
        }
    }
}

/// Tekst wyśrodkowany w poziomie w wierszu `y`.
pub fn put_center(g: &mut Grid, y: i32, s: &str, fg: u32, bg: u32) {
    let x = (g.cols as i32 - s.chars().count() as i32) / 2;
    g.put_str(x, y, s, fg, bg);
}

/// Wypełnia całą siatkę spacjami w kolorze tła `bg`.
pub fn clear(g: &mut Grid, bg: u32) {
    g.fill(Cell::new(' ', bg, bg));
}

/// Tymczasowy efekt-zaślepka (pokazuje nazwę) – zastępowany prawdziwym.
#[allow(dead_code)]
pub(crate) struct Placeholder(pub &'static str);

impl Effect for Placeholder {
    fn init(&mut self, g: &mut Grid, _cx: &mut Ctx) {
        clear(g, 0x080808);
        put_center(g, g.rows as i32 / 2, self.0, 0x808080, 0x080808);
    }
    fn step(&mut self, _g: &mut Grid, _cx: &mut Ctx) {}
    fn is_placeholder(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Każda tapeta musi działać bez awarii na małych i dużych siatkach.
    #[test]
    fn all_effects_run_on_all_sizes() {
        assert_eq!(EFFECTS.len(), 66);
        for info in EFFECTS {
            for &(c, r) in &[(8usize, 4usize), (80, 24), (240, 65), (450, 140)] {
                let mut run = Runner::new(info.id, c, r, 1, Clock { h: 10, m: 8, s: 30, ms: 0 }).unwrap();
                for i in 0..150u32 {
                    let clock = Clock { h: 10, m: 8, s: (30 + i / 12) % 60, ms: 0 };
                    run.step(if i % 50 == 49 { 0.4 } else { 1.0 / 12.0 }, clock);
                }
                assert_eq!(run.grid.cells.len(), c * r, "{}", info.id);
            }
        }
    }

    /// Kolory: identyfikatory unikalne, a zmiana kolorów nie psuje efektu.
    #[test]
    fn color_slots_valid() {
        for info in EFFECTS {
            let e = (info.make)();
            let slots = e.colors();
            for (i, a) in slots.iter().enumerate() {
                assert!(slots[i + 1..].iter().all(|b| b.id != a.id), "{}: powtórzony kolor {}", info.id, a.id);
            }
            let mut run = Runner::new(info.id, 60, 20, 1, Clock::default()).unwrap();
            let custom: Vec<u32> = slots.iter().map(|s| s.default ^ 0x00FF00).collect();
            run.recolor(&custom);
            for _ in 0..30 {
                run.step(1.0 / 12.0, Clock::default());
            }
        }
    }

    #[test]
    fn ids_unique() {
        for (i, a) in EFFECTS.iter().enumerate() {
            for b in &EFFECTS[i + 1..] {
                assert_ne!(a.id, b.id);
            }
        }
    }
}
