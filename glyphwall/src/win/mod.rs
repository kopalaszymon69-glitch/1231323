//! Część programu specyficzna dla Windows.

mod anim;
mod app;
mod colors;
mod desktop;
mod pause;
mod glyphs;
mod input;
mod media;
mod render;
mod settings;
mod tray;
mod util;
mod wallpaper;
mod weather;
mod widget;

use crate::config::{Config, Paths, Source};
use util::{env_dir, exe_dir, log, wide};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Controls::Dialogs::*;
use windows::Win32::UI::WindowsAndMessaging::*;

fn paths() -> Paths {
    Paths::resolve(exe_dir(), env_dir("APPDATA"), env_dir("LOCALAPPDATA"))
}

pub fn run() {
    let paths = paths();
    util::init_log(paths.log.clone());
    {
        let state_path = paths.state.clone();
        std::panic::set_hook(Box::new(move |info| {
            log(&format!("AWARIA: {info}"));
            // Spróbuj oddać użytkownikowi jego tapetę.
            let st = crate::config::State::load(&state_path);
            if let Some(b) = st.backup {
                wallpaper::Wallpaper::new().restore(&b);
            }
        }));
    }
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(|s| s.as_str()) {
        Some("--render") => {
            let code = match render_cli(&paths, &args[1..]) {
                Ok(()) => 0,
                Err(e) => {
                    log(&format!("--render: {e}"));
                    eprintln!("{e}");
                    1
                }
            };
            std::process::exit(code);
        }
        Some("--pick") => {
            pick_file();
            return;
        }
        Some("--exit") => {
            // Zamyka działający program tak jak "Wyjście" w menu.
            let _ = send_copydata(app::COPY_EXIT, &[]);
            return;
        }
        Some("--restore") => {
            let ok = app::emergency_restore(&paths);
            let text = if ok { "Your previous wallpaper has been restored." } else { "No saved wallpaper backup – nothing to restore." };
            message_box(text);
            return;
        }
        _ => {}
    }
    let file_arg = args.iter().find(|a| !a.starts_with("--")).cloned();

    // Tylko jedna kopia programu naraz – kolejne przekazują plik pierwszej.
    // Wyjątek: jeśli uruchamiasz INNY plik .exe (np. nowszą wersję), stara
    // kopia sama się zamyka i nowa zajmuje jej miejsce.
    let mut _mutex = unsafe { CreateMutexW(None, true, w!("Local\\Glyphwall.SingleInstance")) };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        if file_arg.is_some() {
            forward(file_arg.as_deref());
            return;
        }
        if !hand_over() {
            // Ten sam program już działa (dostał "ping" i pokazał dymek).
            return;
        }
        log("Przejęcie od poprzedniej wersji programu");
        _mutex = unsafe { CreateMutexW(None, true, w!("Local\\Glyphwall.SingleInstance")) };
    }
    log(&format!("Start, wersja {}, {}", env!("CARGO_PKG_VERSION"), util::os_version()));
    app::run(paths, file_arg);
    log("Koniec");
}

fn message_box(text: &str) {
    let t = wide(text);
    unsafe {
        MessageBoxW(None, PCWSTR(t.as_ptr()), w!("Glyphwall"), MB_OK | MB_ICONINFORMATION);
    }
}

/// Przekazuje plik (albo samo "obudź się") do już działającej kopii programu.
fn forward(file: Option<&str>) {
    let data: Vec<u16> = file.map(wide).unwrap_or_default();
    let _ = send_copydata(if file.is_some() { app::COPY_OPEN_FILE } else { app::COPY_PING }, &data);
}

