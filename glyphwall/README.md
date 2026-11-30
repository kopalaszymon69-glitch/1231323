# Glyphwall

Lekki program dla Windows 10/11, który zamienia obrazy, GIF-y i pliki tekstowe
na tapetę z ASCII artu. Jeden plik `Glyphwall.exe` (ok. 1 MB), bez instalacji,
bez dodatkowych bibliotek.

> **Stan: etap 2 z 4.** Działa tapeta statyczna i animowana (50+ wbudowanych
> tapet, GIF-y, efekty na zdjęciach, przyciski na pulpicie, kolory).
> Okno ustawień i autostart (etap 3) są w przygotowaniu.

---

## 1. Pobranie programu

1. Otwórz w przeglądarce stronę repozytorium na GitHubie i zaloguj się.
2. Przełącz gałąź na **`claude/hopeful-bell-k5zzv1`** (przycisk z nazwą gałęzi
   nad listą plików).
3. Wejdź kolejno w folder **`glyphwall`** → **`dist`** → kliknij
   **`Glyphwall.exe`**.
4. Kliknij przycisk **Download raw file** (ikonka strzałki w dół, po prawej).
5. Utwórz folder, np. `C:\Glyphwall`, i przenieś do niego pobrany plik.
   (Obok `.exe` program zapisze swój plik ustawień `Glyphwall.json`).

## 2. Pierwsze uruchomienie

1. Kliknij dwukrotnie `Glyphwall.exe`.
2. Windows może pokazać niebieskie okno **„System Windows ochronił ten
   komputer”**. To normalne dla programów bez płatnego podpisu cyfrowego.
   Kliknij **Więcej informacji** → **Uruchom mimo to**.
3. Tapeta zmieni się na ciemny, minimalistyczny ekran powitalny, a w prawym dolnym rogu
   (obok zegara) pojawi się ikona programu: czarny kwadrat z zielonym `>_`.
   Jeśli jej nie widzisz, kliknij strzałkę **^** obok zegara.
4. Nad zegarem, na pulpicie, pojawią się **przyciski**:
   ◀ nazwa tapety ▶ (poprzednia / następna tapeta), ❚❚ (pauza),
   trzy kolorowe kropki (kolory tapety) i ≡ (menu).

## 3. Obsługa

Kliknij ikonę programu **prawym** przyciskiem myszy:

| Pozycja menu | Co robi |
|---|---|
| **Tapety animowane** | 50+ wbudowanych tapet w kategoriach (Matrix, deszcz, ognisko, galaktyka, plazma, zegary…) |
| **Efekt na obrazie** | deszcz znaków, migotanie albo fale na Twoim zdjęciu / tekście |
| **Tryb animowany / statyczny** | animacja za ikonami albo zwykła tapeta (0% CPU) |
| **Pauza** | zatrzymuje animację |
| **Kolory tapety…** | zmiana koloru każdego elementu bieżącej tapety (działa od razu) |
| **Przyciski na pulpicie** | pokazuje/ukrywa przyciski nad zegarem |
| **Płynność animacji (FPS)** | od 10 do 240 klatek na sekundę (więcej = płynniej, ale więcej CPU) |
| **Automatyczna pauza** | pauza, gdy gra/film jest na pełnym ekranie, pulpit zasłonięty oknem, ekran zablokowany albo laptop na baterii |
| **Wczytaj obraz / GIF / TXT…** | wybór pliku (PNG, JPG, GIF, TXT); to samo robi podwójne kliknięcie ikony |
| **Ostatnie pliki** | szybki powrót do 10 ostatnio użytych plików |
| **Wbudowane tapety** | tapety wbudowane w program |
| **Kilka monitorów** | osobna tapeta na każdym monitorze albo jedna rozciągnięta; tu też wybierasz, na który monitor trafi następna tapeta |
| **Zestaw znaków** | z jakich znaków jest zbudowany obraz (standardowy, szczegółowy, bloki ░▒▓█, kropki…) |
| **Rozmiar czcionki** | mniejsza czcionka = więcej szczegółów |
| **Kolory** | kolory z oryginalnego obrazu albo jeden kolor (zielony terminal, bursztyn, czarny na białym…) |
| **Jasność / Kontrast** | rozjaśnienie, przyciemnienie, wyostrzenie obrazu |
| **Dopasowanie obrazu** | wypełnij ekran / zmieść cały obraz / rozciągnij |
| **Odwróć jasność** | jasne miejsca stają się ciemne i odwrotnie |
| **Odśwież tapetę** | przerysowuje tapetę |
| **Otwórz plik ustawień (JSON)** | otwiera ustawienia w Notatniku |
| **Wczytaj ustawienia ponownie** | po zapisaniu zmian w Notatniku |
| **Wyjście** | zamyka program i **przywraca Twoją poprzednią tapetę** |

