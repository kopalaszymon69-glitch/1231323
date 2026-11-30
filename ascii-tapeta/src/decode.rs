//! Wczytywanie plików: PNG, JPG, GIF (także wszystkie klatki) i TXT.

use crate::convert::Image;
use std::fs;
use std::io::{BufReader, Cursor};
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Png,
    Jpeg,
    Gif,
    Text,
}

pub fn detect(path: &Path) -> Result<Kind, String> {
    let data = fs::read(path).map_err(|e| format!("Nie można otworzyć pliku: {e}"))?;
    Ok(detect_bytes(&data, path))
}

fn detect_bytes(data: &[u8], path: &Path) -> Kind {
    if data.starts_with(b"\x89PNG") {
        Kind::Png
    } else if data.starts_with(&[0xFF, 0xD8]) {
        Kind::Jpeg
    } else if data.starts_with(b"GIF8") {
        Kind::Gif
    } else {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        match ext.as_str() {
            "png" => Kind::Png,
            "jpg" | "jpeg" => Kind::Jpeg,
            "gif" => Kind::Gif,
            _ => Kind::Text,
        }
    }
}

/// Wczytuje obraz (dla GIF – pierwszą klatkę).
pub fn load_image(path: &Path) -> Result<Image, String> {
    let data = fs::read(path).map_err(|e| format!("Nie można otworzyć pliku: {e}"))?;
    match detect_bytes(&data, path) {
        Kind::Png => decode_png(&data),
        Kind::Jpeg => decode_jpeg(&data),
        Kind::Gif => {
            let mut first = None;
            decode_gif(&data, |img, _| {
                first = Some(img.clone());
                false
            })?;
            first.ok_or_else(|| "Plik GIF nie zawiera klatek".to_string())
        }
        Kind::Text => Err("To nie jest obraz PNG/JPG/GIF".into()),
    }
}

fn decode_png(data: &[u8]) -> Result<Image, String> {
    let err = |e: png::DecodingError| format!("Błąd PNG: {e}");
    let mut dec = png::Decoder::new(BufReader::new(Cursor::new(data)));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().map_err(err)?;
    let size = reader.output_buffer_size().ok_or("PNG jest zbyt duży")?;
    let mut buf = vec![0u8; size];
    let info = reader.next_frame(&mut buf).map_err(err)?;
    let (w, h) = (info.width as usize, info.height as usize);
    let ch = match info.color_type {
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        png::ColorType::Indexed => return Err("Nieobsługiwany format PNG".into()),
    };
    let mut px = Vec::with_capacity(w * h);
    for y in 0..h {
        let row = &buf[y * info.line_size..y * info.line_size + w * ch];
        for x in 0..w {
            let p = &row[x * ch..x * ch + ch];
            let (r, g, b, a) = match ch {
                1 => (p[0], p[0], p[0], 255),
                2 => (p[0], p[0], p[0], p[1]),
                3 => (p[0], p[1], p[2], 255),
                _ => (p[0], p[1], p[2], p[3]),
            };
            px.push((a as u32) << 24 | (r as u32) << 16 | (g as u32) << 8 | b as u32);
        }
    }
    Ok(Image { w, h, px })
}

fn decode_jpeg(data: &[u8]) -> Result<Image, String> {
    use zune_jpeg::zune_core::colorspace::ColorSpace;
    use zune_jpeg::zune_core::options::DecoderOptions;
    let opts = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGB).set_max_width(20000).set_max_height(20000);
    let mut dec = zune_jpeg::JpegDecoder::new_with_options(data, opts);
    let pix = dec.decode().map_err(|e| format!("Błąd JPG: {e:?}"))?;
    let info = dec.info().ok_or("Błąd JPG: brak informacji o obrazie")?;
    let (w, h) = (info.width as usize, info.height as usize);
    if pix.len() < w * h * 3 {
        return Err("Błąd JPG: niekompletne dane".into());
    }
    let px = pix.chunks_exact(3).take(w * h).map(|p| 0xFF000000 | (p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32).collect();
    let img = Image { w, h, px };
    let orient = dec.exif().map(|e| exif_orientation(e)).unwrap_or(1);
    Ok(apply_orientation(img, orient))
}

