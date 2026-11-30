//! Główna logika programu: ukryte okno, reakcja na menu i zdarzenia systemu.

use super::render::{build_grid, write_png};
use super::tray::{self, Cmd, MenuModel, Tray, COLOR_PRESETS, WM_TRAY};
use super::util::{exe_path, log, trim_memory, wide};
use super::wallpaper::{union_rect, Monitor, Wallpaper};
use crate::builtin::{self, BUILTINS};
use crate::charsets::{CHARSETS, CUSTOM_ID};
use crate::config::{Config, MonitorMode, Paths, Source, State};
use crate::decode;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const CLASS_NAME: PCWSTR = w!("AsciiTapetaMain");
pub const COPY_OPEN_FILE: usize = 1;
pub const COPY_PING: usize = 2;
pub const COPY_EXIT: usize = 3;

const WM_RUN_QUEUE: u32 = WM_APP + 2;

const TIMER_TRAY_RETRY: usize = 1;
const TIMER_REAPPLY: usize = 2;
const TIMER_CHECK_WP: usize = 3;

static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

pub struct App {
    hwnd: HWND,
    paths: Paths,
    cfg: Config,
    state: State,
    tray: Tray,
    tray_ok: bool,
    tray_retries: u32,
    pending_balloon: Option<(String, String, bool)>,
    /// Na który monitor trafi nowo wybrana tapeta (None = wszystkie).
    target: Option<usize>,
    monitors: Vec<Monitor>,
    applying: bool,
    /// Czy nasza tapeta jest teraz ustawiona.
    static_active: bool,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Dostęp do stanu programu. Jeśli stan jest już w użyciu (Windows wywołał
/// nas ponownie w trakcie pracy), wiadomość jest pomijana.
fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)))
}

fn monitor_label(i: usize, m: &Monitor) -> String {
    format!("Monitor {} ({}×{})", i + 1, m.w(), m.h())
}

impl App {
    fn balloon(&mut self, title: &str, text: &str, error: bool) {
        if self.tray_ok {
            self.tray.balloon(title, text, error);
        } else {
            self.pending_balloon = Some((title.into(), text.into(), error));
        }
    }

    fn save_cfg(&mut self) {
        if let Err(e) = self.cfg.save(&self.paths.config) {
            log(&format!("Nie zapisano ustawień: {e}"));
        }
    }

    fn menu_model(&mut self) -> MenuModel {
        if self.monitors.is_empty() {
            self.monitors = Wallpaper::new().monitors();
        }
        MenuModel {
            cfg: self.cfg.clone(),
            monitors: self.monitors.iter().enumerate().map(|(i, m)| monitor_label(i, m)).collect(),
            target: self.target,
        }
    }

    fn command(&mut self, cmd: Cmd) {
        log(&format!("Polecenie: {cmd:?}"));
        match cmd {
            Cmd::Load => self.open_picker(),
            Cmd::Recent(i) => {
                if let Some(p) = self.cfg.recent_files.get(i).cloned() {
                    self.set_source(Source::File { path: p });
                }
            }
            Cmd::Builtin(i) => {
                if let Some(b) = BUILTINS.get(i) {
                    self.set_source(Source::Builtin { id: b.id.into() });
                }
            }
            Cmd::Target(t) => self.target = t,
            Cmd::Monitors(m) => {
                self.cfg.monitors = m;
                self.changed();
            }
            Cmd::Charset(i) => {
                self.cfg.charset = match i {
                    Some(i) => CHARSETS[i].id.into(),
                    None => CUSTOM_ID.into(),
                };
                self.changed();
            }
            Cmd::FontSize(s) => {
                self.cfg.font_size = s;
                self.changed();
            }
            Cmd::Colors(i) => {
                let p = &COLOR_PRESETS[i];
                self.cfg.color_mode = p.mode;
                self.cfg.bg_color = crate::color::to_hex(p.bg);
                if p.mode == crate::convert::ColorMode::Mono {
                    self.cfg.fg_color = crate::color::to_hex(p.fg);
                }
                self.changed();
            }
            Cmd::Brightness(v) => {
                self.cfg.brightness = v;
                self.changed();
            }
            Cmd::Contrast(v) => {
                self.cfg.contrast = v;
                self.changed();
            }
            Cmd::Fit(f) => {
                self.cfg.fit = f;
                self.changed();
            }
            Cmd::Invert => {
                self.cfg.invert = !self.cfg.invert;
                self.changed();
            }
            Cmd::Refresh => self.apply(),
            Cmd::OpenConfig => {
                self.save_cfg();
                let p = HSTRING::from(self.paths.config.as_os_str());
                unsafe {
                    ShellExecuteW(None, w!("open"), w!("notepad.exe"), &p, PCWSTR::null(), SW_SHOWNORMAL);
                }
            }
            Cmd::Reload => {
                let (cfg, err) = Config::load(&self.paths.config);
                self.cfg = cfg;
                if let Some(e) = err {
                    self.balloon("Błąd w pliku ustawień", &e, true);
                }
                self.apply();
            }
            Cmd::Exit => self.exit(),
            Cmd::OpenFile(p) => self.open_file(&p),
            Cmd::Ping => self.balloon("AsciiTapeta już działa", "Ikona programu jest w zasobniku obok zegara (czasem pod strzałką ^).", false),
        }
    }

