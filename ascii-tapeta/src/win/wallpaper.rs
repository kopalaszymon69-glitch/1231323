//! Ustawianie zwykłej tapety Windows (tryb statyczny), lista monitorów
//! oraz kopia zapasowa i przywracanie tapety użytkownika.

use super::util::{take_pwstr, wide, log};
use crate::config::{MonitorBackup, WallpaperBackup};
use std::path::{Path, PathBuf};
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{COLORREF, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Debug)]
pub struct Monitor {
    /// Stały identyfikator monitora (ścieżka urządzenia).
    pub id: String,
    /// Położenie w pikselach fizycznych.
    pub rect: RECT,
    pub dpi: u32,
}

impl Monitor {
    pub fn w(&self) -> usize {
        (self.rect.right - self.rect.left).max(1) as usize
    }
    pub fn h(&self) -> usize {
        (self.rect.bottom - self.rect.top).max(1) as usize
    }
}

pub struct Wallpaper {
    dw: Option<IDesktopWallpaper>,
}

fn dpi_for_rect(r: &RECT) -> u32 {
    unsafe {
        let hm = MonitorFromRect(r, MONITOR_DEFAULTTONEAREST);
        let (mut x, mut y) = (96u32, 96u32);
        if GetDpiForMonitor(hm, MDT_EFFECTIVE_DPI, &mut x, &mut y).is_ok() {
            x.max(48)
        } else {
            96
        }
    }
}

