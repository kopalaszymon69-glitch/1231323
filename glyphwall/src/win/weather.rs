//! Pogoda dla nakładki: Open-Meteo (darmowe, bez klucza i konta).
//! Pobieranie w osobnym wątku co 30 minut – nie blokuje animacji.

use super::util::wide;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

#[derive(Debug, Clone)]
pub struct Weather {
    pub temp_c: f32,
    pub code: u32,
    pub place: String,
}

/// Prosty HTTPS GET przez WinHTTP (wbudowane w Windows).
fn http_get(host: &str, path: &str) -> Result<String, String> {
    unsafe {
        let agent = wide("Glyphwall");
        let mut s = WinHttpOpen(PCWSTR(agent.as_ptr()), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0);
        if s.is_null() {
            s = WinHttpOpen(PCWSTR(agent.as_ptr()), WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, PCWSTR::null(), PCWSTR::null(), 0);
        }
        if s.is_null() {
            return Err("no internet access".into());
        }
        let _ = WinHttpSetTimeouts(s, 8000, 8000, 8000, 10000);
        let h = wide(host);
        let c = WinHttpConnect(s, PCWSTR(h.as_ptr()), INTERNET_DEFAULT_HTTPS_PORT, 0);
        let mut out = Err("connection failed".to_string());
        if !c.is_null() {
            let verb = wide("GET");
            let p = wide(path);
            let r = WinHttpOpenRequest(c, PCWSTR(verb.as_ptr()), PCWSTR(p.as_ptr()), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), WINHTTP_FLAG_SECURE);
            if !r.is_null() {
                if WinHttpSendRequest(r, None, None, 0, 0, 0).is_ok() && WinHttpReceiveResponse(r, std::ptr::null_mut()).is_ok() {
                    let mut body = Vec::new();
                    loop {
                        let mut avail = 0u32;
                        if WinHttpQueryDataAvailable(r, &mut avail).is_err() || avail == 0 {
                            break;
                        }
                        let mut buf = vec![0u8; avail as usize];
                        let mut read = 0u32;
                        if WinHttpReadData(r, buf.as_mut_ptr() as *mut _, avail, &mut read).is_err() || read == 0 {
                            break;
                        }
                        body.extend_from_slice(&buf[..read as usize]);
                        if body.len() > 1 << 20 {
                            break;
                        }
                    }
                    out = String::from_utf8(body).map_err(|_| "bad response".to_string());
                } else {
                    out = Err("request failed".into());
                }
                let _ = WinHttpCloseHandle(r);
            }
            let _ = WinHttpCloseHandle(c);
        }
        let _ = WinHttpCloseHandle(s);
        out
    }
}

fn url_encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            b' ' => "+".into(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Pogoda dla miasta (nazwa po polsku albo angielsku, np. "Warszawa").
pub fn fetch(city: &str) -> Result<Weather, String> {
    // Szukamy po angielsku i po polsku, a wybieramy miasto z największą
    // liczbą mieszkańców (np. "Warszawa" po angielsku trafia na dzielnicę w USA).
    let mut best: Option<(bool, u64, f64, f64, String)> = None;
    for lang in ["en", "pl"] {
        let Ok(g) = http_get("geocoding-api.open-meteo.com", &format!("/v1/search?name={}&count=10&language={lang}&format=json", url_encode(city.trim()))) else {
            continue;
        };
        let Ok(g) = serde_json::from_str::<serde_json::Value>(&g) else { continue };
        for r in g["results"].as_array().into_iter().flatten() {
            let (Some(lat), Some(lon)) = (r["latitude"].as_f64(), r["longitude"].as_f64()) else { continue };
            let town = r["feature_code"].as_str().is_some_and(|f| f.starts_with("PPL"));
            let pop = r["population"].as_u64().unwrap_or(0);
            let name = r["name"].as_str().unwrap_or(city).to_string();
            if best.as_ref().is_none_or(|b| (town, pop) > (b.0, b.1)) {
                best = Some((town, pop, lat, lon, name));
            }
        }
    }
    let (_, _, lat, lon, place) = best.ok_or_else(|| format!("city \"{}\" not found", city.trim()))?;
    let f = http_get("api.open-meteo.com", &format!("/v1/forecast?latitude={lat:.4}&longitude={lon:.4}&current=temperature_2m,weather_code"))?;
    let f: serde_json::Value = serde_json::from_str(&f).map_err(|e| e.to_string())?;
    let cur = &f["current"];
    Ok(Weather {
        temp_c: cur["temperature_2m"].as_f64().ok_or("no temperature in response")? as f32,
        code: cur["weather_code"].as_u64().unwrap_or(0) as u32,
        place,
    })
}

/// Pobiera pogodę w tle; wynik trafia do okna `hwnd` jako wiadomość `msg`
/// (LPARAM = Box<Result<Weather, String>>).
pub fn spawn(city: String, hwnd: HWND, msg: u32) {
    let h = hwnd.0 as isize;
    std::thread::spawn(move || {
        let res: Box<Result<Weather, String>> = Box::new(fetch(&city));
        let p = Box::into_raw(res) as isize;
        unsafe {
            if PostMessageW(Some(HWND(h as *mut _)), msg, WPARAM(0), LPARAM(p)).is_err() {
                drop(Box::from_raw(p as *mut Result<Weather, String>));
            }
        }
    });
}
