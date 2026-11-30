# Test Glyphwall na Windows: tryb animowany (za ikonami), pauza przy zasłonięciu,
# GIF, efekt na zdjęciu, tryb statyczny, przywrócenie tapety, pomiary CPU/RAM.
param([string]$Effects = "")
$ErrorActionPreference = 'Continue'
$root = (Resolve-Path "$PSScriptRoot\..").Path
$out = "$root\ci-results"
Remove-Item -Recurse -Force $out -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $out | Out-Null
$work = "$env:RUNNER_TEMP\glyphwall"
New-Item -ItemType Directory -Force $work | Out-Null
# Wersja testowa (jeśli jest) ma pierwszeństwo przed wydaną w dist\.
$src = if (Test-Path "$root\ci\Glyphwall-test.exe") { "$root\ci\Glyphwall-test.exe" } else { "$root\dist\Glyphwall.exe" }
Copy-Item $src "$work\Glyphwall.exe"
$exe = "$work\Glyphwall.exe"
$cfgPath = "$work\Glyphwall.json"
$results = "$out\wyniki.txt"
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class W {
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, uint d, IntPtr e);
}
"@

function Log($msg) { $msg | Out-File -Append -Encoding utf8 $results; Write-Output $msg }
function Shot($name) {
  try {
    $b = [System.Windows.Forms.SystemInformation]::VirtualScreen
    $bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($b.Left, $b.Top, 0, 0, $bmp.Size)
    $bmp.Save("$out\$name.png", [System.Drawing.Imaging.ImageFormat]::Png)
    $g.Dispose(); $bmp.Dispose()
  } catch { Log "Zrzut $name nieudany: $_" }
}
function Wall { (Get-ItemProperty 'HKCU:\Control Panel\Desktop').WallPaper }
function Measure-App($label, $seconds) {
  $p = Get-Process Glyphwall -ErrorAction SilentlyContinue | Select-Object -First 1
  if (-not $p) { Log "$label : proces nie działa"; return }
  $c0 = $p.TotalProcessorTime.TotalMilliseconds
  Start-Sleep $seconds
  $p.Refresh()
  $c1 = $p.TotalProcessorTime.TotalMilliseconds
  $cores = [Environment]::ProcessorCount
  $cpu = [math]::Round(($c1 - $c0) / ($seconds * 1000) / $cores * 100, 2)
  $core1 = [math]::Round(($c1 - $c0) / ($seconds * 1000) * 100, 2)
  $pws = (Get-Counter "\Process(Glyphwall)\Working Set - Private" -ErrorAction SilentlyContinue).CounterSamples[0].CookedValue
  $pwsMb = [math]::Round($pws / 1MB, 1)
  $priv = [math]::Round($p.PrivateMemorySize64 / 1MB, 1)
  Log ("{0}: CPU {1}% całego procesora ({2}% jednego rdzenia, {3} rdzenie), RAM {4} MB (prywatne {5} MB)" -f $label, $cpu, $core1, $cores, $pwsMb, $priv)
}
function Set-Cfg($props) {
  $c = Get-Content $cfgPath -Raw | ConvertFrom-Json
  foreach ($k in $props.Keys) { $c.$k = $props[$k] }
  $c | ConvertTo-Json -Depth 6 | Set-Content -Encoding utf8 $cfgPath
}
function Start-App { Start-Process $exe; Start-Sleep 8 }
function Stop-App { Start-Process $exe -ArgumentList "--exit" -Wait; Start-Sleep 4 }

Log ("System: " + (Get-CimInstance Win32_OperatingSystem).Caption + " " + [Environment]::OSVersion.Version)
Log ("Ekran: " + [System.Windows.Forms.SystemInformation]::VirtualScreen)
(New-Object -ComObject Shell.Application).MinimizeAll()
Start-Sleep 2
Log "Tapeta przed: $(Wall)"

# 1. Pierwsze uruchomienie: animowany ekran powitalny
Start-App
Shot "1_powitanie_animowane"
Measure-App "Ekran powitalny (animowany kursor)" 20

# 2. Wbudowane tapety animowane
$list = if ($Effects) { $Effects -split ',' } else { @('matrix', 'radar', 'synthwave') }
$i = 0
foreach ($e in $list) {
  Stop-App
  Set-Cfg @{ source = @{ type = 'builtin'; id = $e } }
  Start-App
  Start-Sleep 4
  if ($i -lt 12) { Shot ("2_" + $e) }
  Measure-App "Tapeta '$e'" 15
  $i++
}