impl Wallpaper {
    pub fn new() -> Wallpaper {
        let dw: Option<IDesktopWallpaper> = unsafe { CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL).ok() };
        if dw.is_none() {
            log("IDesktopWallpaper niedostępny – używam SystemParametersInfo");
        }
        Wallpaper { dw }
    }

    /// Aktywne monitory, posortowane od lewej do prawej.
    pub fn monitors(&self) -> Vec<Monitor> {
        let mut out = Vec::new();
        if let Some(dw) = &self.dw {
            unsafe {
                let n = dw.GetMonitorDevicePathCount().unwrap_or(0);
                for i in 0..n {
                    let Ok(p) = dw.GetMonitorDevicePathAt(i) else { continue };
                    let id = take_pwstr(p);
                    let hid = HSTRING::from(id.as_str());
                    // Nieaktywne (odłączone) monitory zwracają błąd – pomijamy je.
                    if let Ok(rect) = dw.GetMonitorRECT(&hid) {
                        if rect.right > rect.left && rect.bottom > rect.top {
                            out.push(Monitor { id, dpi: dpi_for_rect(&rect), rect });
                        }
                    }
                }
            }
        }
        if out.is_empty() {
            out = enum_display_monitors();
        }
        out.sort_by_key(|m| (m.rect.left, m.rect.top));
        out
    }

    pub fn current(&self, id: &str) -> String {
        if let Some(dw) = &self.dw {
            let hid = HSTRING::from(id);
            if let Ok(p) = unsafe { dw.GetWallpaper(&hid) } {
                return take_pwstr(p);
            }
        }
        spi_get()
    }

    /// Ustawia osobny plik dla każdego monitora.
    pub fn set_per_monitor(&self, items: &[(String, PathBuf)]) -> Result<(), String> {
        if let Some(dw) = &self.dw {
            unsafe {
                let _ = dw.SetPosition(DWPOS_FILL);
                for (id, path) in items {
                    let hid = HSTRING::from(id.as_str());
                    let hp = HSTRING::from(path.as_os_str());
                    dw.SetWallpaper(&hid, &hp).map_err(|e| format!("Nie udało się ustawić tapety: {e}"))?;
                }
            }
            Ok(())
        } else if let Some((_, p)) = items.first() {
            spi_set(p)
        } else {
            Ok(())
        }
    }

    /// Jedna tapeta rozciągnięta na wszystkie monitory.
    pub fn set_span(&self, path: &Path) -> Result<(), String> {
        if let Some(dw) = &self.dw {
            unsafe {
                let _ = dw.SetPosition(DWPOS_SPAN);
                let hp = HSTRING::from(path.as_os_str());
                dw.SetWallpaper(PCWSTR::null(), &hp).map_err(|e| format!("Nie udało się ustawić tapety: {e}"))?;
            }
            Ok(())
        } else {
            spi_set(path)
        }
    }

    /// Czy obecna tapeta to nasz plik (np. po awarii programu)?
    pub fn is_ours(&self, monitors: &[Monitor], data_dir: &Path) -> bool {
        let dd = data_dir.to_string_lossy().to_lowercase();
        let check = |p: &str| !p.is_empty() && p.to_lowercase().starts_with(&dd);
        if monitors.iter().any(|m| check(&self.current(&m.id))) {
            return true;
        }
        check(&spi_get())
    }

    /// Zapamiętuje tapetę użytkownika (razem z kopią pliku, bo Windows
    /// potrafi nadpisać swój plik pamięci podręcznej).
    pub fn backup(&self, monitors: &[Monitor], data_dir: &Path) -> WallpaperBackup {
        let mut b = WallpaperBackup { spi_path: spi_get(), position: DWPOS_FILL.0, ..Default::default() };
        let bdir = data_dir.join("kopia_tapety");
        let _ = std::fs::create_dir_all(&bdir);
        if let Some(dw) = &self.dw {
            unsafe {
                if let Ok(p) = dw.GetPosition() {
                    b.position = p.0;
                }
                if let Ok(c) = dw.GetBackgroundColor() {
                    b.bg_colorref = c.0;
                }
                if let Ok(st) = dw.GetStatus() {
                    if st.0 & DSS_SLIDESHOW.0 != 0 {
                        b.slideshow_folder = slideshow_folder(dw);
                    }
                }
            }
        } else {
            b.bg_colorref = unsafe { GetSysColor(COLOR_DESKTOP) };
        }
        for (i, m) in monitors.iter().enumerate() {
            let path = self.current(&m.id);
            let mut copy = String::new();
            if !path.is_empty() && Path::new(&path).is_file() {
                let ext = Path::new(&path).extension().and_then(|e| e.to_str()).unwrap_or("jpg");
                let ext = if ext.len() > 5 || ext.is_empty() { "jpg" } else { ext };
                let dst = bdir.join(format!("monitor{}.{}", i + 1, ext));
                if std::fs::copy(&path, &dst).is_ok() {
                    copy = dst.to_string_lossy().into_owned();
                }
            }
            b.monitors.push(MonitorBackup { id: m.id.clone(), path, copy });
        }
        log(&format!("Kopia zapasowa tapety: {:?}", b));
        b
    }

    /// Przywraca tapetę użytkownika.
    pub fn restore(&self, b: &WallpaperBackup) {
        // Plik z folderu pamięci podręcznej Windows (Themes) mógł zostać
        // nadpisany naszą tapetą – wtedy bierzemy naszą kopię.
        let resolve = |m: &MonitorBackup| -> String {
            let in_cache = m.path.to_lowercase().contains("\\microsoft\\windows\\themes\\");
            if !m.path.is_empty() && Path::new(&m.path).is_file() && !in_cache {
                m.path.clone()
            } else if !m.copy.is_empty() && Path::new(&m.copy).is_file() {
                m.copy.clone()
            } else {
                m.path.clone()
            }
        };
        log("Przywracanie tapety użytkownika");
        if let Some(dw) = &self.dw {
            unsafe {
                let _ = dw.SetBackgroundColor(COLORREF(b.bg_colorref));
                let _ = dw.SetPosition(DESKTOP_WALLPAPER_POSITION(b.position));
                let paths: Vec<String> = b.monitors.iter().map(resolve).collect();
                let all_same = paths.windows(2).all(|w| w[0].eq_ignore_ascii_case(&w[1]));
                if paths.is_empty() || paths.iter().all(|p| p.is_empty()) {
                    // Użytkownik miał jednolity kolor zamiast obrazu.
                    let _ = spi_set_str("");
                } else if all_same {
                    let hp = HSTRING::from(paths[0].as_str());
                    if dw.SetWallpaper(PCWSTR::null(), &hp).is_err() {
                        let _ = spi_set_str(&paths[0]);
                    }
                } else {
                    for (m, p) in b.monitors.iter().zip(paths.iter()) {
                        let hid = HSTRING::from(m.id.as_str());
                        let hp = HSTRING::from(p.as_str());
                        let _ = dw.SetWallpaper(&hid, &hp);
                    }
                }
                if let Some(folder) = &b.slideshow_folder {
                    restore_slideshow(dw, folder);
                }
            }
        } else {
            let p = b.monitors.first().map(resolve).unwrap_or_else(|| b.spi_path.clone());
            let _ = spi_set_str(&p);
        }
    }
}

