//! Pomocnicze funkcje kolorów. Kolory są trzymane jako 0x00RRGGBB.

#[inline]
pub const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    ((r as u32) << 16) | ((g as u32) << 8) | b as u32
}

#[inline]
pub fn r(c: u32) -> u8 {
    (c >> 16) as u8
}
#[inline]
pub fn g(c: u32) -> u8 {
    (c >> 8) as u8
}
#[inline]
pub fn b(c: u32) -> u8 {
    c as u8
}

/// Kolor z wartości 0..1 (przycinane).
#[inline]
pub fn rgbf(r: f32, g: f32, b: f32) -> u32 {
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    rgb(q(r), q(g), q(b))
}

#[inline]
pub fn to_f(c: u32) -> (f32, f32, f32) {
    (r(c) as f32 / 255.0, g(c) as f32 / 255.0, b(c) as f32 / 255.0)
}

/// Jasność postrzegana 0..1.
#[inline]
pub fn luminance(c: u32) -> f32 {
    let (r, g, b) = to_f(c);
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// Interpolacja liniowa między dwoma kolorami (t = 0..1).
pub fn lerp(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let (ar, ag, ab) = to_f(a);
    let (br, bg, bb) = to_f(b);
    rgbf(ar + (br - ar) * t, ag + (bg - ag) * t, ab + (bb - ab) * t)
}

/// Mnoży jasność koloru przez `f`.
pub fn scale(c: u32, f: f32) -> u32 {
    let (r, g, b) = to_f(c);
    rgbf(r * f, g * f, b * f)
}

/// HSV (h w stopniach, s i v 0..1) → RGB.
pub fn hsv(h: f32, s: f32, v: f32) -> u32 {
    let h = h.rem_euclid(360.0) / 60.0;
    let i = h.floor();
    let f = h - i;
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * f);
    let t = v * (1.0 - s * (1.0 - f));
    let (r, g, b) = match i as i32 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    rgbf(r, g, b)
}

/// "#RRGGBB" albo "RRGGBB" → kolor.
pub fn parse_hex(s: &str) -> Option<u32> {
    let s = s.trim().trim_start_matches('#');
    if s.len() == 6 {
        u32::from_str_radix(s, 16).ok()
    } else if s.len() == 3 {
        let v = u32::from_str_radix(s, 16).ok()?;
        let (r, g, b) = ((v >> 8) & 0xF, (v >> 4) & 0xF, v & 0xF);
        Some((r * 17) << 16 | (g * 17) << 8 | b * 17)
    } else {
        None
    }
}

pub fn to_hex(c: u32) -> String {
    format!("#{:06X}", c & 0xFFFFFF)
}

/// Kolor 0x00RRGGBB → COLORREF Windows (0x00BBGGRR).
pub fn to_colorref(c: u32) -> u32 {
    (b(c) as u32) << 16 | (g(c) as u32) << 8 | r(c) as u32
}

pub fn from_colorref(c: u32) -> u32 {
    rgb(c as u8, (c >> 8) as u8, (c >> 16) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hex_roundtrip() {
        assert_eq!(parse_hex("#33FF66"), Some(0x33FF66));
        assert_eq!(parse_hex("fff"), Some(0xFFFFFF));
        assert_eq!(to_hex(0x0a0b0c), "#0A0B0C");
        assert_eq!(parse_hex("zz"), None);
    }
    #[test]
    fn colorref() {
        assert_eq!(to_colorref(0x112233), 0x332211);
        assert_eq!(from_colorref(0x332211), 0x112233);
    }
}
