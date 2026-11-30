//! Tapety: Gadżety.

use super::code::{copy_colors, slot_defaults};
use super::*;
use std::f32::consts::TAU;

pub fn radar() -> Box<dyn Effect> {
    Box::new(Radar::new())
}

pub fn ekg() -> Box<dyn Effect> {
    Box::new(Ekg::new())
}

pub fn digital_clock() -> Box<dyn Effect> {
    Box::new(DigiClock::new())
}

pub fn analog_clock() -> Box<dyn Effect> {
    Box::new(Analog::new())
}

pub fn equalizer() -> Box<dyn Effect> {
    Box::new(Equalizer::new())
}

/// Znacznik komórki do przerysowania.
const DIRTY: u8 = 255;

/// Punkt na okręgu o promieniu `r` (w szerokościach komórki) pod kątem `a`
/// (0 = góra, zgodnie ze wskazówkami zegara), z korektą proporcji komórki.
#[inline]
fn polar(cx: f32, cy: f32, a: f32, r: f32) -> (f32, f32) {
    (cx + a.sin() * r, cy - a.cos() * r / ASPECT)
}

// ===========================================================================
// Cyfry 7-segmentowe z bloków ▀ ▄ █
// ===========================================================================
//
// "Piksel" = 1 kolumna × pół wiersza, czyli prawie kwadrat. Cyfra ma segmenty
// grubości `t` i długości `l` pikseli; narożniki zostają puste, co daje
// klasyczny wygląd wyświetlacza.

/// Segmenty cyfr 0–9 (bity: a, b, c, d, e, f, g).
const SEG: [u8; 10] = [0x3F, 0x06, 0x5B, 0x4F, 0x66, 0x6D, 0x7D, 0x07, 0x7F, 0x6F];

/// Numer segmentu zawierającego piksel (px, py).
fn seg_at(px: i32, py: i32, t: i32, l: i32) -> Option<u32> {
    let mid = t + l;
    if px >= t && px < t + l {
        return if py >= 0 && py < t {
            Some(0)
        } else if py >= mid && py < mid + t {
            Some(6)
        } else if py >= 2 * mid && py < 2 * mid + t {
            Some(3)
        } else {
            None
        };
    }
    let left = px >= 0 && px < t;
    let right = px >= t + l && px < l + 2 * t;
    let upper = py >= t && py < mid;
    let lower = py >= mid + t && py < 2 * mid;
    match (left, right, upper, lower) {
        (true, _, true, _) => Some(5),
        (true, _, _, true) => Some(4),
        (_, true, true, _) => Some(1),
        (_, true, _, true) => Some(2),
        _ => None,
    }
}

/// Komórka złożona z dwóch pikseli (górny, dolny).
fn half_cell(top: u32, bot: u32, bg: u32) -> Cell {
    if top == bot {
        if top == bg {
            Cell::new(' ', bg, bg)
        } else {
            Cell::new('█', top, top)
        }
    } else if bot == bg {
        Cell::new('▀', top, bg)
    } else if top == bg {
        Cell::new('▄', bot, bg)
    } else {
        Cell::new('▀', top, bot)
    }
}

/// Rozmiar cyfry w komórkach (szer., wys.).
fn seg_size(t: i32, l: i32) -> (i32, i32) {
    (l + 2 * t, (2 * l + 3 * t + 1) / 2)
}

/// Kolory wyświetlacza: świecący segment, wygaszony segment ("duch"), tło.
#[derive(Clone, Copy)]
struct SegColors {
    on: u32,
    ghost: u32,
    bg: u32,
}

/// Rysuje cyfrę; (x, y) – lewy górny róg w komórkach.
fn seg_digit(g: &mut Grid, x: i32, y: i32, d: u8, t: i32, l: i32, c: SegColors) {
    let mask = SEG[(d % 10) as usize];
    let (w, h) = seg_size(t, l);
    let px = |px: i32, py: i32| match seg_at(px, py, t, l) {
        Some(s) if mask & (1 << s) != 0 => c.on,
        Some(_) => c.ghost,
        None => c.bg,
    };
    for cy in 0..h {
        for cx in 0..w {
            g.set(x + cx, y + cy, half_cell(px(cx, 2 * cy), px(cx, 2 * cy + 1), c.bg));
        }
    }
}

/// Dwukropek o grubości `t` pasujący do cyfry (t, l).
fn seg_colon(g: &mut Grid, x: i32, y: i32, t: i32, l: i32, lit: bool, c: SegColors) {
    let (_, h) = seg_size(t, l);
    let col = if lit { c.on } else { c.ghost };
    let a0 = t + (l - t) / 2;
    let b0 = 2 * t + l + (l - t) / 2;
    let px = |py: i32| if (py >= a0 && py < a0 + t) || (py >= b0 && py < b0 + t) { col } else { c.bg };
    for cy in 0..h {
        for cx in 0..t {
            g.set(x + cx, y + cy, half_cell(px(2 * cy), px(2 * cy + 1), c.bg));
        }
    }
}

// ===========================================================================
// Radar
// ===========================================================================

const RD_COLORS: &[ColorSlot] = &[
    ColorSlot { id: "sweep", name: "Sweep line", default: 0x176A2E },
    ColorSlot { id: "echo", name: "Echoes", default: 0xC4FCCE },
    ColorSlot { id: "grid", name: "Grid", default: 0x2E8040 },
    ColorSlot { id: "text", name: "Labels", default: 0x2A6A36 },
    ColorSlot { id: "bg", name: "Background", default: 0x020503 },
];

/// Kolory radaru wyliczone ze slotów.
#[derive(Clone, Copy, Default)]
struct RdPal {
    bg: u32,
    /// tarcza – tło z odrobiną koloru siatki
    face: u32,
    text: u32,
    grid: u32,
    /// wewnętrzne pierścienie i krzyż – przygaszona siatka
    inner: u32,
    cross: u32,
    /// rozjaśnienie siatki w poświacie skanu
    hi: u32,
    /// echa od najsłabszego do najjaśniejszego
    blip: [u32; 5],
}

impl RdPal {
    fn new(c: &[u32; 5]) -> RdPal {
        // c[0] (linia skanu) służy do poświaty – liczonej w `Radar::init`
        let (echo, grid, text, bg) = (c[1], c[2], c[3], c[4]);
        let face = color::lerp(bg, grid, 0.043);
        RdPal {
            bg,
            face,
            text,
            grid,
            inner: color::lerp(face, grid, 0.62),
            cross: color::lerp(face, grid, 0.53),
            hi: color::lerp(grid, echo, 0.6),
            blip: [color::lerp(face, grid, 0.77), grid, color::lerp(grid, echo, 0.29), color::lerp(grid, echo, 0.68), echo],
        }
    }
}
/// Poziomy poświaty za linią skanu.
const RD_GL: usize = 5;
/// Szerokość poświaty (radiany).
const RD_GLOW: f32 = 1.5;
/// Czas jednego obrotu (s).
const RD_PERIOD: f32 = 7.5;
const RD_BLIPS: usize = 10;

