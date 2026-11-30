//! Drobne pomocnicze funkcje Win32.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use windows::core::PWSTR;
use windows::Win32::System::Com::CoTaskMemFree;

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Kopiuje tekst do bufora o stałej długości (np. pola NOTIFYICONDATA).
pub fn copy_to_buf(dst: &mut [u16], s: &str) {
    let mut i = 0;
    for u in s.encode_utf16() {
        if i + 1 >= dst.len() {
            break;
        }
        dst[i] = u;
        i += 1;
    }
    dst[i] = 0;
}

/// PWSTR przydzielony przez COM → String (i zwolnienie pamięci).
pub fn take_pwstr(p: PWSTR) -> String {
    if p.is_null() {
        return String::new();
    }
    let s = unsafe { p.to_string().unwrap_or_default() };
    unsafe { CoTaskMemFree(Some(p.0 as _)) };
    s
}

pub fn env_dir(var: &str) -> Option<PathBuf> {
    std::env::var_os(var).map(PathBuf::from).filter(|p| p.is_dir())
}

pub fn exe_path() -> PathBuf {
    std::env::current_exe().unwrap_or_else(|_| PathBuf::from("Glyphwall.exe"))
}

pub fn exe_dir() -> PathBuf {
    exe_path().parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."))
}

// ---------------------------------------------------------------------------
// Dziennik (log) – pomaga znaleźć przyczynę problemu na komputerze użytkownika.
// ---------------------------------------------------------------------------

static LOG_PATH: OnceLock<PathBuf> = OnceLock::new();

pub fn init_log(path: PathBuf) {
    if std::fs::metadata(&path).map(|m| m.len() > 512 * 1024).unwrap_or(false) {
        let _ = std::fs::remove_file(&path);
    }
    let _ = LOG_PATH.set(path);
}

pub fn log(msg: &str) {
    if let Some(p) = LOG_PATH.get() {
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
            let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            let _ = writeln!(f, "[{t}] {msg}");
        }
    }
}

/// Zwalnia nieużywaną pamięć procesu (po jednorazowej pracy, np. renderze PNG).
pub fn trim_memory() {
    use windows::Win32::System::Memory::{SetProcessWorkingSetSizeEx, SETPROCESSWORKINGSETSIZEEX_FLAGS};
    use windows::Win32::System::Threading::GetCurrentProcess;
    unsafe {
        let _ = SetProcessWorkingSetSizeEx(GetCurrentProcess(), usize::MAX, usize::MAX, SETPROCESSWORKINGSETSIZEEX_FLAGS(0));
    }
}

/// Aktualny czas lokalny (dla zegarów).
pub fn local_clock() -> crate::effects::Clock {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    crate::effects::Clock { h: t.wHour as u32, m: t.wMinute as u32, s: t.wSecond as u32, ms: t.wMilliseconds as u32 }
}

/// "Podpis" pliku programu: ścieżka, rozmiar i data zmiany. Inny podpis =
/// inny plik .exe (np. nowsza wersja).
pub fn exe_signature() -> String {
    let p = exe_path();
    let (size, mtime) = std::fs::metadata(&p)
        .map(|m| (m.len(), m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0)))
        .unwrap_or((0, 0));
    format!("{}|{}|{}", p.to_string_lossy().to_lowercase(), size, mtime)
}

// ---------------------------------------------------------------------------
// Autostart z Windows (HKCU\Software\Microsoft\Windows\CurrentVersion\Run)
// ---------------------------------------------------------------------------

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";

pub fn set_autostart(on: bool) -> bool {
    use windows::Win32::System::Registry::*;
    unsafe {
        let mut key = HKEY::default();
        let k = wide(RUN_KEY);
        if RegOpenKeyExW(HKEY_CURRENT_USER, windows::core::PCWSTR(k.as_ptr()), None, KEY_SET_VALUE, &mut key).is_err() {
            return false;
        }
        let name = wide("Glyphwall");
        let ok = if on {
            let v = wide(&format!("\"{}\"", exe_path().display()));
            let bytes = std::slice::from_raw_parts(v.as_ptr() as *const u8, v.len() * 2);
            RegSetValueExW(key, windows::core::PCWSTR(name.as_ptr()), None, REG_SZ, Some(bytes)).is_ok()
        } else {
            let r = RegDeleteValueW(key, windows::core::PCWSTR(name.as_ptr()));
            r.is_ok() || r == windows::Win32::Foundation::ERROR_FILE_NOT_FOUND
        };
        let _ = RegCloseKey(key);
        ok
    }
}

pub fn autostart_enabled() -> bool {
    use windows::Win32::System::Registry::*;
    unsafe {
        let k = wide(RUN_KEY);
        let name = wide("Glyphwall");
        let mut size = 0u32;
        RegGetValueW(HKEY_CURRENT_USER, windows::core::PCWSTR(k.as_ptr()), windows::core::PCWSTR(name.as_ptr()), RRF_RT_REG_SZ, None, None, Some(&mut size)).is_ok()
    }
}

/// Wersja Windows do dziennika, np. "Windows 10 Pro 22H2 (build 19045)".
pub fn os_version() -> String {
    use windows::Win32::System::Registry::*;
    let get = |name: &str| -> String {
        unsafe {
            let k = wide("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion");
            let n = wide(name);
            let mut buf = [0u16; 128];
            let mut size = (buf.len() * 2) as u32;
            if RegGetValueW(HKEY_LOCAL_MACHINE, windows::core::PCWSTR(k.as_ptr()), windows::core::PCWSTR(n.as_ptr()), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut size)).is_ok() {
                let len = buf.iter().position(|&c| c == 0).unwrap_or(0);
                String::from_utf16_lossy(&buf[..len])
            } else {
                String::new()
            }
        }
    };
    format!("{} {} (build {})", get("ProductName"), get("DisplayVersion"), get("CurrentBuild"))
}