/// Prosi działającą kopię o ustąpienie miejsca, jeśli to inny plik .exe.
/// Zwraca true, gdy stara kopia się zamknęła.
fn hand_over() -> bool {
    let sig = wide(&util::exe_signature());
    match send_copydata(app::COPY_PING, &sig) {
        // Nowsza kopia zgodziła się ustąpić.
        2 => {}
        // Stara wersja programu (nie zna tej prośby) – zamykamy ją tak jak
        // "Wyjście" w menu (przywraca tapetę).
        1 => {
            let _ = send_copydata(app::COPY_EXIT, &[]);
        }
        // Ten sam plik już działa.
        _ => return false,
    }
    // Czekamy, aż stara kopia przywróci tapetę i się zamknie (do 10 s).
    for _ in 0..100 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        if unsafe { FindWindowW(app::CLASS_NAME, PCWSTR::null()) }.is_err() {
            std::thread::sleep(std::time::Duration::from_millis(300));
            return true;
        }
    }
    false
}

fn send_copydata(kind: usize, data: &[u16]) -> isize {
    unsafe {
        let Ok(hwnd) = FindWindowW(app::CLASS_NAME, PCWSTR::null()) else { return 0 };
        let cds = COPYDATASTRUCT {
            dwData: kind,
            cbData: (data.len() * 2) as u32,
            lpData: if data.is_empty() { std::ptr::null_mut() } else { data.as_ptr() as *mut _ },
        };
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        SendMessageW(hwnd, WM_COPYDATA, Some(WPARAM(0)), Some(LPARAM(&cds as *const _ as isize))).0
    }
}

/// Okno "Otwórz plik" (uruchamiane w osobnym procesie).
fn pick_file() {
    let filter: Vec<u16> = "Images and ASCII art (PNG, JPG, GIF, TXT)\0*.png;*.jpg;*.jpeg;*.gif;*.txt;*.asc;*.nfo;*.ans\0All files\0*.*\0\0"
        .encode_utf16()
        .collect();
    let mut buf = vec![0u16; 4096];
    let title = wide("Glyphwall – choose an image, GIF or .txt file");
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: windows::core::PWSTR(buf.as_mut_ptr()),
        nMaxFile: buf.len() as u32,
        lpstrTitle: PCWSTR(title.as_ptr()),
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_EXPLORER | OFN_HIDEREADONLY,
        ..Default::default()
    };
    if unsafe { GetOpenFileNameW(&mut ofn) }.as_bool() {
        let n = buf.iter().position(|&c| c == 0).unwrap_or(0);
        let path = String::from_utf16_lossy(&buf[..n]);
        forward(Some(&path));
    }
}

/// Tryb testowy: renderuje tapetę do pliku PNG bez zmiany pulpitu.
/// `--render <plik|builtin:id> <wyjście.png> <szer> <wys> [klucz=wartość…]`
fn render_cli(paths: &Paths, args: &[String]) -> Result<(), String> {
    if args.len() < 4 {
        return Err("usage: --render <source> <output.png> <width> <height> [key=value…]".into());
    }
    let (mut cfg, _) = Config::load(&paths.config);
    for kv in &args[4..] {
        let Some((k, v)) = kv.split_once('=') else { continue };
        let mut j = serde_json::to_value(&cfg).map_err(|e| e.to_string())?;
        let val: serde_json::Value = serde_json::from_str(v).unwrap_or(serde_json::Value::String(v.to_string()));
        j[k] = val;
        cfg = serde_json::from_value(j).map_err(|e| format!("{k}: {e}"))?;
    }
    let src = match args[0].strip_prefix("builtin:") {
        Some(id) => Source::Builtin { id: id.into() },
        None => Source::File { path: args[0].clone() },
    };
    let w: usize = args[2].parse().map_err(|_| "invalid width")?;
    let h: usize = args[3].parse().map_err(|_| "invalid height")?;
    let t0 = std::time::Instant::now();
    let (grid, mut atlas) = render::build_grid(&src, w, h, 96, &cfg)?;
    render::write_png(&grid, &mut atlas, w, h, cfg.bg(), std::path::Path::new(&args[1]))?;
    log(&format!("--render {}x{} siatka {}x{} komórka {}x{} w {} ms", w, h, grid.cols, grid.rows, atlas.cw, atlas.ch, t0.elapsed().as_millis()));
    Ok(())
}
