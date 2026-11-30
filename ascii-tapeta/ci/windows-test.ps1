# Test AsciiTapety na Windows: uruchomienie, zrzuty ekranu, pomiar CPU/RAM, przywrócenie tapety.
$ErrorActionPreference = 'Continue'
$root = (Resolve-Path "$PSScriptRoot\..").Path
$out = "$root\ci-results"
Remove-Item -Recurse -Force $out -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $out | Out-Null
$work = "$env:RUNNER_TEMP\asciitapeta"
New-Item -ItemType Directory -Force $work | Out-Null
Copy-Item "$root\dist\AsciiTapeta.exe" $work
$exe = "$work\AsciiTapeta.exe"
$results = "$out\wyniki.txt"
Add-Type -AssemblyName System.Windows.Forms, System.Drawing

function Log($msg) { $msg | Out-File -Append -Encoding utf8 $results; Write-Output $msg }
function Shot($name) {
  try {
    $b = [System.Windows.Forms.SystemInformation]::VirtualScreen
    $bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($b.Left, $b.Top, 0, 0, $bmp.Size)
    $small = New-Object System.Drawing.Bitmap $bmp, ([int]($b.Width / 2)), ([int]($b.Height / 2))
    $small.Save("$out\$name.png", [System.Drawing.Imaging.ImageFormat]::Png)
    $g.Dispose(); $bmp.Dispose(); $small.Dispose()
  } catch { Log "Zrzut $name nieudany: $_" }
}
function Wall { (Get-ItemProperty 'HKCU:\Control Panel\Desktop').WallPaper }
function Measure-App($label, $seconds) {
  $p = Get-Process AsciiTapeta -ErrorAction SilentlyContinue | Select-Object -First 1
  if (-not $p) { Log "$label : proces nie działa"; return }
  $c0 = $p.TotalProcessorTime.TotalMilliseconds
  Start-Sleep $seconds
  $p.Refresh()
  $c1 = $p.TotalProcessorTime.TotalMilliseconds
  $cores = [Environment]::ProcessorCount
  $cpu = [math]::Round(($c1 - $c0) / ($seconds * 1000) / $cores * 100, 3)
  $ws = [math]::Round($p.WorkingSet64 / 1MB, 1)
  $priv = [math]::Round($p.PrivateMemorySize64 / 1MB, 1)
  $pws = (Get-Counter "\Process(AsciiTapeta)\Working Set - Private" -ErrorAction SilentlyContinue).CounterSamples[0].CookedValue
  $pwsMb = [math]::Round($pws / 1MB, 1)
  Log ("{0}: CPU {1}% (z {2} rdzeni, {3}s), RAM (Menedżer zadań) {4} MB, zestaw roboczy {5} MB, prywatne {6} MB" -f $label, $cpu, $cores, $seconds, $pwsMb, $ws, $priv)
  "::notice title=$label::CPU $cpu%, RAM $pwsMb MB (prywatny zestaw roboczy)" | Write-Output
}

Log ("System: " + (Get-CimInstance Win32_OperatingSystem).Caption + " " + [Environment]::OSVersion.Version)
Log ("Ekran: " + [System.Windows.Forms.SystemInformation]::VirtualScreen)
Log ("Explorer działa: " + [bool](Get-Process explorer -ErrorAction SilentlyContinue))
(New-Object -ComObject Shell.Application).MinimizeAll()
Start-Sleep 2
Log "Tapeta przed: $(Wall)"
Shot "0_przed"

Start-Process $exe
Start-Sleep 12
Log "Tapeta po starcie: $(Wall)"
Shot "1_start_ekran_powitalny"
Measure-App "Tryb statyczny (ekran powitalny)" 60

Start-Process $exe -ArgumentList "`"$root\ci\krajobraz.jpg`"" -Wait
Start-Sleep 10
Log "Tapeta po wczytaniu JPG: $(Wall)"
Shot "2_obraz_jpg"

Start-Process $exe -ArgumentList "`"$root\ci\napis.txt`"" -Wait
Start-Sleep 10
Log "Tapeta po wczytaniu TXT: $(Wall)"
Shot "3_tekst_txt"
Measure-App "Tryb statyczny (po 3 zmianach tapety)" 30

# --- Menu w zasobniku i okno wyboru pliku (symulacja kliknięć) ---
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class W {
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
}
"@
$h = [W]::FindWindow("AsciiTapetaMain", [NullString]::Value)
Log "Okno programu znalezione: $($h -ne [IntPtr]::Zero)"
$sb = [System.Windows.Forms.SystemInformation]::VirtualScreen
[W]::SetCursorPos($sb.Width - 300, $sb.Height - 60) | Out-Null
# prawy przycisk na ikonie (WM_APP+1, WM_RBUTTONUP)
[W]::PostMessage($h, 0x8001, [IntPtr]1, [IntPtr]0x205) | Out-Null
Start-Sleep 2
Shot "5_menu"
# otwórz podmenu "Kolory" (strzałkami) i zrób zrzut
[System.Windows.Forms.SendKeys]::SendWait("{UP}{UP}{UP}{UP}{UP}{UP}{UP}{UP}{UP}{UP}{RIGHT}")
Start-Sleep 1
Shot "6_podmenu"
[System.Windows.Forms.SendKeys]::SendWait("{ESC}{ESC}{ESC}")
Start-Sleep 1
# podwójne kliknięcie ikony = okno wyboru pliku (WM_LBUTTONDBLCLK)
[W]::PostMessage($h, 0x8001, [IntPtr]1, [IntPtr]0x203) | Out-Null
Start-Sleep 4
Shot "7_wybor_pliku"
[System.Windows.Forms.SendKeys]::SendWait("$root\ci\krajobraz.jpg{ENTER}")
Start-Sleep 8
Log "Tapeta po wyborze pliku w oknie: $(Wall)"
Shot "8_po_wyborze"
Log "Ostatnie pliki w ustawieniach: $((Get-Content "$work\AsciiTapeta.json" | ConvertFrom-Json).recent_files -join ' | ')"

Start-Process $exe -ArgumentList "--exit" -Wait
Start-Sleep 8
Log "Proces po wyjściu działa: $([bool](Get-Process AsciiTapeta -ErrorAction SilentlyContinue))"
Log "Tapeta po wyjściu: $(Wall)"
Shot "4_po_wyjsciu"

$cfg = Get-ChildItem $work -Filter *.json | Select-Object -First 1
if ($cfg) { Copy-Item $cfg.FullName "$out\AsciiTapeta.json" }
$log = "$env:LOCALAPPDATA\AsciiTapeta\AsciiTapeta.log"
if (Test-Path $log) { Copy-Item $log "$out\AsciiTapeta.log" }
Get-Content $results | ForEach-Object { "::notice::$_" }
