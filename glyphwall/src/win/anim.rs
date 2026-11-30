//! Tryb animowany: okna za ikonami pulpitu (po jednym na monitor albo
//! jedno rozciągnięte) i rysowanie **tylko zmienionych komórek**.
//!
//! Nie trzymamy w pamięci obrazu całego ekranu – tylko siatkę znaków
//! (ok. 200 KB) i mały bufor na kilka wierszy. Zmienione komórki są łączone
//! w pasy i wysyłane do okna funkcją SetDIBitsToDevice.

use super::desktop::{self, Host};
use super::render::build_anim;
use super::util::{local_clock, log};
use super::wallpaper::Monitor;
use crate::color;
use crate::config::{Config, Source};
use crate::effects::Runner;
use crate::grid::Grid;
use crate::raster::Atlas;
use std::time::Instant;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const SURFACE_CLASS: PCWSTR = w!("GlyphwallSurface");
/// Ile wierszy znaków łączymy w jedno wywołanie rysowania.
const BAND: usize = 8;
/// Przerwa (w komórkach), poniżej której sąsiednie zmiany rysujemy razem.
const GAP: usize = 6;
/// Koszt jednego wywołania rysowania wyrażony w pikselach (zmierzony na
/// Windows: ok. 10 µs na wywołanie ≈ 4000 pikseli rysowania).
const CALL_COST: usize = 4000;

/// Odcinki zmienionych komórek w wierszu (sklejone, gdy przerwa ≤ GAP).
/// Zwraca liczbę komórek objętych odcinkami.
fn row_runs(a: &[crate::grid::Cell], b: &[crate::grid::Cell], out: &mut Vec<(usize, usize)>) -> usize {
    out.clear();
    let mut cur: Option<(usize, usize)> = None;
    for (i, (x, y)) in a.iter().zip(b).enumerate() {
        if x != y {
            cur = match cur {
                Some((s, e)) if i - e <= GAP => Some((s, i)),
                Some(run) => {
                    out.push(run);
                    Some((i, i))
                }
                None => Some((i, i)),
            };
        }
    }
    if let Some(run) = cur {
        out.push(run);
    }
    out.iter().map(|(s, e)| e - s + 1).sum()
}

pub struct Surface {
    pub hwnd: HWND,
    pub monitor_id: String,
    pub source: Source,
    pub rect: RECT,
    runner: Runner,
    atlas: Atlas,
    shown: Grid,
    ox: i32,
    oy: i32,
    w: i32,
    h: i32,
    margin: u32,
    buf: Vec<u32>,
    runs: Vec<(usize, usize, usize)>,
    /// Monitor zasłonięty innym oknem (zmaksymalizowanym itp.).
    pub covered: bool,
}

fn bmi(w: i32, h: i32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    }
}

impl Surface {
    pub fn is_static(&self) -> bool {
        self.runner.is_static()
    }

    /// Rysuje pas wierszy r0..r1, kolumny c0..=c1, z siatki `src_shown`
    /// (true – z tego, co już pokazane, false – z bieżącej klatki).
    fn draw_band(&mut self, hdc: HDC, r0: usize, r1: usize, c0: usize, c1: usize, from_shown: bool) {
        let (cw, ch) = (self.atlas.cw, self.atlas.ch);
        let bw = (c1 - c0 + 1) * cw;
        let bh = (r1 - r0) * ch;
        if self.buf.len() < bw * bh {
            self.buf.resize(bw * bh, 0);
        }
        let grid = if from_shown { &self.shown } else { &self.runner.grid };
        for r in r0..r1 {
            self.atlas.draw_cells(&grid.row(r)[c0..=c1], &mut self.buf, bw, 0, (r - r0) * ch);
        }
        let info = bmi(bw as i32, bh as i32);
        unsafe {
            SetDIBitsToDevice(
                hdc,
                self.ox + (c0 * cw) as i32,
                self.oy + (r0 * ch) as i32,
                bw as u32,
                bh as u32,
                0,
                0,
                0,
                bh as u32,
                self.buf.as_ptr() as *const _,
                &info,
                DIB_RGB_COLORS,
            );
        }
    }