/// Odczytuje znacznik orientacji (0x0112) z danych EXIF (zdjęcia z telefonu).
fn exif_orientation(exif: &[u8]) -> u16 {
    let start = exif.windows(4).position(|w| w == b"II*\0" || w == b"MM\0*");
    let Some(s) = start else { return 1 };
    let t = &exif[s..];
    let le = t[0] == b'I';
    let rd16 = |o: usize| -> Option<u16> {
        let b = t.get(o..o + 2)?;
        Some(if le { u16::from_le_bytes([b[0], b[1]]) } else { u16::from_be_bytes([b[0], b[1]]) })
    };
    let rd32 = |o: usize| -> Option<u32> {
        let b = t.get(o..o + 4)?;
        Some(if le { u32::from_le_bytes([b[0], b[1], b[2], b[3]]) } else { u32::from_be_bytes([b[0], b[1], b[2], b[3]]) })
    };
    let Some(ifd) = rd32(4) else { return 1 };
    let ifd = ifd as usize;
    let n = rd16(ifd).unwrap_or(0) as usize;
    for i in 0..n.min(64) {
        let e = ifd + 2 + i * 12;
        if rd16(e) == Some(0x0112) {
            return rd16(e + 8).unwrap_or(1);
        }
    }
    1
}

fn apply_orientation(img: Image, o: u16) -> Image {
    if !(2..=8).contains(&o) {
        return img;
    }
    let (w, h) = (img.w, img.h);
    let (dw, dh) = if o >= 5 { (h, w) } else { (w, h) };
    let mut px = vec![0u32; w * h];
    for dy in 0..dh {
        for dx in 0..dw {
            let (sx, sy) = match o {
                2 => (w - 1 - dx, dy),
                3 => (w - 1 - dx, h - 1 - dy),
                4 => (dx, h - 1 - dy),
                5 => (dy, dx),
                6 => (dy, h - 1 - dx),
                7 => (w - 1 - dy, h - 1 - dx),
                _ => (w - 1 - dy, dx),
            };
            px[dy * dw + dx] = img.px[sy * w + sx];
        }
    }
    Image { w: dw, h: dh, px }
}

