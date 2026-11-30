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