#[derive(Clone, Copy)]
struct RCell {
    k: u32,
    th: f32,
    base: Cell,
    lvl: u8,
}

#[derive(Clone, Copy, Default)]
struct Blip {
    /// Prawdziwa pozycja względem środka (szerokości komórki).
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    /// Moment ostatniego "oświetlenia" przez skan.
    hit: f32,
    /// Ile jeszcze obrotów pożyje.
    life: u8,
    /// Indeks komórki (w `cells`), w której blip jest pokazany; -1 = brak.
    ri: i32,
}

struct Radar {
    col: [u32; 5],
    p: RdPal,
    cols: usize,
    rows: usize,
    cx: f32,
    cy: f32,
    rad: f32,
    cells: Vec<RCell>,
    map: Vec<i32>,
    blips: [Blip; RD_BLIPS],
    ang: f32,
    glow_bg: [u32; RD_GL + 1],
    shown: i32,
}

impl Radar {
    fn new() -> Radar {
        Radar {
            col: slot_defaults(RD_COLORS),
            p: RdPal::default(),
            cols: 0,
            rows: 0,
            cx: 0.0,
            cy: 0.0,
            rad: 1.0,
            cells: Vec::new(),
            map: Vec::new(),
            blips: [Blip::default(); RD_BLIPS],
            ang: 0.0,
            glow_bg: [0; RD_GL + 1],
            shown: -1,
        }
    }

    fn spawn(&self, b: &mut Blip, rng: &mut Rng, t: f32) {
        let r = self.rad * rng.range(0.03, 0.8).sqrt();
        let a = rng.range(0.0, TAU);
        let (s, d) = (rng.range(0.3, 1.4), rng.range(0.0, TAU));
        *b = Blip {
            x: a.sin() * r,
            y: -a.cos() * r,
            vx: d.sin() * s,
            vy: -d.cos() * s,
            hit: t - 100.0,
            life: 3 + rng.below(10) as u8,
            ri: b.ri,
        };
    }

    /// Indeks komórki radaru dla pozycji blipu.
    fn cell_of(&self, b: &Blip) -> i32 {
        let x = (self.cx + b.x).round() as i32;
        let y = (self.cy + b.y / ASPECT).round() as i32;
        if x < 0 || y < 0 || x as usize >= self.cols || y as usize >= self.rows {
            return -1;
        }
        self.map[y as usize * self.cols + x as usize]
    }

    fn mark(&mut self, ri: i32) {
        if ri >= 0 {
            self.cells[ri as usize].lvl = DIRTY;
        }
    }
}