    /// Wysyła na ekran tylko zmienione komórki. Zwraca liczbę wywołań rysowania.
    ///
    /// Kolejne zmienione wiersze (do BAND) tworzą pas. Dla każdego pasa
    /// liczymy koszt dwóch sposobów i wybieramy tańszy:
    /// A) jeden prostokąt obejmujący wszystkie zmiany pasa,
    /// B) krótkie odcinki w każdym wierszu osobno.
    /// Koszt = liczba pikseli + CALL_COST × liczba wywołań rysowania.
    fn present(&mut self, hdc: HDC) -> usize {
        let (rows, cols) = (self.runner.grid.rows, self.runner.grid.cols);
        let (cw, ch) = (self.atlas.cw, self.atlas.ch);
        let cell_px = cw * ch;
        let mut runs = std::mem::take(&mut self.runs);
        let mut tmp: Vec<(usize, usize)> = Vec::new();
        let mut calls = 0;
        let mut r = 0;
        while r < rows {
            row_runs(self.runner.grid.row(r), self.shown.row(r), &mut tmp);
            if tmp.is_empty() {
                r += 1;
                continue;
            }
            // Pas: kolejne wiersze ze zmianami.
            runs.clear();
            runs.extend(tmp.iter().map(|&(a, b)| (r, a, b)));
            let mut r1 = r + 1;
            while r1 < rows && r1 - r < BAND {
                row_runs(self.runner.grid.row(r1), self.shown.row(r1), &mut tmp);
                if tmp.is_empty() {
                    break;
                }
                runs.extend(tmp.iter().map(|&(a, b)| (r1, a, b)));
                r1 += 1;
            }
            let c0 = runs.iter().map(|x| x.1).min().unwrap_or(0);
            let c1 = runs.iter().map(|x| x.2).max().unwrap_or(0);
            let cost_a = (r1 - r) * (c1 - c0 + 1) * cell_px + CALL_COST;
            let cost_b: usize = runs.iter().map(|x| (x.2 - x.1 + 1) * cell_px + CALL_COST).sum();
            if cost_a <= cost_b {
                self.draw_band(hdc, r, r1, c0, c1, false);
                calls += 1;
            } else {
                for i in 0..runs.len() {
                    let (rr, a, b) = runs[i];
                    self.draw_band(hdc, rr, rr + 1, a, b, false);
                    calls += 1;
                }
            }
            self.shown.cells[r * cols..r1 * cols].copy_from_slice(&self.runner.grid.cells[r * cols..r1 * cols]);
            r = r1;
        }
        self.runs = runs;
        let _ = cols;
        calls
    }

    /// Pełne przerysowanie (WM_PAINT): marginesy + wszystkie wiersze.
    pub fn paint_all(&mut self, hdc: HDC) {
        unsafe {
            let brush = CreateSolidBrush(COLORREF(color::to_colorref(self.margin)));
            let (cw, ch) = (self.atlas.cw as i32, self.atlas.ch as i32);
            let gw = self.shown.cols as i32 * cw;
            let gh = self.shown.rows as i32 * ch;
            for rc in [
                RECT { left: 0, top: 0, right: self.w, bottom: self.oy },
                RECT { left: 0, top: self.oy + gh, right: self.w, bottom: self.h },
                RECT { left: 0, top: self.oy, right: self.ox, bottom: self.oy + gh },
                RECT { left: self.ox + gw, top: self.oy, right: self.w, bottom: self.oy + gh },
            ] {
                if rc.right > rc.left && rc.bottom > rc.top {
                    FillRect(hdc, &rc, brush);
                }
            }
            let _ = DeleteObject(brush.into());
        }
        let rows = self.shown.rows;
        let cols = self.shown.cols;
        if cols == 0 {
            return;
        }
        let mut r = 0;
        while r < rows {
            let r1 = (r + BAND).min(rows);
            self.draw_band(hdc, r, r1, 0, cols - 1, true);
            r = r1;
        }
    }
}

pub struct Animator {
    pub host: Host,
    pub surfaces: Vec<Surface>,
    last: Instant,
}

unsafe extern "system" fn surface_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            super::app::paint_surface(hwnd, hdc);
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

pub fn register_class() {
    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let wc = WNDCLASSW { lpfnWndProc: Some(surface_proc), hInstance: hinst.into(), lpszClassName: SURFACE_CLASS, ..Default::default() };
        RegisterClassW(&wc);
    }
}