    fn changed(&mut self) {
        self.save_cfg();
        self.apply();
    }

    /// Otwiera okno wyboru pliku w osobnym, krótko żyjącym procesie –
    /// dzięki temu główny program nie ładuje do pamięci rozszerzeń
    /// Eksploratora i zostaje lekki.
    fn open_picker(&mut self) {
        unsafe {
            let _ = AllowSetForegroundWindow(ASFW_ANY);
        }
        if let Err(e) = std::process::Command::new(exe_path()).arg("--pick").spawn() {
            self.balloon("Błąd", &format!("Nie udało się otworzyć okna wyboru pliku: {e}"), true);
        }
    }

    pub fn open_file(&mut self, path: &str) {
        let path = path.trim().trim_matches('"').to_string();
        if path.is_empty() {
            return;
        }
        self.set_source(Source::File { path });
    }

    fn set_source(&mut self, src: Source) {
        if let Source::File { path } = &src {
            let p = Path::new(path);
            let check = match decode::detect(p) {
                Ok(decode::Kind::Text) => decode::load_text(p).map(|_| ()),
                Ok(_) => decode::load_image(p).map(|_| ()),
                Err(e) => Err(e),
            };
            if let Err(e) = check {
                let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                self.balloon("Nie można użyć tego pliku", &format!("{name}: {e}"), true);
                trim_memory();
                return;
            }
            self.cfg.add_recent(path);
        }
        if self.monitors.is_empty() {
            self.monitors = Wallpaper::new().monitors();
        }
        match (self.cfg.monitors, self.target) {
            (MonitorMode::Separate, Some(i)) if i < self.monitors.len() => {
                self.cfg.monitor_sources.insert(self.monitors[i].id.clone(), src);
            }
            _ => {
                self.cfg.source = src;
                self.cfg.monitor_sources.clear();
            }
        }
        self.changed();
    }

    pub fn apply(&mut self) {
        self.applying = true;
        let t0 = std::time::Instant::now();
        let r = self.apply_static();
        self.applying = false;
        match r {
            Ok(warnings) => {
                self.static_active = true;
                if !warnings.is_empty() {
                    self.balloon("Część tapet nie została wczytana", &warnings.join("\n"), true);
                }
                log(&format!("Tapeta ustawiona w {} ms", t0.elapsed().as_millis()));
            }
            Err(e) => {
                log(&format!("Błąd: {e}"));
                self.balloon("Nie udało się ustawić tapety", &e, true);
            }
        }
        self.update_tip();
        trim_memory();
    }

    fn update_tip(&self) {
        let name = match &self.cfg.source {
            Source::Builtin { id } => builtin::name_of(id).to_string(),
            Source::File { path } => Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        };
        self.tray.set_tip(&format!("AsciiTapeta – {name}"));
    }

    fn apply_static(&mut self) -> Result<Vec<String>, String> {
        let wp = Wallpaper::new();
        let mons = wp.monitors();
        self.monitors = mons.clone();
        if self.target.is_some_and(|t| t >= mons.len()) {
            self.target = None;
        }
        let dd = self.paths.data_dir.clone();
        if self.state.backup.is_none() && !wp.is_ours(&mons, &dd) {
            self.state.backup = Some(wp.backup(&mons, &dd));
            self.state.save(&self.paths.state);
        }
        // Nowa nazwa pliku przy każdej zmianie – Windows nie odświeża tapety,
        // jeśli ścieżka się nie zmieniła.
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        let mut warnings = Vec::new();
        let mut created: Vec<PathBuf> = Vec::new();
        if self.cfg.monitors == MonitorMode::Span && mons.len() > 1 {
            let u = union_rect(&mons);
            let (w, h) = ((u.right - u.left) as usize, (u.bottom - u.top) as usize);
            let dpi = mons.iter().find(|m| m.rect.left <= 0 && m.rect.top <= 0 && m.rect.right > 0 && m.rect.bottom > 0).unwrap_or(&mons[0]).dpi;
            let (grid, mut atlas) = build_grid(&self.cfg.source, w, h, dpi, &self.cfg)?;
            let path = dd.join(format!("tapeta_{stamp}_wszystkie.png"));
            write_png(&grid, &mut atlas, w, h, self.cfg.bg(), &path)?;
            wp.set_span(&path)?;
            created.push(path);
        } else {
            let mut items = Vec::new();
            for (i, m) in mons.iter().enumerate() {
                let src = self.cfg.source_for(&m.id).clone();
                let (grid, mut atlas) = match build_grid(&src, m.w(), m.h(), m.dpi, &self.cfg) {
                    Ok(x) => x,
                    Err(e) => {
                        warnings.push(format!("{}: {e}", monitor_label(i, m)));
                        build_grid(&Source::default(), m.w(), m.h(), m.dpi, &self.cfg)?
                    }
                };
                let path = dd.join(format!("tapeta_{stamp}_monitor{}.png", i + 1));
                write_png(&grid, &mut atlas, m.w(), m.h(), self.cfg.bg(), &path)?;
                items.push((m.id.clone(), path.clone()));
                created.push(path);
            }
            wp.set_per_monitor(&items)?;
        }
        cleanup_generated(&dd, &created);
        Ok(warnings)
    }