impl Effect for Radar {
    fn colors(&self) -> &'static [ColorSlot] {
        RD_COLORS
    }

    fn set_colors(&mut self, colors: &[u32]) {
        copy_colors(&mut self.col, colors);
    }

    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        self.p = RdPal::new(&self.col);
        let pal = self.p;
        let (cols, rows) = (g.cols, g.rows);
        self.cols = cols;
        self.rows = rows;
        self.cx = (cols as f32 - 1.0) / 2.0;
        self.cy = (rows as f32 - 1.0) / 2.0;
        self.rad = (cols as f32 / 2.0 - 6.0).min((rows as f32 / 2.0 - 1.5) * ASPECT).max(1.5);
        for l in 0..=RD_GL {
            let v = l as f32 / RD_GL as f32;
            let (face, sweep) = (pal.face, self.col[0]);
            let stops = [(0.0, face), (0.4, color::lerp(face, sweep, 0.32)), (0.8, color::lerp(face, sweep, 0.61)), (1.0, sweep)];
            self.glow_bg[l] = gradient(&stops, v);
        }
        clear(g, pal.bg);
        // Tło tarczy: pierścienie i krzyż z kropek (rozmieszczonych równomiernie
        // na ekranie mimo prostokątnych komórek).
        let n = cols * rows;
        let mut base = vec![Cell::new(' ', pal.face, pal.face); n];
        let mark = |x: f32, y: f32, ch: char, fg: u32, base: &mut Vec<Cell>| {
            let (x, y) = (x.round() as i32, y.round() as i32);
            if x >= 0 && y >= 0 && (x as usize) < cols && (y as usize) < rows {
                base[y as usize * cols + x as usize] = Cell::new(ch, fg, pal.face);
            }
        };
        for (i, &fr) in [0.25f32, 0.5, 0.75, 1.0].iter().enumerate() {
            let r = self.rad * fr;
            let outer = i == 3;
            // odstęp 2 lub 4 szerokości komórki = co 1 lub 2 wiersze w pionie
            let step = if outer { 2.0 } else { 4.0 };
            let cnt = ((TAU * r / step).ceil() as usize).max(8);
            for j in 0..cnt {
                let (x, y) = polar(self.cx, self.cy, j as f32 * TAU / cnt as f32, r);
                mark(x, y, if outer { '•' } else { '·' }, if outer { pal.grid } else { pal.inner }, &mut base);
            }
        }
        let mut d = 2.0;
        while d < self.rad - 1.0 {
            for a in [0.0, TAU / 4.0, TAU / 2.0, TAU * 0.75] {
                let (x, y) = polar(self.cx, self.cy, a, d);
                mark(x, y, '·', pal.cross, &mut base);
            }
            d += 2.0;
        }
        mark(self.cx, self.cy, '+', pal.grid, &mut base);
        // Komórki wewnątrz koła
        self.cells.clear();
        self.map = vec![-1; n];
        for y in 0..rows {
            for x in 0..cols {
                let dx = x as f32 - self.cx;
                let dy = (y as f32 - self.cy) * ASPECT;
                if (dx * dx + dy * dy).sqrt() > self.rad + 0.6 {
                    continue;
                }
                let k = y * cols + x;
                self.map[k] = self.cells.len() as i32;
                self.cells.push(RCell { k: k as u32, th: dx.atan2(-dy).rem_euclid(TAU), base: base[k], lvl: DIRTY });
            }
        }
        // Namiary wokół tarczy
        let ry = self.rad / ASPECT;
        if rows >= 12 && cols >= 40 {
            put_center(g, (self.cy - ry).round() as i32 - 1, "000", pal.text, pal.bg);
            put_center(g, (self.cy + ry).round() as i32 + 1, "180", pal.text, pal.bg);
            g.put_str((self.cx + self.rad).round() as i32 + 2, self.cy.round() as i32, "090", pal.text, pal.bg);
            g.put_str((self.cx - self.rad).round() as i32 - 4, self.cy.round() as i32, "270", pal.text, pal.bg);
            g.put_str(2, 1, "PPI   40 NM", pal.text, pal.bg);
            g.put_str(2, 2, "SWEEP  8 RPM", pal.text, pal.bg);
        }
        self.shown = -1;
        self.ang = 0.0;
        let t = cx.t;
        for i in 0..RD_BLIPS {
            let mut b = self.blips[i];
            b.ri = -1;
            self.spawn(&mut b, &mut cx.rng, t);
            self.blips[i] = b;
        }
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        if g.cols != self.cols || g.rows != self.rows {
            self.init(g, cx);
            return;
        }
        let t = cx.t;
        let prev = self.ang;
        self.ang = (self.ang + cx.dt * TAU / RD_PERIOD).rem_euclid(TAU);
        let swept = (self.ang - prev).rem_euclid(TAU);

        // 1. Echa: ruch, oświetlenie przez skan, wygasanie.
        let mut visible = 0;
        for i in 0..RD_BLIPS {
            let mut b = self.blips[i];
            b.x += b.vx * cx.dt;
            b.y += b.vy * cx.dt;
            let r = (b.x * b.x + b.y * b.y).sqrt();
            let th = b.x.atan2(-b.y).rem_euclid(TAU);
            if (self.ang - th).rem_euclid(TAU) <= swept {
                // skan właśnie przeszedł – echo pokazuje się w nowym miejscu
                if b.life == 0 || r > self.rad * 0.95 {
                    let old = b.ri;
                    self.spawn(&mut b, &mut cx.rng, t);
                    b.ri = old;
                } else {
                    b.life -= 1;
                    b.hit = t;
                    let ri = self.cell_of(&b);
                    if ri != b.ri {
                        self.mark(b.ri);
                    }
                    b.ri = ri;
                }
            }
            if b.ri >= 0 && t - b.hit > RD_PERIOD * 0.85 {
                self.mark(b.ri);
                b.ri = -1;
            }
            if b.ri >= 0 {
                visible += 1;
            }
            self.blips[i] = b;
        }

        // 2. Poświata za linią skanu (tylko zmienione poziomy).
        for rc in self.cells.iter_mut() {
            let d = (self.ang - rc.th).rem_euclid(TAU);
            let l = if d < RD_GLOW { ((1.0 - d / RD_GLOW).powi(3) * RD_GL as f32).ceil() as u8 } else { 0 };
            if l == rc.lvl {
                continue;
            }
            rc.lvl = l;
            let bg = self.glow_bg[l as usize];
            let fg = if rc.base.ch == ' ' { bg } else { color::lerp(rc.base.fg, self.p.hi, l as f32 / RD_GL as f32 * 0.6) };
            g.cells[rc.k as usize] = Cell::new(rc.base.ch, fg, bg);
        }

        // 3. Echa na wierzchu.
        const BLIP_CH: [char; 5] = ['·', '•', '•', '●', '●'];
        for b in &self.blips {
            if b.ri < 0 {
                continue;
            }
            let age = t - b.hit;
            let v = (-age / 2.4).exp();
            let l = ((v * 5.0).ceil() as usize).clamp(1, 5) - 1;
            let k = self.cells[b.ri as usize].k as usize;
            let bg = g.cells[k].bg;
            g.cells[k] = Cell::new(BLIP_CH[l], self.p.blip[l], bg);
        }

        // Licznik śledzonych ech (zmienia się rzadko).
        if visible != self.shown && self.rows >= 12 && self.cols >= 40 {
            self.shown = visible;
            let y = self.rows as i32 - 2;
            g.put_str(2, y, "TRK ", self.p.text, self.p.bg);
            g.set(6, y, Cell::new((b'0' + (visible / 10) as u8) as char, self.p.text, self.p.bg));
            g.set(7, y, Cell::new((b'0' + (visible % 10) as u8) as char, self.p.text, self.p.bg));
        }
    }
}

// ===========================================================================
// EKG
// ===========================================================================

const EK_COLORS: &[ColorSlot] = &[
    ColorSlot { id: "trace", name: "ECG trace", default: 0x34B454 },
    ColorSlot { id: "head", name: "Trace head", default: 0xB4FCC4 },
    ColorSlot { id: "grid", name: "Grid", default: 0x0C2414 },
    ColorSlot { id: "spo2", name: "SpO2 reading", default: 0x4AA8B8 },
    ColorSlot { id: "bg", name: "Background", default: 0x020604 },
];
/// Ile kolumn za głowicą jeszcze się rozjaśnia.
const EK_TRAIL: usize = 8;

/// Kolory monitora wyliczone ze slotów.
#[derive(Clone, Copy, Default)]
struct EkPal {
    trace: u32,
    head: u32,
    grid: u32,
    spo2: u32,
    bg: u32,
    /// opisy (HR, bpm, NIBP)
    dim: u32,
    /// linia oddzielająca panel
    sep: u32,
    /// wygaszone segmenty cyfr HR i SpO2
    ghost: u32,
    spo2_ghost: u32,
    spo2_label: u32,
    /// poświata za głowicą: od głowicy do koloru śladu
    trail: [u32; EK_TRAIL + 1],
}

impl EkPal {
    fn new(c: &[u32; 5]) -> EkPal {
        let (trace, head, grid, spo2, bg) = (c[0], c[1], c[2], c[3], c[4]);
        let mut trail = [trace; EK_TRAIL + 1];
        for (a, t) in trail.iter_mut().enumerate() {
            *t = color::lerp(head, trace, a as f32 / EK_TRAIL as f32);
        }
        EkPal {
            trace,
            head,
            grid,
            spo2,
            bg,
            dim: color::lerp(bg, trace, 0.59),
            sep: color::lerp(grid, trace, 0.045),
            ghost: color::lerp(bg, trace, 0.082),
            spo2_ghost: color::lerp(bg, spo2, 0.096),
            spo2_label: color::lerp(bg, spo2, 0.615),
            trail,
        }
    }
}

/// Cyfry panelu (grubość, długość segmentu) i szerokość panelu.
fn ekg_panel(rows: usize) -> (i32, i32, usize) {
    let (t, l) = if rows >= 40 { (2, 4) } else { (1, 3) };
    let (w, _) = seg_size(t, l);
    (t, l, (3 * (w + 1) + 4) as usize)
}