# 3. Pauza, gdy pulpit zasłania zmaksymalizowane okno
$np = Start-Process notepad -WindowStyle Maximized -PassThru
Start-Sleep 5
Shot "3_zasloniety"
Measure-App "Pulpit zasłonięty oknem (powinna być pauza)" 15
Stop-Process -Id $np.Id -Force -ErrorAction SilentlyContinue
(New-Object -ComObject Shell.Application).MinimizeAll()
Start-Sleep 4
Measure-App "Po odsłonięciu pulpitu" 10

# 4. Zdjęcie + deszcz Matrix
Stop-App
Set-Cfg @{ overlay_effect = 'rain'; color_mode = 'original' }
Start-Process $exe -ArgumentList "`"$root\ci\krajobraz.jpg`""
Start-Sleep 10
Shot "4_zdjecie_deszcz"
Measure-App "Zdjęcie + deszcz znaków" 15

# 5. Animowany GIF
Stop-App
Set-Cfg @{ overlay_effect = 'none' }
Start-Process $exe -ArgumentList "`"$root\ci\pilka.gif`""
Start-Sleep 10
Shot "5_gif"
Measure-App "Animowany GIF" 15

# 5b. Przyciski na pulpicie: następna tapeta, kolory
function Click-Btn($name) {
  $line = Get-Content "$env:LOCALAPPDATA\Glyphwall\Glyphwall.log" | Select-String "Przyciski:" | Select-Object -Last 1
  if (-not $line) { Log "Brak informacji o przyciskach"; return }
  $m = [regex]::Match($line.Line, "$name=(\d+),(\d+)")
  if (-not $m.Success) { Log "Nie znaleziono przycisku $name"; return }
  [W]::SetCursorPos([int]$m.Groups[1].Value, [int]$m.Groups[2].Value) | Out-Null
  Start-Sleep -Milliseconds 300
  [W]::mouse_event(0x0002, 0, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 80
  [W]::mouse_event(0x0004, 0, 0, 0, [IntPtr]::Zero)
}
Stop-App
Set-Cfg @{ source = @{ type = 'builtin'; id = 'matrix' } }
Start-App
Log ((Get-Content "$env:LOCALAPPDATA\Glyphwall\Glyphwall.log" | Select-String "Przyciski:" | Select-Object -Last 1).Line)
Click-Btn "Next"
Start-Sleep 4
Shot "5b_przycisk_nastepna"
Click-Btn "Next"
Start-Sleep 4
Shot "5c_przycisk_nastepna2"
Log "Tapeta po 2× Następna: $((Get-Content $cfgPath -Raw | ConvertFrom-Json).source.id)"
Click-Btn "Colors"
Start-Sleep 3
Shot "5d_okno_kolorow"
[System.Windows.Forms.SendKeys]::SendWait("%{F4}")
Start-Sleep 1

# 6. Menu w zasobniku
$h = [W]::FindWindow("GlyphwallMain", [NullString]::Value)
$sb = [System.Windows.Forms.SystemInformation]::VirtualScreen
[W]::SetCursorPos($sb.Width - 300, $sb.Height - 60) | Out-Null
[W]::PostMessage($h, 0x8001, [IntPtr]1, [IntPtr]0x205) | Out-Null
Start-Sleep 2
[System.Windows.Forms.SendKeys]::SendWait("{DOWN}{RIGHT}")
Start-Sleep 1
[System.Windows.Forms.SendKeys]::SendWait("{DOWN}{DOWN}{DOWN}{RIGHT}")
Start-Sleep 1
Shot "6_menu"
[System.Windows.Forms.SendKeys]::SendWait("{ESC}{ESC}{ESC}{ESC}")
Start-Sleep 1

# 7. Tryb statyczny z tapetą animowaną (jeden kadr jako zwykła tapeta)
Stop-App
Set-Cfg @{ mode = 'static'; source = @{ type = 'builtin'; id = $list[0] } }
Start-App
Log "Tapeta w trybie statycznym: $(Wall)"
Shot "7_statyczny"
Measure-App "Tryb statyczny" 15

# 8. Wyjście – powrót oryginalnej tapety
Stop-App
Log "Proces po wyjściu działa: $([bool](Get-Process Glyphwall -ErrorAction SilentlyContinue))"
Log "Tapeta po wyjściu: $(Wall)"
Shot "8_po_wyjsciu"

$log = "$env:LOCALAPPDATA\Glyphwall\Glyphwall.log"
if (Test-Path $log) { Copy-Item $log "$out\Glyphwall.log" }
# zrzuty pomniejszone o połowę (mniej miejsca w repozytorium)
Get-ChildItem $out -Filter *.png | ForEach-Object {
  $img = [System.Drawing.Image]::FromFile($_.FullName)
  $small = New-Object System.Drawing.Bitmap $img, ([int]($img.Width / 2)), ([int]($img.Height / 2))
  $img.Dispose()
  $small.Save($_.FullName, [System.Drawing.Imaging.ImageFormat]::Png); $small.Dispose()
}