    fn restore_wallpaper(&mut self) {
        if let Some(b) = self.state.backup.take() {
            Wallpaper::new().restore(&b);
            self.state.save(&self.paths.state);
        }
        self.static_active = false;
        cleanup_generated(&self.paths.data_dir, &[]);
    }

    fn exit(&mut self) {
        self.restore_wallpaper();
        self.tray.remove();
        self.save_cfg();
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }

    fn on_timer(&mut self, id: usize) {
        unsafe {
            let _ = KillTimer(Some(self.hwnd), id);
        }
        match id {
            TIMER_TRAY_RETRY => self.add_tray(),
            TIMER_REAPPLY => {
                self.monitors.clear();
                if self.static_active {
                    self.apply();
                }
            }
            TIMER_CHECK_WP => {
                if self.static_active && !self.applying {
                    let wp = Wallpaper::new();
                    let mons = wp.monitors();
                    if !wp.is_ours(&mons, &self.paths.data_dir) {
                        // Użytkownik sam wybrał tapetę w ustawieniach Windows –
                        // nie walczymy z nim i nie "przywracamy" starej.
                        log("Tapeta zmieniona poza programem");
                        self.state.backup = None;
                        self.state.save(&self.paths.state);
                        self.static_active = false;
                        self.balloon(
                            "Tapeta zmieniona w ustawieniach Windows",
                            "AsciiTapeta nie będzie jej nadpisywać. Aby wrócić do ASCII, wybierz tapetę z menu.",
                            false,
                        );
                    }
                }
            }
            _ => {}
        }
    }

    fn add_tray(&mut self) {
        self.tray_ok = self.tray.add();
        if self.tray_ok {
            self.update_tip();
            if let Some((t, m, e)) = self.pending_balloon.take() {
                self.tray.balloon(&t, &m, e);
            }
        } else if self.tray_retries < 60 {
            self.tray_retries += 1;
            unsafe {
                SetTimer(Some(self.hwnd), TIMER_TRAY_RETRY, 2000, None);
            }
        }
    }
}

/// Usuwa wygenerowane przez nas pliki tapet (poza podanymi).
fn cleanup_generated(dir: &Path, keep: &[PathBuf]) {
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if name.starts_with("tapeta_") && name.ends_with(".png") && !keep.contains(&p) {
                let _ = std::fs::remove_file(&p);
            }
        }
    }
}

fn show_menu(hwnd: HWND) {
    let Some(model) = with_app(|a| a.menu_model()) else { return };
    if let Some(cmd) = tray::show_menu(hwnd, &model) {
        defer(hwnd, cmd);
    }
}

thread_local! {
    static QUEUE: RefCell<std::collections::VecDeque<Cmd>> = const { RefCell::new(std::collections::VecDeque::new()) };
}

