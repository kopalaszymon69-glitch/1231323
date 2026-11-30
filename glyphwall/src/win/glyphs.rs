//! Rasteryzacja znaków czcionkami systemowymi (GDI).
//! Każdy znak rysujemy tylko raz – wynik trafia do cache w `raster::Atlas`.

use super::util::wide;
use crate::raster::GlyphSource;
use windows::Win32::Graphics::Gdi::*;

/// Czcionki zapasowe dla znaków, których nie ma w głównej czcionce
/// (np. japońskie katakany w deszczu Matrix, symbole).
const FALLBACKS: &[&str] =
    &["Cascadia Mono", "Lucida Console", "MS Gothic", "Yu Gothic", "Meiryo", "Segoe UI Symbol", "Segoe UI", "Arial Unicode MS"];

pub struct GdiGlyphs {
    hdc: HDC,
    bmp: HBITMAP,
    old_bmp: HGDIOBJ,
    bits: *mut u32,
    buf_w: usize,
    cw: usize,
    ch: usize,
    px: i32,
    ascent: i32,
    primary: HFONT,
    fallbacks: Vec<Option<HFONT>>,
}

fn make_font(face: &str, px: i32) -> HFONT {
    let w = wide(face);
    unsafe {
        CreateFontW(
            -px,
            0,
            0,
            0,
            FW_NORMAL.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_TT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY,
            (FIXED_PITCH.0 | FF_MODERN.0) as u32,
            windows::core::PCWSTR(w.as_ptr()),
        )
    }
}

impl GdiGlyphs {
    /// `px` – wysokość znaku w pikselach.
    pub fn new(face: &str, px: i32) -> Option<GdiGlyphs> {
        let px = px.clamp(4, 400);
        unsafe {
            let hdc = CreateCompatibleDC(None);
            if hdc.is_invalid() {
                return None;
            }
            let primary = make_font(face, px);
            SelectObject(hdc, primary.into());
            let mut tm = TEXTMETRICW::default();
            let _ = GetTextMetricsW(hdc, &mut tm);
            let m = wide("M");
            let mut sz = windows::Win32::Foundation::SIZE::default();
            let _ = GetTextExtentPoint32W(hdc, &m[..1], &mut sz);
            let cw = (sz.cx.max(tm.tmAveCharWidth)).max(1) as usize;
            let ch = tm.tmHeight.max(1) as usize;
            // Bufor 2× szerszy – szerokie znaki z czcionek zapasowych są przycinane.
            let buf_w = cw * 2;
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: buf_w as i32,
                    biHeight: -(ch as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
            let bmp = CreateDIBSection(Some(hdc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
            let old_bmp = SelectObject(hdc, bmp.into());
            SetBkMode(hdc, TRANSPARENT);
            SetTextColor(hdc, windows::Win32::Foundation::COLORREF(0xFFFFFF));
            Some(GdiGlyphs {
                hdc,
                bmp,
                old_bmp,
                bits: bits as *mut u32,
                buf_w,
                cw,
                ch,
                px,
                ascent: tm.tmAscent,
                primary,
                fallbacks: vec![None; FALLBACKS.len()],
            })
        }
    }

    fn has_glyph(&self, u: u16) -> bool {
        let mut gi = 0u16;
        let s = [u];
        unsafe {
            let r = GetGlyphIndicesW(self.hdc, windows::core::PCWSTR(s.as_ptr()), 1, &mut gi, GGI_MARK_NONEXISTING_GLYPHS);
            r != u32::MAX && gi != 0xFFFF
        }
    }

    fn draw_with(&mut self, font: HFONT, u: u16, center: bool, out: &mut [u8]) {
        unsafe {
            SelectObject(self.hdc, font.into());
            let n = self.buf_w * self.ch;
            std::slice::from_raw_parts_mut(self.bits, n).fill(0);
            let s = [u];
            let mut tm = TEXTMETRICW::default();
            let _ = GetTextMetricsW(self.hdc, &mut tm);
            let mut x = 0;
            if center {
                let mut sz = windows::Win32::Foundation::SIZE::default();
                let _ = GetTextExtentPoint32W(self.hdc, &s, &mut sz);
                x = (self.cw as i32 - sz.cx) / 2;
            }
            let y = self.ascent - tm.tmAscent;
            let _ = ExtTextOutW(self.hdc, x, y, ETO_OPTIONS(0), None, windows::core::PCWSTR(s.as_ptr()), 1, None);
            let _ = GdiFlush();
            let px = std::slice::from_raw_parts(self.bits, n);
            for yy in 0..self.ch {
                for xx in 0..self.cw {
                    let p = px[yy * self.buf_w + xx];
                    let v = ((p >> 16) & 0xFF).max((p >> 8) & 0xFF).max(p & 0xFF);
                    out[yy * self.cw + xx] = v as u8;
                }
            }
            SelectObject(self.hdc, self.primary.into());
        }
    }
}

impl GlyphSource for GdiGlyphs {
    fn cell_size(&self) -> (usize, usize) {
        (self.cw, self.ch)
    }

    fn rasterize(&mut self, c: char, out: &mut [u8]) -> bool {
        let mut b = [0u16; 2];
        let enc = c.encode_utf16(&mut b);
        if enc.len() != 1 {
            return false;
        }
        let u = enc[0];
        unsafe { SelectObject(self.hdc, self.primary.into()) };
        if self.has_glyph(u) {
            let f = self.primary;
            self.draw_with(f, u, false, out);
            return true;
        }
        for i in 0..FALLBACKS.len() {
            let f = match self.fallbacks[i] {
                Some(f) => f,
                None => {
                    let f = make_font(FALLBACKS[i], self.px);
                    self.fallbacks[i] = Some(f);
                    f
                }
            };
            unsafe { SelectObject(self.hdc, f.into()) };
            if self.has_glyph(u) {
                self.draw_with(f, u, true, out);
                return true;
            }
        }
        unsafe { SelectObject(self.hdc, self.primary.into()) };
        false
    }
}

impl Drop for GdiGlyphs {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.hdc, self.old_bmp);
            let _ = DeleteObject(self.bmp.into());
            let _ = DeleteObject(self.primary.into());
            for f in self.fallbacks.iter().flatten() {
                let _ = DeleteObject((*f).into());
            }
            let _ = DeleteDC(self.hdc);
        }
    }
}