/// Dekoduje kolejne klatki GIF-a (z poprawnym nakładaniem klatek).
/// `on_frame(obraz, czas_klatki_ms)` zwraca `false`, żeby przerwać.
pub fn decode_gif(data: &[u8], mut on_frame: impl FnMut(&Image, u32) -> bool) -> Result<(), String> {
    let err = |e: gif::DecodingError| format!("Błąd GIF: {e}");
    let mut opts = gif::DecodeOptions::new();
    opts.set_color_output(gif::ColorOutput::RGBA);
    let mut dec = opts.read_info(Cursor::new(data)).map_err(err)?;
    let (w, h) = (dec.width() as usize, dec.height() as usize);
    if w == 0 || h == 0 {
        return Err("Pusty GIF".into());
    }
    let mut canvas = Image { w, h, px: vec![0u32; w * h] };
    let mut saved: Option<Vec<u32>> = None;
    let mut pending: Option<(gif::DisposalMethod, usize, usize, usize, usize)> = None;
    while let Some(f) = dec.read_next_frame().map_err(err)? {
        // Usunięcie poprzedniej klatki według jej metody.
        if let Some((d, l, t, fw, fh)) = pending.take() {
            match d {
                gif::DisposalMethod::Background => {
                    for y in t..(t + fh).min(h) {
                        for x in l..(l + fw).min(w) {
                            canvas.px[y * w + x] = 0;
                        }
                    }
                }
                gif::DisposalMethod::Previous => {
                    if let Some(s) = saved.take() {
                        canvas.px = s;
                    }
                }
                _ => {}
            }
        }
        if f.dispose == gif::DisposalMethod::Previous {
            saved = Some(canvas.px.clone());
        }
        let (l, t, fw, fh) = (f.left as usize, f.top as usize, f.width as usize, f.height as usize);
        for y in 0..fh {
            let cy = t + y;
            if cy >= h {
                break;
            }
            for x in 0..fw {
                let cx = l + x;
                if cx >= w {
                    break;
                }
                let i = (y * fw + x) * 4;
                let Some(p) = f.buffer.get(i..i + 4) else { break };
                if p[3] > 0 {
                    canvas.px[cy * w + cx] = (p[3] as u32) << 24 | (p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32;
                }
            }
        }
        pending = Some((f.dispose, l, t, fw, fh));
        let delay = if f.delay < 2 { 100 } else { f.delay as u32 * 10 };
        if !on_frame(&canvas, delay) {
            break;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Pliki tekstowe
// ---------------------------------------------------------------------------

/// Wczytuje ASCII art z pliku .txt (UTF-8, UTF-16, CP437 albo CP1250).
pub fn load_text(path: &Path) -> Result<Vec<Vec<char>>, String> {
    let data = fs::read(path).map_err(|e| format!("Nie można otworzyć pliku: {e}"))?;
    let text = decode_text(&data);
    let lines = text_to_lines(&text);
    if lines.is_empty() {
        return Err("Plik tekstowy jest pusty".into());
    }
    Ok(lines)
}

pub fn decode_text(data: &[u8]) -> String {
    if let Some(rest) = data.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    if data.len() >= 2 && (data[..2] == [0xFF, 0xFE] || data[..2] == [0xFE, 0xFF]) {
        let le = data[0] == 0xFF;
        let units: Vec<u16> = data[2..]
            .chunks_exact(2)
            .map(|c| if le { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) })
            .collect();
        return String::from_utf16_lossy(&units);
    }
    if let Ok(s) = std::str::from_utf8(data) {
        return s.to_string();
    }
    // Stara strona kodowa: pliki .nfo/.ans używają CP437 (ramki ░▒▓),
    // polskie pliki z Notatnika – CP1250.
    // Bajty typowe tylko dla ramek/cieni CP437 kontra typowe polskie litery CP1250.
    const ART: &[u8] = &[
        0xB0, 0xB1, 0xB2, 0xDB, 0xDC, 0xDD, 0xDE, 0xDF, 0xC4, 0xCD, 0xBA, 0xC9, 0xBB, 0xC8, 0xBC, 0xDA, 0xC0, 0xD9, 0xC3,
        0xB4, 0xC5, 0xCE,
    ];
    const PL: &[u8] = &[
        0xB9, 0xEA, 0xE6, 0xF1, 0xF3, 0x9C, 0x9F, 0xBF, 0xB3, 0xA5, 0xCA, 0xC6, 0xD1, 0xD3, 0x8C, 0x8F, 0xAF, 0xA3,
    ];
    let art = data.iter().filter(|b| ART.contains(b)).count();
    let pl = data.iter().filter(|b| PL.contains(b)).count();
    let table: Vec<char> = if art > pl { CP437.chars().collect() } else { CP1250.chars().collect() };
    data.iter().map(|&b| if b < 0x80 { b as char } else { table[(b - 0x80) as usize] }).collect()
}

pub fn text_to_lines(text: &str) -> Vec<Vec<char>> {
    let mut lines: Vec<Vec<char>> = Vec::new();
    let mut chars = text.chars().peekable();
    let mut cur: Vec<char> = Vec::new();
    while let Some(c) = chars.next() {
        match c {
            '\u{1b}' => {
                // Pomijamy kody ANSI (kolory terminala): ESC [ ... litera
                if chars.peek() == Some(&'[') {
                    chars.next();
                    while let Some(&n) = chars.peek() {
                        chars.next();
                        if n.is_ascii_alphabetic() {
                            break;
                        }
                    }
                }
            }
            '\r' => {}
            '\n' => lines.push(std::mem::take(&mut cur)),
            '\t' => {
                let n = 8 - cur.len() % 8;
                cur.extend(std::iter::repeat(' ').take(n));
            }
            '\u{1a}' => break, // znacznik końca pliku w starych plikach DOS
            c if c.is_control() => {}
            c => cur.push(c),
        }
    }
    lines.push(cur);
    for l in lines.iter_mut() {
        while l.last() == Some(&' ') {
            l.pop();
        }
    }
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    let first = lines.iter().position(|l| !l.is_empty()).unwrap_or(lines.len());
    lines.drain(..first);
    lines
}

const CP437: &str = "ÇüéâäàåçêëèïîìÄÅÉæÆôöòûùÿÖÜ¢£¥₧ƒáíóúñÑªº¿⌐¬½¼¡«»░▒▓│┤╡╢╖╕╣║╗╝╜╛┐└┴┬├─┼╞╟╚╔╩╦╠═╬╧╨╤╥╙╘╒╓╫╪┘┌█▄▌▐▀αßΓπΣσµτΦΘΩδ∞φε∩≡±≥≤⌠⌡÷≈°∙·√ⁿ²■\u{a0}";
const CP1250: &str = "€?‚?„…†‡?‰Š‹ŚŤŽŹ?‘’“”•–—?™š›śťžź\u{a0}ˇ˘Ł¤Ą¦§¨©Ş«¬\u{ad}®Ż°±˛ł´µ¶·¸ąş»Ľ˝ľżŔÁÂĂÄĹĆÇČÉĘËĚÍÎĎĐŃŇÓÔŐÖ×ŘŮÚŰÜÝŢßŕáâăäĺćçčéęëěíîďđńňóôőö÷řůúűüýţ˙";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codepages_have_128_chars() {
        assert_eq!(CP437.chars().count(), 128);
        assert_eq!(CP1250.chars().count(), 128);
    }

    #[test]
    fn text_cleanup() {
        let l = text_to_lines("\n\n a\tb  \r\n\x1b[31mX\x1b[0m\n\n");
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].iter().collect::<String>(), " a      b");
        assert_eq!(l[1].iter().collect::<String>(), "X");
    }

    #[test]
    fn legacy_encodings() {
        assert_eq!(decode_text(&[0xB0, 0xB1, 0xB2, 0xDB]), "░▒▓█");
        assert_eq!(decode_text(&[0xB3, 0xF3, 0xBF, 0xEA]), "łóżę");
        assert_eq!(decode_text(&[0xFF, 0xFE, b'h', 0, b'i', 0]), "hi");
    }

    #[test]
    fn orientation_rotates() {
        // 2x1: [A B] → obrót o 90° w prawo daje 1x2: [A] nad [B]
        let img = Image { w: 2, h: 1, px: vec![1, 2] };
        let r = apply_orientation(img, 6);
        assert_eq!((r.w, r.h), (1, 2));
        assert_eq!(r.px, vec![1, 2]);
        let img = Image { w: 2, h: 1, px: vec![1, 2] };
        let r = apply_orientation(img, 8);
        assert_eq!(r.px, vec![2, 1]);
    }

    #[test]
    fn png_roundtrip() {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, 2, 1);
            enc.set_color(png::ColorType::Rgb);
            enc.set_depth(png::BitDepth::Eight);
            let mut w = enc.write_header().unwrap();
            w.write_image_data(&[255, 0, 0, 0, 0, 255]).unwrap();
        }
        let img = decode_png(&out).unwrap();
        assert_eq!(img.px, vec![0xFFFF0000, 0xFF0000FF]);
    }
}