**Szybki sposób:** przeciągnij obraz albo plik `.txt` myszką na plik
`Glyphwall.exe` – od razu stanie się tapetą.

### Ile to zużywa?

* **Tryb statyczny:** program raz rysuje obraz PNG w rozdzielczości monitora i
  ustawia go jako zwykłą tapetę Windows. Potem tylko czeka: **0% CPU**, ok. 1 MB RAM.
* **Tryb animowany:** przy 12 FPS zwykle **0,02–0,6% CPU** i **ok. 2 MB RAM**
  (pomiar na Windows 11 24H2). Rysowane są tylko zmienione znaki.
* Gdy pulpit jest zasłonięty, ekran zablokowany albo działa gra na pełnym
  ekranie, animacja staje – **0% CPU**.

### Gdy coś pójdzie nie tak

* **Tapeta nie wróciła** (np. po awarii prądu): uruchom program jeszcze raz i
  wybierz **Wyjście** – przywróci kopię. Możesz też w oknie *Uruchom*
  (klawisze **Win + R**) wpisać ścieżkę do programu z dopiskiem `--restore`,
  np. `C:\Glyphwall\Glyphwall.exe --restore`.
* **Dziennik zdarzeń** (przydaje się do zgłaszania błędów):
  `%LOCALAPPDATA%\Glyphwall\Glyphwall.log` – wpisz tę ścieżkę w pasek
  adresu Eksploratora plików.
* Jeśli w ustawieniach Windows wybierzesz inną tapetę, program to zauważy i
  nie będzie jej nadpisywał.

## 4. Plik ustawień `Glyphwall.json`

Leży obok `Glyphwall.exe` (a jeśli tam nie można zapisywać, np. w
`Program Files` – w `%APPDATA%\Glyphwall`). Najważniejsze pola:

| Pole | Znaczenie | Przykład |
|---|---|---|
| `font` | nazwa czcionki | `"Consolas"` |
| `font_size` | rozmiar czcionki w pikselach (4–96) | `14` |
| `charset` | `standard`, `detailed`, `blocks`, `simple`, `dots`, `binary`, `lines`, `letters`, `custom` | `"standard"` |
| `custom_charset` | własne znaki (gdy `charset` = `custom`) | `" .:oO@"` |
| `brightness`, `contrast` | od -100 do 100 | `20` |
| `invert` | odwrócenie jasności | `false` |
| `color_mode` | `mono` (jeden kolor) albo `original` (kolory obrazu) | `"mono"` |
| `fg_color`, `bg_color` | kolor znaków i tła | `"#33FF66"` |
| `fit` | `fill`, `fit`, `stretch` | `"fill"` |
| `text_autosize` | pliki .txt wypełniają ekran | `true` |
| `monitors` | `separate` albo `span` | `"separate"` |

Po zmianie zapisz plik (Ctrl+S) i wybierz w menu **Wczytaj ustawienia ponownie**.

## 5. Dla ciekawych: jak to jest zbudowane

* Język **Rust** + bezpośrednio Win32/GDI → jeden mały `.exe`, brak runtime'u.
* `src/convert.rs` – obraz → znaki (program mierzy, ile „atramentu” ma każdy
  znak w czcionce, i dobiera najlepiej pasujący),
* `src/raster.rs` – każdy znak rysowany czcionką systemową tylko raz (cache),
* `src/render.rs` – zapis PNG pasek po pasku (mało pamięci nawet przy 4K),
* `src/win/wallpaper.rs` – ustawianie tapety na każdym monitorze
  (`IDesktopWallpaper`), kopia i przywracanie tapety użytkownika,
* `src/win/tray.rs`, `src/win/app.rs` – ikona w zasobniku, menu, zdarzenia.