/// Krzywa PQRST dla fazy uderzenia 0..1 (amplituda R = 1).
fn ecg(p: f32) -> f32 {
    let gs = |m: f32, s: f32| {
        let d = (p - m) / s;
        (-0.5 * d * d).exp()
    };
    0.12 * gs(0.10, 0.025) - 0.10 * gs(0.215, 0.010) + gs(0.235, 0.011) - 0.24 * gs(0.255, 0.011) + 0.30 * gs(0.46, 0.045)
}

struct Ekg {
    col: [u32; 5],
    p: EkPal,
    cols: usize,
    rows: usize,
    /// Szerokość obszaru wykresu (reszta to panel z odczytami).
    tw: usize,
    base: f32,
    amp: f32,
    /// Szybkość przesuwu (kolumny/s).
    v: f32,
    /// Pozycja głowicy (łączna liczba kolumn, ułamkowo).
    head: f32,
    /// Ile kolumn już narysowano.
    done: u64,
    py: i32,
    phase: f32,
    beat: f32,
    bpm: f32,
    target: f32,
    spo2: i32,
    spo2_t: f32,
    shown: (i32, i32),
    /// Zakres wierszy śladu w każdej kolumnie (min, max); min > max = pusto.
    span: Vec<(i16, i16)>,
    bgc: Vec<Cell>,
}

impl Ekg {
    fn new() -> Ekg {
        Ekg {
            col: slot_defaults(EK_COLORS),
            p: EkPal::default(),
            cols: 0,
            rows: 0,
            tw: 0,
            base: 0.0,
            amp: 0.0,
            v: 1.0,
            head: 0.0,
            done: 0,
            py: 0,
            phase: 0.0,
            beat: 0.85,
            bpm: 70.0,
            target: 70.0,
            spo2: 98,
            spo2_t: 0.0,
            shown: (-1, -1),
            span: Vec::new(),
            bgc: Vec::new(),
        }
    }

    fn recolor(&self, g: &mut Grid, c: usize, fg: u32) {
        let (a, b) = self.span[c];
        for y in a.max(0)..=b {
            g.cells[y as usize * self.cols + c].fg = fg;
        }
    }

    /// Rysuje kolejną kolumnę śladu.
    fn column(&mut self, g: &mut Grid, rng: &mut Rng) {
        let tw = self.tw;
        let c = (self.done % tw as u64) as usize;
        // gumka przed głowicą
        let gap = (tw / 25).clamp(2, 12).min(tw.saturating_sub(1));
        let e = (c + gap) % tw;
        let (a, b) = self.span[e];
        for y in a.max(0)..=b {
            let k = y as usize * self.cols + e;
            g.cells[k] = self.bgc[k];
        }
        self.span[e] = (1, 0);
        // wartość krzywej: największe wychylenie w obrębie kolumny
        let dp = 1.0 / (self.v * self.beat);
        let mut best = 0.0f32;
        for s in 0..4 {
            let a = ecg(self.phase + dp * (s as f32 + 0.5) / 4.0);
            if a.abs() > best.abs() {
                best = a;
            }
        }
        self.phase += dp;
        if self.phase >= 1.0 {
            // nowe uderzenie: lekka zmienność rytmu
            self.phase -= 1.0;
            if rng.chance(0.25) {
                self.target = rng.range(62.0, 80.0);
            }
            self.bpm += (self.target - self.bpm) * 0.3;
            self.beat = 60.0 / self.bpm * rng.range(0.97, 1.03);
        }
        let y = ((self.base - best * self.amp).round() as i32).clamp(0, self.rows as i32 - 1);
        let py = self.py.clamp(0, self.rows as i32 - 1);
        // ślad z linii ramkowych: ─ poziomo, │ ┌ ┐ └ ┘ przy zmianie wysokości
        let put = |yy: i32, ch: char, g: &mut Grid| {
            let k = yy as usize * self.cols + c;
            g.cells[k] = Cell::new(ch, self.p.head, self.bgc[k].bg);
        };
        if y == py {
            put(y, '─', g);
        } else if y < py {
            put(py, '┘', g);
            for yy in y + 1..py {
                put(yy, '│', g);
            }
            put(y, '┌', g);
        } else {
            put(py, '┐', g);
            for yy in py + 1..y {
                put(yy, '│', g);
            }
            put(y, '└', g);
        }
        self.span[c] = (y.min(py) as i16, y.max(py) as i16);
        // poświata gaśnie za głowicą
        for age in 1..=EK_TRAIL.min(tw - 1) {
            let cc = (c + tw - age) % tw;
            self.recolor(g, cc, self.p.trail[age.min(EK_TRAIL)]);
        }
        self.py = y;
        self.done += 1;
    }

    /// Panel z odczytami (tętno, SpO2) – przerysowywany tylko przy zmianie.
    fn panel(&mut self, g: &mut Grid) {
        let hr = self.bpm.round() as i32;
        if (hr, self.spo2) == self.shown {
            return;
        }
        self.shown = (hr, self.spo2);
        if self.tw >= self.cols {
            // brak miejsca na panel – mały napis w rogu
            let x = self.cols as i32 - 7;
            g.put_str(x, 0, "HR", self.p.dim, self.p.bg);
            g.set(x + 3, 0, Cell::new(if hr >= 100 { '1' } else { ' ' }, self.p.trace, self.p.bg));
            g.set(x + 4, 0, Cell::new((b'0' + (hr / 10 % 10) as u8) as char, self.p.trace, self.p.bg));
            g.set(x + 5, 0, Cell::new((b'0' + (hr % 10) as u8) as char, self.p.trace, self.p.bg));
            return;
        }
        let x = self.tw as i32 + 3;
        let c = SegColors { on: self.p.trace, ghost: self.p.ghost, bg: self.p.bg };
        let (t, l, _) = ekg_panel(self.rows);
        let (w, h) = seg_size(t, l);
        let y0 = 2;
        g.put_str(x, y0, "HR", self.p.dim, self.p.bg);
        g.put_str(x + 3 * (w + 1) - 3, y0, "bpm", self.p.dim, self.p.bg);
        let digits = [hr / 100 % 10, hr / 10 % 10, hr % 10];
        for (i, &d) in digits.iter().enumerate() {
            let cc = if i == 0 && d == 0 { SegColors { on: c.ghost, ..c } } else { c };
            seg_digit(g, x + i as i32 * (w + 1), y0 + 1, d as u8, t, l, cc);
        }
        let y1 = y0 + h + 3;
        if y1 + h + 1 < self.rows as i32 {
            let c2 = SegColors { on: self.p.spo2, ghost: self.p.spo2_ghost, bg: self.p.bg };
            g.put_str(x, y1, "SpO2", self.p.spo2_label, self.p.bg);
            g.put_str(x + 3 * (w + 1) - 1, y1, "%", self.p.spo2_label, self.p.bg);
            let s = self.spo2;
            for (i, d) in [s / 10 % 10, s % 10].into_iter().enumerate() {
                seg_digit(g, x + (i as i32 + 1) * (w + 1), y1 + 1, d as u8, t, l, c2);
            }
            let y2 = y1 + h + 3;
            if y2 < self.rows as i32 - 1 {
                g.put_str(x, y2, "NIBP", self.p.dim, self.p.bg);
                g.put_str(x, y2 + 1, "118/76", self.p.trace, self.p.bg);
            }
        }
    }
}

