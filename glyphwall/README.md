# Glyphwall

A lightweight ASCII-art wallpaper engine for Windows 10/11.
Animated wallpapers live **behind your desktop icons**, images/GIFs/text files
become ASCII art, and everything runs from a single ~1.7 MB `Glyphwall.exe`:
no installer, no runtimes.

---

## Highlights

* **60+ built-in animated wallpapers** in categories: Flowers & Ornaments,
  Sakura & Japan, Code & Terminals (Matrix…), Weather & Nature, Underwater,
  Space, Demoscene & Geometry, Algorithms, Gadgets (clocks, radar, ECG…).
* **Your own images** (PNG, JPG, GIF) converted to ASCII – character sets,
  brightness/contrast, invert, single-color or original colors.
  **Animated GIFs** play as ASCII animations (frames are converted once, on load).
* **ASCII art from `.txt` files** (UTF-8, UTF-16, CP437/NFO, CP1250).
* **Image effects:** character rain, gentle flicker or slow waves over your picture.
* **Desktop buttons** above the clock: ◀ name ▶ · pause · colors · menu.
* **Wallpaper colors:** change the color of every element of any wallpaper.
* **Frame rate** from 10 to 240 FPS.
* **Auto-pause** when a game/video is full screen, the desktop is covered,
  the screen is locked/off, or the laptop is on battery.
* **Static mode:** renders a PNG at your monitor's resolution and sets it as a
  normal Windows wallpaper – 0% CPU afterwards.
* **Multiple monitors:** a separate wallpaper per monitor, or one spanning all.
* **Restores your original wallpaper** on exit (even after a crash).

## Resource usage

Measured on Windows 11 24H2 (4-core VM, no GPU), default 12 FPS:

| State | CPU (whole processor) | RAM |
|---|---|---|
| Static mode | 0% | ~1 MB |
| Animated, typical wallpaper | 0.02–0.6% | ~1.5–2 MB |
| Desktop covered / game full screen | 0% (paused) | ~1.5 MB |

Only the characters that changed since the previous frame are redrawn, and the
program does not wake up at all while paused.

## Getting started

1. Download `glyphwall/dist/Glyphwall.exe` from this repository
   (open the file on GitHub → **Download raw file**).
2. Put it in its own folder, e.g. `C:\Glyphwall` – the settings file
   `Glyphwall.json` is saved next to the `.exe`.
3. Double-click `Glyphwall.exe`. If Windows shows **"Windows protected your
   PC"**, click **More info → Run anyway** (the program is not code-signed).
4. Use the **buttons above the clock** or **right-click the tray icon** (`>_`,
   next to the clock – sometimes hidden under the **^** arrow).

Quick tip: drag an image or `.txt` file onto `Glyphwall.exe` to use it as the
wallpaper right away.

## Menu

| Item | What it does |
|---|---|
| **Animated wallpapers** | all built-in wallpapers, by category |
| **Load image / GIF / TXT…** | use your own file (double-clicking the tray icon does the same) |
| **Recent files** | the last 10 files you used |
| **Image effect** | character rain, gentle flicker or slow waves over your image |
| **Animated / Static mode** | animation behind the icons, or a plain Windows wallpaper (0% CPU) |
| **Pause** | stops the animation |
| **Wallpaper colors…** | change the color of every element of the current wallpaper (applies instantly) |
| **Desktop buttons** | show/hide the buttons above the clock |
| **Frame rate (FPS)** | 10–240 FPS (higher = smoother, but more CPU) |
| **Auto-pause** | choose when the animation pauses by itself |
| **Multiple monitors** | separate wallpapers or one spanning all monitors |
| **Appearance** | character size, character set, colors, brightness, contrast, fit and invert for images/text |
| **Exit** | closes Glyphwall and **restores your previous wallpaper** |

## Troubleshooting

* **Wallpaper not restored** (e.g. after a power cut): start Glyphwall again and
  choose **Exit**, or press **Win + R** and run
  `C:\Glyphwall\Glyphwall.exe --restore`.
* **Log file** (useful for bug reports): `%LOCALAPPDATA%\Glyphwall\Glyphwall.log`.
* If you pick a different wallpaper in Windows Settings, Glyphwall notices and
  will not overwrite it.

## Settings file (`Glyphwall.json`)

Saved next to `Glyphwall.exe` (or in `%APPDATA%\Glyphwall` if that folder is
read-only). After editing it, choose **Reload settings** in the menu.

| Field | Meaning | Example |
|---|---|---|
| `mode` | `animated` or `static` | `"animated"` |
| `fps` | frames per second (1–240) | `12` |
| `font`, `font_size` | font name and character size in pixels | `"Consolas"`, `14` |
| `charset` | `standard`, `detailed`, `blocks`, `simple`, `dots`, `binary`, `lines`, `letters`, `custom` | `"standard"` |
| `custom_charset` | your own characters (when `charset` is `custom`) | `" .:oO@"` |
| `brightness`, `contrast` | −100…100 | `20` |
| `invert` | invert brightness | `false` |
| `color_mode` | `mono` (one color) or `original` (image colors) | `"mono"` |
| `fg_color`, `bg_color` | character and background color | `"#33FF66"` |
| `fit` | `fill`, `fit`, `stretch` | `"fill"` |
| `overlay_effect` | `none`, `rain`, `flicker`, `waves` | `"none"` |
| `monitors` | `separate` or `span` | `"separate"` |
| `pause_fullscreen`, `pause_covered`, `pause_locked`, `pause_battery` | auto-pause rules | `true` |
| `show_buttons` | desktop buttons | `true` |
| `effect_colors` | your custom colors per wallpaper | `{"matrix": {"head": "#FFFFFF"}}` |

## How it works

* Written in **Rust** using the Win32 API and GDI directly – one small native
  `.exe`, no runtime, tiny memory footprint.
* Every character glyph is rasterized once and cached; drawing a cell is a
  simple two-color blend.
* The animation window is placed between the wallpaper and the desktop icons
  (`WorkerW` on Windows 10, the layered `Progman` child on Windows 11 24H2+).
* Frames are timed with a high-resolution waitable timer; only changed cells
  are sent to the screen, choosing per band between one rectangle or short runs,
  whichever is cheaper.

Project layout: `src/effects/` (wallpapers), `src/convert.rs` (image → ASCII),
`src/raster.rs` (glyph cache), `src/render.rs` (PNG export, GIF frames),
`src/win/` (Windows: desktop layer, animation, tray menu, buttons, colors window).

## Building from source

1. Install Rust from <https://rustup.rs> (accept the defaults; it offers to
   install the Visual Studio C++ Build Tools – say yes).
2. Download this repository (**Code → Download ZIP**) and unzip it.
3. Open the `glyphwall` folder, type `cmd` in the Explorer address bar, press
   Enter, then run `cargo build --release`.
4. The program is in `target\release\Glyphwall.exe`.