unsafe fn slideshow_folder(dw: &IDesktopWallpaper) -> Option<String> {
    let arr = dw.GetSlideshow().ok()?;
    if arr.GetCount().ok()? == 0 {
        return None;
    }
    let item = arr.GetItemAt(0).ok()?;
    let p = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
    let s = take_pwstr(p);
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

unsafe fn restore_slideshow(dw: &IDesktopWallpaper, folder: &str) {
    let hf = HSTRING::from(folder);
    let item: windows::core::Result<IShellItem> = SHCreateItemFromParsingName(&hf, None);
    if let Ok(item) = item {
        let arr: windows::core::Result<IShellItemArray> = SHCreateShellItemArrayFromShellItem(&item);
        if let Ok(arr) = arr {
            let _ = dw.SetSlideshow(&arr);
        }
    }
}

fn spi_get() -> String {
    let mut buf = [0u16; 1024];
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETDESKWALLPAPER, buf.len() as u32, Some(buf.as_mut_ptr() as _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
    }
    let n = buf.iter().position(|&c| c == 0).unwrap_or(0);
    String::from_utf16_lossy(&buf[..n])
}

fn spi_set(path: &Path) -> Result<(), String> {
    spi_set_str(&path.to_string_lossy())
}

fn spi_set_str(path: &str) -> Result<(), String> {
    let w = wide(path);
    unsafe {
        SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, Some(w.as_ptr() as _), SPIF_UPDATEINIFILE | SPIF_SENDCHANGE)
            .map_err(|e| format!("Nie udało się ustawić tapety: {e}"))
    }
}

fn enum_display_monitors() -> Vec<Monitor> {
    unsafe extern "system" fn cb(hm: HMONITOR, _: HDC, _: *mut RECT, lp: LPARAM) -> windows::core::BOOL {
        let v = &mut *(lp.0 as *mut Vec<Monitor>);
        let mut mi = MONITORINFOEXW::default();
        mi.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(hm, &mut mi as *mut _ as *mut MONITORINFO).as_bool() {
            let n = mi.szDevice.iter().position(|&c| c == 0).unwrap_or(0);
            let id = String::from_utf16_lossy(&mi.szDevice[..n]);
            let r = mi.monitorInfo.rcMonitor;
            v.push(Monitor { id, dpi: dpi_for_rect(&r), rect: r });
        }
        true.into()
    }
    let mut v: Vec<Monitor> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(cb), LPARAM(&mut v as *mut _ as isize));
    }
    if v.is_empty() {
        let (w, h) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
        v.push(Monitor { id: "primary".into(), rect: RECT { left: 0, top: 0, right: w.max(640), bottom: h.max(480) }, dpi: 96 });
    }
    v
}

/// Prostokąt obejmujący wszystkie monitory.
pub fn union_rect(ms: &[Monitor]) -> RECT {
    let mut r = ms.first().map(|m| m.rect).unwrap_or_default();
    for m in ms {
        r.left = r.left.min(m.rect.left);
        r.top = r.top.min(m.rect.top);
        r.right = r.right.max(m.rect.right);
        r.bottom = r.bottom.max(m.rect.bottom);
    }
    r
}