impl Effect for Ekg {
    fn colors(&self) -> &'static [ColorSlot] {
        EK_COLORS
    }

    fn set_colors(&mut self, colors: &[u32]) {
        copy_colors(&mut self.col, colors);
    }

    fn init(&mut self, g: &mut Grid, cx: &mut Ctx) {
        self.p = EkPal::new(&self.col);
        let (cols, rows) = (g.cols, g.rows);
        self.cols = cols;
        self.rows = rows;
        let (_, _, pw) = ekg_panel(rows);
        let pw = if cols >= 3 * pw && rows >= 14 { pw } else { 0 };
        self.tw = cols - pw;
        self.base = rows as f32 * 0.64;
        self.amp = rows as f32 * 0.44;
        // ok. 5 uderzeń na szerokość ekranu
        self.v = (self.tw as f32 / 5.5).clamp(10.0, 64.0) / 0.86;
        self.head = 0.0;
        self.done = 0;
        self.py = self.base.round() as i32;
        self.phase = 0.0;
        self.bpm = cx.rng.range(66.0, 74.0);
        self.target = self.bpm;
        self.beat = 60.0 / self.bpm;
        self.spo2 = 98;
        self.spo2_t = 0.0;
        self.shown = (-1, -1);
        self.span = vec![(1, 0); self.tw];
        // tło: delikatna siatka z kropek, panel oddzielony linią
        self.bgc = vec![Cell::new(' ', self.p.bg, self.p.bg); cols * rows];
        for y in 0..rows {
            for x in 0..cols {
                let k = y * cols + x;
                if x < self.tw {
                    if x % 6 == 3 && y % 3 == 1 {
                        self.bgc[k] = Cell::new('·', self.p.grid, self.p.bg);
                    }
                } else if x == self.tw {
                    self.bgc[k] = Cell::new('│', self.p.sep, self.p.bg);
                }
            }
        }
        g.cells.copy_from_slice(&self.bgc);
        // od razu prawie pełny ekran śladu
        let pre = (self.tw as f32 * 0.85) as usize;
        for _ in 0..pre {
            self.column(g, &mut cx.rng);
        }
        self.head = self.done as f32;
        self.panel(g);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        if g.cols != self.cols || g.rows != self.rows || self.tw == 0 {
            self.init(g, cx);
            return;
        }
        self.head += self.v * cx.dt;
        let mut guard = 0;
        while (self.done as f32) < self.head && guard < 400 {
            guard += 1;
            self.column(g, &mut cx.rng);
        }
        self.head = self.head.min(self.done as f32 + 1.0);
        self.spo2_t += cx.dt;
        if self.spo2_t > 9.0 {
            self.spo2_t = 0.0;
            self.spo2 = (self.spo2 + cx.rng.below(3) as i32 - 1).clamp(96, 99);
        }
        self.panel(g);
    }
}

// ===========================================================================
// Zegar cyfrowy
// ===========================================================================

const DC_COLORS: &[ColorSlot] = &[
    ColorSlot { id: "digits", name: "Digits", default: 0x86B2C0 },
    ColorSlot { id: "seconds", name: "Seconds", default: 0x587E8A },
    ColorSlot { id: "ghost", name: "Unlit segments", default: 0x0B1115 },
    ColorSlot { id: "bg", name: "Background", default: 0x06080A },
];

struct DigiClock {
    col: [u32; 4],
    /// kolory cyfr głównych i sekund
    main: SegColors,
    sec: SegColors,
    key: i64,
    /// Grubość i długość segmentu cyfr głównych (0 = tryb tekstowy).
    t: i32,
    l: i32,
    ts: i32,
    ls: i32,
    x: i32,
    y: i32,
    gap: i32,
    sp: i32,
    sy: i32,
    cols: usize,
    rows: usize,
}

impl DigiClock {
    fn new() -> DigiClock {
        let blank = SegColors { on: 0, ghost: 0, bg: 0 };
        DigiClock {
            col: slot_defaults(DC_COLORS),
            main: blank,
            sec: blank,
            key: -1,
            t: 0,
            l: 0,
            ts: 0,
            ls: 0,
            x: 0,
            y: 0,
            gap: 0,
            sp: 0,
            sy: 0,
            cols: 0,
            rows: 0,
        }
    }
}