/// Polecenia wykonujemy z kolejki, a nie od razu: w trakcie obsługi
/// wiadomości wysłanej przez inny proces (np. WM_COPYDATA) Windows
/// blokuje wywołania COM do Eksploratora, a ustawianie tapety ich wymaga.
fn defer(hwnd: HWND, cmd: Cmd) {
    QUEUE.with(|q| q.borrow_mut().push_back(cmd));
    unsafe {
        let _ = PostMessageW(Some(hwnd), WM_RUN_QUEUE, WPARAM(0), LPARAM(0));
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TRAY => {
            match lp.0 as u32 {
                WM_RBUTTONUP | WM_CONTEXTMENU => show_menu(hwnd),
                WM_LBUTTONDBLCLK => defer(hwnd, Cmd::Load),
                _ => {}
            }
            LRESULT(0)
        }
        WM_RUN_QUEUE => {
            while let Some(cmd) = QUEUE.with(|q| q.borrow_mut().pop_front()) {
                with_app(|a| a.command(cmd));
            }
            LRESULT(0)
        }
        WM_COPYDATA => {
            let cds = &*(lp.0 as *const COPYDATASTRUCT);
            let text = if cds.lpData.is_null() || cds.cbData < 2 {
                String::new()
            } else {
                let s = std::slice::from_raw_parts(cds.lpData as *const u16, cds.cbData as usize / 2);
                String::from_utf16_lossy(s).trim_end_matches('\0').to_string()
            };
            match cds.dwData {
                COPY_OPEN_FILE => defer(hwnd, Cmd::OpenFile(text)),
                COPY_EXIT => defer(hwnd, Cmd::Exit),
                COPY_PING => defer(hwnd, Cmd::Ping),
                _ => {}
            }
            LRESULT(1)
        }
        WM_TIMER => {
            with_app(|a| a.on_timer(wp.0));
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            // Zmiana rozdzielczości / podłączenie monitora: przerysuj po chwili.
            SetTimer(Some(hwnd), TIMER_REAPPLY, 2000, None);
            LRESULT(0)
        }
        WM_SETTINGCHANGE => {
            if wp.0 == SPI_SETDESKWALLPAPER.0 as usize {
                let busy = with_app(|a| a.applying).unwrap_or(true);
                if !busy {
                    SetTimer(Some(hwnd), TIMER_CHECK_WP, 1500, None);
                }
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_QUERYENDSESSION => LRESULT(1),
        WM_ENDSESSION => {
            if wp.0 != 0 {
                // Wylogowanie/wyłączenie: jeśli program nie startuje z Windows,
                // przywracamy tapetę użytkownika.
                with_app(|a| {
                    if !a.cfg.autostart {
                        a.restore_wallpaper();
                    }
                    a.save_cfg();
                });
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        m if m != 0 && m == TASKBAR_CREATED.load(Ordering::Relaxed) => {
            // Eksplorator został uruchomiony ponownie – ikona zniknęła.
            with_app(|a| {
                a.tray_retries = 0;
                a.add_tray();
            });
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

pub fn run(paths: Paths, file_arg: Option<String>) {
    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let big_icon = LoadIconW(Some(hinst.into()), PCWSTR(1 as _)).unwrap_or_default();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: hinst.into(),
            lpszClassName: CLASS_NAME,
            hIcon: big_icon,
            ..Default::default()
        };
        RegisterClassW(&wc);
        let tb = wide("TaskbarCreated");
        TASKBAR_CREATED.store(RegisterWindowMessageW(PCWSTR(tb.as_ptr())), Ordering::Relaxed);
        let hwnd = match CreateWindowExW(
            WS_EX_TOOLWINDOW,
            CLASS_NAME,
            w!("AsciiTapeta"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(hinst.into()),
            None,
        ) {
            Ok(h) => h,
            Err(e) => {
                log(&format!("Nie można utworzyć okna: {e}"));
                return;
            }
        };
        let cx = GetSystemMetrics(SM_CXSMICON);
        let cy = GetSystemMetrics(SM_CYSMICON);
        let small_icon = LoadImageW(Some(hinst.into()), PCWSTR(1 as _), IMAGE_ICON, cx, cy, LR_DEFAULTCOLOR)
            .map(|h| HICON(h.0))
            .unwrap_or(big_icon);

        let first_run = !paths.config.exists();
        let (cfg, cfg_err) = Config::load(&paths.config);
        let state = State::load(&paths.state);
        let app = App {
            hwnd,
            tray: Tray::new(hwnd, small_icon),
            paths,
            cfg,
            state,
            tray_ok: false,
            tray_retries: 0,
            pending_balloon: None,
            target: None,
            monitors: Vec::new(),
            applying: false,
            static_active: false,
        };
        APP.with(|a| *a.borrow_mut() = Some(app));
        with_app(|a| {
            a.add_tray();
            a.save_cfg();
            if let Some(e) = cfg_err {
                a.balloon("Błąd w pliku ustawień", &e, true);
            } else if first_run {
                a.balloon(
                    "AsciiTapeta działa",
                    "Kliknij PRAWYM przyciskiem myszy ikonę programu w zasobniku (obok zegara), aby wybrać obraz.",
                    false,
                );
            }
            match &file_arg {
                Some(f) => a.open_file(f),
                None => a.apply(),
            }
        });

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        APP.with(|a| a.borrow_mut().take());
    }
}

/// Zapasowe przywrócenie tapety (np. po awarii programu).
pub fn emergency_restore(paths: &Paths) -> bool {
    let mut st = State::load(&paths.state);
    if let Some(b) = st.backup.take() {
        Wallpaper::new().restore(&b);
        st.save(&paths.state);
        cleanup_generated(&paths.data_dir, &[]);
        true
    } else {
        false
    }
}