impl Animator {
    /// Tworzy okna animacji. `targets` – (identyfikator monitora, prostokąt, DPI, źródło).
    pub fn start(targets: Vec<(String, RECT, u32, Source)>, cfg: &Config) -> Result<(Animator, Vec<String>), String> {
        let host = desktop::find_host().ok_or("Nie znaleziono warstwy pulpitu (WorkerW)")?;
        let mut surfaces = Vec::new();
        let mut warnings = Vec::new();
        let clock = local_clock();
        for (i, (id, rect, dpi, src)) in targets.into_iter().enumerate() {
            let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
            let (effect, atlas) = match build_anim(&src, w as usize, h as usize, dpi, cfg) {
                Ok(x) => x,
                Err(e) => {
                    warnings.push(e);
                    build_anim(&Source::default(), w as usize, h as usize, dpi, cfg)?
                }
            };
            let (cols, rows) = ((w as usize / atlas.cw).max(1), (h as usize / atlas.ch).max(1));
            let runner = Runner::with_effect(effect, cols, rows, 0xC0FFEE + i as u64, clock);
            let shown = runner.grid.clone();
            let margin = crate::render::margin_color(&shown, 0);
            let Some(hwnd) = desktop::create_surface(&host, rect, SURFACE_CLASS) else {
                for s in &surfaces {
                    let s: &Surface = s;
                    unsafe {
                        let _ = DestroyWindow(s.hwnd);
                    }
                }
                return Err("Nie udało się umieścić animacji za ikonami pulpitu".into());
            };
            let mut s = Surface {
                hwnd,
                monitor_id: id,
                source: src.clone(),
                rect,
                ox: (w - (cols * atlas.cw) as i32) / 2,
                oy: (h - (rows * atlas.ch) as i32) / 2,
                w,
                h,
                margin,
                buf: vec![0; w as usize * atlas.ch * 2],
                runs: Vec::with_capacity(64),
                runner,
                atlas,
                shown,
                covered: false,
            };
            s.ox = s.ox.max(0);
            s.oy = s.oy.max(0);
            log(&format!("Animacja: monitor {} ({}) {}x{} siatka {}x{} komórka {}x{} {:?}", i + 1, s.monitor_id, w, h, cols, rows, s.atlas.cw, s.atlas.ch, host.layout));
            surfaces.push(s);
        }
        for s in &surfaces {
            unsafe {
                let _ = InvalidateRect(Some(s.hwnd), None, false);
            }
        }
        Ok((Animator { host, surfaces, last: Instant::now() }, warnings))
    }

    /// Czy któraś powierzchnia potrzebuje kolejnych klatek.
    pub fn needs_frames(&self, global_pause: bool, pause_covered: bool) -> bool {
        !global_pause && self.surfaces.iter().any(|s| !s.is_static() && !(pause_covered && s.covered))
    }

    /// Po pauzie – żeby animacja nie "przeskoczyła".
    pub fn reset_clock(&mut self) {
        self.last = Instant::now();
    }

    /// Jedna klatka animacji.
    pub fn tick(&mut self, pause_covered: bool) {
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f32();
        self.last = now;
        let clock = local_clock();
        for s in self.surfaces.iter_mut() {
            if s.is_static() || (pause_covered && s.covered) {
                continue;
            }
            s.runner.step(dt, clock);
            unsafe {
                let hdc = GetDC(Some(s.hwnd));
                s.present(hdc);
                ReleaseDC(Some(s.hwnd), hdc);
            }
        }
    }

    pub fn paint(&mut self, hwnd: HWND, hdc: HDC) -> bool {
        if let Some(s) = self.surfaces.iter_mut().find(|s| s.hwnd == hwnd) {
            s.paint_all(hdc);
            true
        } else {
            false
        }
    }

    /// Nowe kolory tapety `effect_id` – przerysowanie bez tworzenia okien od nowa.
    pub fn recolor(&mut self, effect_id: &str, colors: &[u32]) {
        for s in self.surfaces.iter_mut() {
            if matches!(&s.source, Source::Builtin { id } if id == effect_id) {
                s.runner.recolor(colors);
                s.shown = s.runner.grid.clone();
                s.margin = crate::render::margin_color(&s.shown, 0);
                unsafe {
                    let _ = InvalidateRect(Some(s.hwnd), None, false);
                }
            }
        }
    }

    pub fn repaint_all(&self) {
        for s in &self.surfaces {
            unsafe {
                let _ = InvalidateRect(Some(s.hwnd), None, false);
            }
        }
    }

    pub fn stop(self) {
        for s in &self.surfaces {
            unsafe {
                let _ = DestroyWindow(s.hwnd);
            }
        }
        desktop::refresh(&self.host);
    }

    /// Czy okna nadal istnieją (Eksplorator mógł zostać uruchomiony ponownie).
    pub fn alive(&self) -> bool {
        self.surfaces.iter().all(|s| unsafe { IsWindow(Some(s.hwnd)).as_bool() })
    }

    pub fn monitor_rects(&self) -> Vec<RECT> {
        self.surfaces.iter().map(|s| s.rect).collect()
    }

}

/// Cele animacji wg ustawień: osobno na każdy monitor albo jeden rozciągnięty.
pub fn targets(monitors: &[Monitor], cfg: &Config) -> Vec<(String, RECT, u32, Source)> {
    if cfg.monitors == crate::config::MonitorMode::Span && monitors.len() > 1 {
        let u = super::wallpaper::union_rect(monitors);
        let dpi = monitors.iter().find(|m| m.rect.left <= 0 && m.rect.top <= 0 && m.rect.right > 0 && m.rect.bottom > 0).unwrap_or(&monitors[0]).dpi;
        vec![("span".into(), u, dpi, cfg.source.clone())]
    } else {
        monitors.iter().map(|m| (m.id.clone(), m.rect, m.dpi, cfg.source_for(&m.id).clone())).collect()
    }
}