impl Effect for DigiClock {
    fn colors(&self) -> &'static [ColorSlot] {
        DC_COLORS
    }

    fn set_colors(&mut self, colors: &[u32]) {
        copy_colors(&mut self.col, colors);
    }

    fn init(&mut self, g: &mut Grid, _cx: &mut Ctx) {
        let [digits, seconds, ghost, bg] = self.col;
        self.main = SegColors { on: digits, ghost, bg };
        // wygaszone segmenty sekund – jeszcze ciemniejsze
        self.sec = SegColors { on: seconds, ghost: color::lerp(bg, ghost, 0.64), bg };
        self.cols = g.cols;
        self.rows = g.rows;
        self.key = -1;
        self.t = 0;
        let (cols, rows) = (g.cols as i32, g.rows as i32);
        clear(g, self.main.bg);
        // największe cyfry, które zmieszczą się w ok. połowie szerokości
        for t in (1..=24).rev() {
            let l = 3 * t;
            let (w, h) = seg_size(t, l);
            let (gap, sp) = (t + 1, 2 * t);
            let tw = 4 * w + 2 * gap + 2 * sp + t;
            let ts = (t / 2).max(1);
            let (_, hs) = seg_size(ts, 3 * ts);
            let vg = (h / 4).max(1);
            let th = h + vg + hs;
            // duże cyfry do połowy szerokości, małe mogą zająć więcej
            let limit = cols as f32 * if t >= 3 { 0.5 } else { 0.85 };
            if tw <= limit as i32 && th <= rows - 2 {
                self.t = t;
                self.l = l;
                self.ts = ts;
                self.ls = 3 * ts;
                self.gap = gap;
                self.sp = sp;
                self.x = (cols - tw) / 2;
                self.y = (rows - th) / 2;
                self.sy = self.y + h + vg;
                break;
            }
        }
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        if g.cols != self.cols || g.rows != self.rows {
            self.init(g, cx);
        }
        let ck = cx.clock;
        let (h, m, s) = (ck.h % 24, ck.m % 60, ck.s % 60);
        let key = (h * 3600 + m * 60 + s) as i64;
        // przerysowanie tylko raz na sekundę
        if key == self.key {
            return;
        }
        self.key = key;
        let lit = s % 2 == 0;
        if self.t == 0 {
            // mała siatka: zwykły tekst
            let mut buf = [b' '; 8];
            for (i, v) in [h, m, s].into_iter().enumerate() {
                buf[i * 3] = b'0' + (v / 10) as u8;
                buf[i * 3 + 1] = b'0' + (v % 10) as u8;
            }
            if lit {
                buf[2] = b':';
                buf[5] = b':';
            }
            let text = std::str::from_utf8(&buf).unwrap_or("");
            put_center(g, g.rows as i32 / 2, text, self.main.on, self.main.bg);
            return;
        }
        let (t, l) = (self.t, self.l);
        let (w, _) = seg_size(t, l);
        let mut x = self.x;
        let digits = [h / 10, h % 10, m / 10, m % 10];
        for (i, &d) in digits.iter().enumerate() {
            seg_digit(g, x, self.y, d as u8, t, l, self.main);
            x += w;
            if i == 1 {
                x += self.sp;
                seg_colon(g, x, self.y, t, l, lit, self.main);
                x += t + self.sp;
            } else if i != 3 {
                x += self.gap;
            }
        }
        // sekundy – mniejsze, wyśrodkowane pod spodem
        let (ws, _) = seg_size(self.ts, self.ls);
        let gs = self.ts + 1;
        let sx = (g.cols as i32 - (2 * ws + gs)) / 2;
        seg_digit(g, sx, self.sy, (s / 10) as u8, self.ts, self.ls, self.sec);
        seg_digit(g, sx + ws + gs, self.sy, (s % 10) as u8, self.ts, self.ls, self.sec);
    }
}

// ===========================================================================
// Zegar analogowy
// ===========================================================================

const AC_COLORS: &[ColorSlot] = &[
    ColorSlot { id: "hour", name: "Hour hand", default: 0xB0A792 },
    ColorSlot { id: "minute", name: "Minute hand", default: 0x9DB2C4 },
    ColorSlot { id: "second", name: "Second hand", default: 0xCC6656 },
    ColorSlot { id: "face", name: "Numerals & ticks", default: 0x9EA6AE },
    ColorSlot { id: "bg", name: "Background", default: 0x060708 },
];

struct Analog {
    col: [u32; 5],
    /// środek tarczy – rozjaśniony kolor wskazówki godzinowej
    center: u32,
    cols: usize,
    rows: usize,
    cx: f32,
    cy: f32,
    r: f32,
    base: Vec<Cell>,
    prev: Vec<u32>,
    cur: Vec<u32>,
}

impl Analog {
    fn new() -> Analog {
        Analog {
            col: slot_defaults(AC_COLORS),
            center: 0,
            cols: 0,
            rows: 0,
            cx: 0.0,
            cy: 0.0,
            r: 1.0,
            base: Vec::new(),
            prev: Vec::new(),
            cur: Vec::new(),
        }
    }

    /// Jeden "piksel" (1 kolumna × pół wiersza) w kolorze `fg`; druga połówka
    /// komórki zachowuje swój kolor (np. innej wskazówki).
    fn pixel(&mut self, g: &mut Grid, x: i32, py: i32, fg: u32) {
        let row = py.div_euclid(2);
        if x < 0 || row < 0 || x as usize >= self.cols || row as usize >= self.rows || self.cur.len() >= self.cur.capacity() {
            return;
        }
        let k = row as usize * self.cols + x as usize;
        let (c, bg) = (g.cells[k], self.base[k].bg);
        let (mut top, mut bot) = match c.ch {
            '█' => (c.fg, c.fg),
            '▀' => (c.fg, c.bg),
            '▄' => (c.bg, c.fg),
            _ => (bg, bg),
        };
        if py.rem_euclid(2) == 0 {
            top = fg;
        } else {
            bot = fg;
        }
        g.cells[k] = half_cell(top, bot, bg);
        self.cur.push(k as u32);
    }

    /// Wskazówka z pikseli pół komórki (▀ ▄ █) – gładsza niż pełne bloki;
    /// `thick` dokłada drugą, równoległą linię pikseli.
    fn hand_px(&mut self, g: &mut Grid, a: f32, len: f32, thick: bool, fg: u32) {
        let (px0, py0) = (self.cx, self.cy * 2.0 + 0.5);
        let (px1, py1) = (px0 + a.sin() * len, py0 - a.cos() * len * 2.0 / ASPECT);
        let (x0, y0, x1, y1) = (px0.round() as i32, py0.round() as i32, px1.round() as i32, py1.round() as i32);
        let (dx, dy) = ((x1 - x0).abs(), -(y1 - y0).abs());
        let (sx, sy) = (if x0 < x1 { 1 } else { -1 }, if y0 < y1 { 1 } else { -1 });
        // pogrubienie w poprzek linii
        let (ox, oy) = if dx >= -dy { (0, 1) } else { (1, 0) };
        let (mut x, mut y, mut err) = (x0, y0, dx + dy);
        loop {
            self.pixel(g, x, y, fg);
            if thick {
                self.pixel(g, x + ox, y + oy, fg);
            }
            if x == x1 && y == y1 {
                break;
            }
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

    /// Wskazówka od `tail` (za środkiem) do `len` jako linia komórek.
    fn hand(&mut self, g: &mut Grid, a: f32, len: f32, tail: f32, ch: char, fg: u32) {
        let (x0, y0) = polar(self.cx, self.cy, a, -tail);
        let (x1, y1) = polar(self.cx, self.cy, a, len);
        let (x0, y0, x1, y1) = (x0.round() as i32, y0.round() as i32, x1.round() as i32, y1.round() as i32);
        let (dx, dy) = ((x1 - x0).abs(), -(y1 - y0).abs());
        let (sx, sy) = (if x0 < x1 { 1 } else { -1 }, if y0 < y1 { 1 } else { -1 });
        let (mut x, mut y, mut err) = (x0, y0, dx + dy);
        loop {
            if x >= 0 && y >= 0 && (x as usize) < self.cols && (y as usize) < self.rows && self.cur.len() < self.cur.capacity() {
                let k = y as usize * self.cols + x as usize;
                g.cells[k] = Cell::new(ch, fg, self.base[k].bg);
                self.cur.push(k as u32);
            }
            if x == x1 && y == y1 {
                break;
            }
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
}

impl Effect for Analog {
    fn colors(&self) -> &'static [ColorSlot] {
        AC_COLORS
    }

    fn set_colors(&mut self, colors: &[u32]) {
        copy_colors(&mut self.col, colors);
    }

    fn init(&mut self, g: &mut Grid, _cx: &mut Ctx) {
        let [hour, _, _, face, bg] = self.col;
        // kreski godzinowe jaśniejsze, minutowe ciemniejsze od cyfr
        let (hour_tick, tick) = (color::lerp(bg, face, 0.795), color::lerp(bg, face, 0.38));
        self.center = color::scale(hour, 1.18);
        let (cols, rows) = (g.cols, g.rows);
        self.cols = cols;
        self.rows = rows;
        self.cx = (cols as f32 - 1.0) / 2.0;
        self.cy = (rows as f32 - 1.0) / 2.0;
        self.r = (cols as f32 / 2.0 - 2.0).min((rows as f32 / 2.0 - 1.0) * ASPECT).max(2.0);
        let n = cols * rows;
        self.base = vec![Cell::new(' ', bg, bg); n];
        let put = |x: f32, y: f32, ch: char, fg: u32, base: &mut Vec<Cell>| {
            let (x, y) = (x.round() as i32, y.round() as i32);
            if x >= 0 && y >= 0 && (x as usize) < cols && (y as usize) < rows {
                let k = y as usize * cols + x as usize;
                base[k] = Cell::new(ch, fg, base[k].bg);
            }
        };
        // kreski minutowe i godzinowe
        for i in 0..60 {
            let (x, y) = polar(self.cx, self.cy, i as f32 * TAU / 60.0, self.r * 0.95);
            if i % 5 == 0 {
                put(x, y, '●', hour_tick, &mut self.base);
            } else if self.r >= 12.0 {
                put(x, y, '·', tick, &mut self.base);
            }
        }
        // cyfry 12, 3, 6, 9
        if self.r >= 10.0 {
            for (i, s) in [(0, "12"), (3, "3"), (6, "6"), (9, "9")] {
                let (x, y) = polar(self.cx, self.cy, i as f32 * TAU / 12.0, self.r * 0.80);
                let x0 = x - (s.len() as f32 - 1.0) / 2.0;
                for (j, ch) in s.chars().enumerate() {
                    put(x0 + j as f32, y, ch, face, &mut self.base);
                }
            }
        }
        g.cells.copy_from_slice(&self.base);
        let cap = 12 * (cols + rows) + 16;
        self.prev = Vec::with_capacity(cap);
        self.cur = Vec::with_capacity(cap);
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        if g.cols != self.cols || g.rows != self.rows {
            self.init(g, cx);
        }
        let ck = cx.clock;
        let sec = ((ck.s % 60) as f32 + (ck.ms % 1000) as f32 / 1000.0) / 60.0;
        let min = ((ck.m % 60) as f32 + sec) / 60.0;
        let hour = ((ck.h % 12) as f32 + min) / 12.0;
        // przywróć tarczę pod starymi wskazówkami i narysuj nowe
        // (komórki, które się nie zmieniły, nie trafią do odświeżenia)
        for &k in &self.prev {
            g.cells[k as usize] = self.base[k as usize];
        }
        self.cur.clear();
        let r = self.r;
        let (ah, am, asec) = (hour * TAU, min * TAU, sec * TAU);
        self.hand_px(g, ah, r * 0.52, true, self.col[0]);
        self.hand_px(g, am, r * 0.80, false, self.col[1]);
        self.hand(g, asec, r * 0.86, r * 0.14, '·', self.col[2]);
        let (x, y) = (self.cx.round() as i32, self.cy.round() as i32);
        if x >= 0 && y >= 0 && (x as usize) < self.cols && (y as usize) < self.rows {
            let k = y as usize * self.cols + x as usize;
            g.cells[k] = Cell::new('●', self.center, self.base[k].bg);
            if self.cur.len() < self.cur.capacity() {
                self.cur.push(k as u32);
            }
        }
        std::mem::swap(&mut self.prev, &mut self.cur);
    }
}

// ===========================================================================
// Equalizer
// ===========================================================================

const EQ_COLORS: &[ColorSlot] = &[
    ColorSlot { id: "low", name: "Bars – bottom", default: 0x2C9A4E },
    ColorSlot { id: "mid", name: "Bars – middle", default: 0xC4A63A },
    ColorSlot { id: "high", name: "Bars – top", default: 0xBE4636 },
    ColorSlot { id: "peak", name: "Peaks", default: 0xC4CCD4 },
    ColorSlot { id: "labels", name: "Labels", default: 0x3A424A },
    ColorSlot { id: "bg", name: "Background", default: 0x050607 },
];
const EQ_PEAK: usize = 3;
const EQ_LABEL: usize = 4;
const EQ_BG: usize = 5;
const EQ_BANDS: usize = 32;

struct Equalizer {
    col: [u32; 6],
    cols: usize,
    rows: usize,
    nb: usize,
    bw: usize,
    slot: usize,
    x0: usize,
    /// Wiersz dolnej krawędzi słupków.
    yb: usize,
    /// Wysokość słupków w wierszach.
    hr: usize,
    val: Vec<f32>,
    peak: Vec<f32>,
    hold: Vec<f32>,
    dh: Vec<i32>,
    dp: Vec<i32>,
    rowc: Vec<u32>,
}

impl Equalizer {
    fn new() -> Equalizer {
        Equalizer {
            col: slot_defaults(EQ_COLORS),
            cols: 0,
            rows: 0,
            nb: 0,
            bw: 1,
            slot: 2,
            x0: 0,
            yb: 0,
            hr: 1,
            val: Vec::new(),
            peak: Vec::new(),
            hold: Vec::new(),
            dh: Vec::new(),
            dp: Vec::new(),
            rowc: Vec::new(),
        }
    }

    /// Komórka słupka w wierszu `i` (od dołu) dla wysokości `h` i szczytu `p` (w połówkach).
    fn cell(&self, i: usize, h: i32, p: i32) -> Cell {
        let (lo, hi) = (2 * i as i32, 2 * i as i32 + 1);
        let c = self.rowc[i];
        if hi < h {
            Cell::new('█', c, c)
        } else if lo < h {
            if p == hi {
                Cell::new('▀', self.col[EQ_PEAK], c)
            } else {
                Cell::new('▄', c, self.col[EQ_BG])
            }
        } else if p == lo {
            Cell::new('▄', self.col[EQ_PEAK], self.col[EQ_BG])
        } else if p == hi {
            Cell::new('▀', self.col[EQ_PEAK], self.col[EQ_BG])
        } else {
            Cell::new(' ', self.col[EQ_BG], self.col[EQ_BG])
        }
    }
}

impl Effect for Equalizer {
    fn colors(&self) -> &'static [ColorSlot] {
        EQ_COLORS
    }

    fn set_colors(&mut self, colors: &[u32]) {
        copy_colors(&mut self.col, colors);
    }

    fn init(&mut self, g: &mut Grid, _cx: &mut Ctx) {
        let (cols, rows) = (g.cols, g.rows);
        self.cols = cols;
        self.rows = rows;
        clear(g, self.col[EQ_BG]);
        let usable = (cols as f32 * 0.8) as usize;
        let mut nb = EQ_BANDS;
        let mut slot = usable / nb;
        if slot < 2 {
            slot = 2;
            nb = (usable / 2).max(1);
        }
        self.nb = nb;
        self.slot = slot;
        self.bw = if slot >= 5 { slot - 2 } else { (slot - 1).max(1) };
        self.x0 = cols.saturating_sub(nb * slot - (slot - self.bw)) / 2;
        let labels = rows >= 12;
        self.yb = if labels { rows - 4 } else { rows - 1 };
        let top = (rows as f32 * 0.14) as usize;
        self.hr = (self.yb + 1).saturating_sub(top).max(1);
        self.rowc = (0..self.hr)
            .map(|i| {
                let f = i as f32 / (self.hr.max(2) - 1) as f32;
                let [low, mid, high, ..] = self.col;
                gradient(&[(0.0, low), (0.5, color::lerp(low, mid, 0.553)), (0.72, mid), (1.0, high)], f)
            })
            .collect();
        self.val = vec![0.0; nb];
        self.peak = vec![0.0; nb];
        self.hold = vec![0.0; nb];
        self.dh = vec![0; nb];
        self.dp = vec![-1; nb];
        if labels {
            // linia bazowa i częstotliwości pod słupkami
            let w = nb * slot - (slot - self.bw);
            for x in 0..w {
                g.set(
                    (self.x0 + x) as i32,
                    (self.yb + 1) as i32,
                    Cell::new('─', color::lerp(self.col[EQ_BG], self.col[EQ_LABEL], 0.45), self.col[EQ_BG]),
                );
            }
            let lab = [
                (31.0, "31"),
                (63.0, "63"),
                (125.0, "125"),
                (250.0, "250"),
                (500.0, "500"),
                (1e3, "1k"),
                (2e3, "2k"),
                (4e3, "4k"),
                (8e3, "8k"),
                (16e3, "16k"),
            ];
            let every = if (slot * (nb - 1)) / 9 < 5 { 2 } else { 1 };
            for (j, (f, s)) in lab.iter().enumerate() {
                if j % every != 0 || nb < 2 {
                    continue;
                }
                let bi = ((f / 31.25f32).log2() / 9.0 * (nb - 1) as f32).round() as usize;
                let x = (self.x0 + bi.min(nb - 1) * slot + self.bw / 2) as i32 - s.len() as i32 / 2;
                g.put_str(x, (self.yb + 2) as i32, s, self.col[EQ_LABEL], self.col[EQ_BG]);
            }
        }
    }

    fn step(&mut self, g: &mut Grid, cx: &mut Ctx) {
        if g.cols != self.cols || g.rows != self.rows || self.nb == 0 {
            self.init(g, cx);
            return;
        }
        let (t, dt) = (cx.t, cx.dt);
        // udawana muzyka: stopa, werbel, hi-hat i melodia
        let beat = 60.0 / 112.0;
        let bt = t / beat;
        let bp = bt.fract() * beat;
        let kick = (-bp * 7.0).exp();
        let snare = if (bt as i64) % 2 == 1 { (-bp * 9.0).exp() } else { 0.0 };
        let hat = (-(bt * 2.0).fract() * beat * 0.5 * 18.0).exp();
        let energy = 0.88 + 0.17 * (t * TAU / 32.0).sin();
        let half = (2 * self.hr) as f32;
        let att = 1.0 - (-dt * 16.0).exp();
        for i in 0..self.nb {
            let f = i as f32 / (self.nb.max(2) - 1) as f32;
            let fi = i as f32;
            let mel = 0.5 + 0.5 * (t * (1.1 + 0.37 * (i % 5) as f32) + fi * 1.3).sin() * (t * 0.23 + fi * 0.7).sin();
            let nz = noise2(fi * 0.45, t * 2.2, 11);
            let low = (1.0 - f).powi(3);
            let mid = (-((f - 0.45) / 0.18).powi(2)).exp();
            let tone = (0.95 - 0.4 * f) * (0.16 + 0.44 * mel + 0.4 * nz);
            let target = (tone + kick * 0.5 * low + snare * 0.38 * mid + hat * 0.3 * f * f) * energy;
            let target = target.clamp(0.0, 1.0);
            // szybki wzrost, spokojne opadanie
            let v = &mut self.val[i];
            *v = if target > *v { *v + (target - *v) * att } else { (*v - 0.85 * dt).max(target) };
            let v = *v;
            // szczyty: chwila zatrzymania, potem powolne opadanie
            if v >= self.peak[i] {
                self.peak[i] = v;
                self.hold[i] = 0.6;
            } else if self.hold[i] > 0.0 {
                self.hold[i] -= dt;
            } else {
                self.peak[i] = (self.peak[i] - 0.16 * dt).max(v);
            }
            let h = (v * half).floor() as i32;
            let p = ((self.peak[i] * half).floor() as i32).max(h).min(2 * self.hr as i32 - 1);
            let (oh, op) = (self.dh[i], self.dp[i]);
            if h == oh && p == op {
                continue;
            }
            // przerysuj tylko wiersze między starym a nowym stanem
            let lo = (oh.min(h).min(op.max(0)).min(p) / 2).max(0) as usize;
            let hi = ((oh.max(h).max(op).max(p) / 2) as usize).min(self.hr - 1);
            for row in lo..=hi {
                let c = self.cell(row, h, p);
                let y = (self.yb - row) as i32;
                let x = self.x0 + i * self.slot;
                for dx in 0..self.bw {
                    g.set((x + dx) as i32, y, c);
                }
            }
            self.dh[i] = h;
            self.dp[i] = p;
        }
    }
}
