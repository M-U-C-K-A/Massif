# The packaged app on Windows: started, looked at, left up, closed.
$PSNativeCommandUseErrorActionPreference = $false
[Console]::OutputEncoding = [Text.Encoding]::UTF8
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$seen = (Resolve-Path seen).Path
$exe = Get-Content "$seen/massif.txt"
$log = "$env:LOCALAPPDATA\Massif\startup.log"
$script:bad = @()
function Says([bool]$ok, [string]$what) { if (-not $ok) { $script:bad += $what }; $l = "{0}  {1}" -f $(if ($ok) { 'PASS' } else { 'FAIL' }), $what; $l; Add-Content "$seen/table.txt" $l }
function Shot([string]$name) {
  try {
    $b = [Windows.Forms.Screen]::PrimaryScreen.Bounds; $i = [Drawing.Bitmap]::new($b.Width, $b.Height)
    $g = [Drawing.Graphics]::FromImage($i); $g.CopyFromScreen($b.Location, [Drawing.Point]::Empty, $b.Size); $i.Save("$seen\$name.png")
  } catch { "no picture: $_" }
}
function Run([string]$name, [string]$api, [string[]]$open, [int]$secs, [scriptblock]$do) {
  "=== $name"
  Remove-Item Env:WGPU_BACKEND -ErrorAction SilentlyContinue
  if ($api) { $env:WGPU_BACKEND = $api }
  $a = @{ FilePath = $exe; PassThru = $true }; if ($open) { $a.ArgumentList = $open }
  $p = Start-Process @a
  $t = Get-Date
  while (((Get-Date) - $t).TotalSeconds -lt $secs -and -not $p.HasExited) { Start-Sleep 1 }
  $p.Refresh()
  $up = -not $p.HasExited
  Shot $name
  if ($up) { "title: $($p.MainWindowTitle); responding: $($p.Responding); memory $([int]($p.WorkingSet64 / 1MB)) MB; cpu $([int]$p.CPU) s" }
  if ($do -and $up) { & $do $p }
  $title = $p.MainWindowTitle
  $log1 = Get-Content $log -ErrorAction SilentlyContinue
  $log1
  $shown = [bool]($log1 -match 'the start is over')
  $errors = $log1 -match 'panic|crash|ERROR|WARN'
  if ($up) { [void]$p.CloseMainWindow(); $closed = $p.WaitForExit(20000); if (-not $closed) { Shot "$name-close"; Stop-Process $p -Force } }
  "closed: $closed, code $($p.ExitCode)"
  Copy-Item $log "$seen\$name.log" -ErrorAction SilentlyContinue
  Says ($up -and $shown) "app: $name, up after $secs s, a frame shown $shown, title '$title', closed by itself $closed (code $($p.ExitCode)), complaints: $($errors -join ' | ')"
}
Get-CimInstance Win32_VideoController | Format-List Name, DriverVersion
"session: $([Environment]::UserInteractive) $((Get-Process -Id $PID).SessionId)"
$maps = "C:\Users\runneradmin\Documents\Cartes d'été"
Add-Type 'using System; using System.Runtime.InteropServices; public class M { [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y); [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, IntPtr e); [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int w, int t, uint f); [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h); }'
function Down { [M]::mouse_event(2, 0, 0, 0, [IntPtr]::Zero) }
function Up { [M]::mouse_event(4, 0, 0, 0, [IntPtr]::Zero) }
function Point([int]$x, [int]$y) { [void][M]::SetCursorPos($x, $y); Start-Sleep -Milliseconds 700 }
function Click([int]$x, [int]$y) { Point $x $y; Down; Start-Sleep -Milliseconds 150; Up; Start-Sleep 1 }
function Keys([string]$k) { [Windows.Forms.SendKeys]::SendWait($k); Start-Sleep 1 }
# As on a first start: the same questions at the same places.
function Fresh { Remove-Item "$env:APPDATA\massif", "$env:LOCALAPPDATA\Massif" -Recurse -Force -ErrorAction SilentlyContinue }
function Welcomed($p) {
  $w = New-Object -ComObject WScript.Shell; [void]$w.AppActivate($p.Id)
  [void][M]::SetWindowPos($p.MainWindowHandle, [IntPtr]::Zero, 0, 0, 0, 0, 1); [void][M]::SetForegroundWindow($p.MainWindowHandle); Start-Sleep 2
  Click 478 491; Start-Sleep 2; Click 607 97; Start-Sleep 1
}
$render = {
  param($p)
  Welcomed $p; Shot "$name-before"
  Click 238 88; $t = Get-Date
  while (((Get-Date) - $t).TotalSeconds -lt 40 -and -not $p.HasExited -and -not (Select-String $log -Pattern "Render side's shaders made" -Quiet)) { Start-Sleep -Milliseconds 200 }
  $line = Select-String $log -Pattern "Render side's shaders made" | ForEach-Object Line
  "Render: $line"
  Start-Sleep 60; Shot "$name-render"; Start-Sleep 90; Shot "$name-render-later"
  $p.Refresh()
  $modules = ($p.Modules | Where-Object ModuleName -match 'dxcompiler|dxil\.|d3dcompiler' | ForEach-Object FileName) -join ', '
  "modules: $modules"
  Says (-not $p.HasExited -and $p.Responding -and ([bool]$line -eq $script:wantRender)) "Render opened by a click, $name, shaders made: $line; loaded $modules"
}
Run 'first-start' '' @() 40
Fresh
$cli = $exe -replace 'Massif\.exe$', 'massif-cli.exe'
New-Item -ItemType Directory -Force "$env:APPDATA\.minecraft\saves" | Out-Null
Run 'edit-save-export' 'dx12' @("`"$maps\Village.massif`"") 40 {
  param($p)
  Welcomed $p; Shot 'edit-0'
  foreach ($n in 1, 2) {
    $before = (Get-FileHash "$maps\Village.massif").Hash; $when = (Get-Item "$maps\Village.massif").LastWriteTimeUtc
    # A stroke of the tool chosen at first, on the map.
    Point (300 + 100 * $n) 600; Down; foreach ($k in 1..20) { [void][M]::SetCursorPos(300 + 100 * $n + 3 * $k, 600 - 3 * $k); Start-Sleep -Milliseconds 100 }; Up; Start-Sleep 2; Shot "edit-$n-stroke"
    Keys '^s'; Start-Sleep 12; Shot "edit-$n-saved"
    $after = (Get-FileHash "$maps\Village.massif").Hash
    $said = & $cli info "$maps\Village.massif" 2>&1 | Out-String
    Says ($after -ne $before -and $LASTEXITCODE -eq 0) "save $n over the map itself after a stroke: written $($after -ne $before) ($when then $((Get-Item "$maps\Village.massif").LastWriteTimeUtc)), read back code $LASTEXITCODE"
  }
  "beside the map: $((Get-ChildItem $maps -Force | ForEach-Object Name) -join ', ')"
  Keys '^e'; Start-Sleep 3; Shot 'export-asked'; Keys '{ENTER}'; Start-Sleep 40; Shot 'export-done'
  $regions = Get-ChildItem "$env:APPDATA\.minecraft\saves" -Recurse -Filter *.mca
  Says ($regions.Count -gt 0) "export from the app: $($regions.Count) region files in the game's saves"
  Get-ChildItem "$env:APPDATA\.minecraft\saves" -Recurse -File | ForEach-Object { "{0,10} {1}" -f $_.Length, $_.FullName }
}
Fresh; $script:wantRender = $true
Run 'render' 'dx12' @("`"$maps\Village.massif`"") 30 $render
$dll = Join-Path (Split-Path $exe) 'dxcompiler.dll'
"licences: $((Get-ChildItem (Split-Path $exe) -Filter 'DirectXShaderCompiler*' | ForEach-Object Name) -join ', '); signed: $((Get-AuthenticodeSignature $dll).Status)"
Move-Item $dll "$env:TEMP\dxcompiler.kept"
Fresh; $script:wantRender = $false
Run 'dll-missing' '' @("`"$maps\Village.massif`"") 45 $render
Set-Content $dll 'not a library'
Fresh
Run 'dll-broken' '' @("`"$maps\Village.massif`"") 45 $render
Remove-Item $dll; Move-Item "$env:TEMP\dxcompiler.kept" $dll
"--- double click on a map"
Remove-Item Env:WGPU_BACKEND -ErrorAction SilentlyContinue
Start-Process "$maps\Rivières.massif"; Start-Sleep 30; Shot 'double-click'
$p = Get-Process Massif -ErrorAction SilentlyContinue; Says ([bool]$p) "a double click on a .massif opens Massif ($($p.MainWindowTitle))"
"--- killed, then started again"
$p | Stop-Process -Force
Run 'after-a-kill' '' @() 30
"--- a folder that cannot be written, all of Massif's in it"
Get-Content "$seen/table.txt"
if ($script:bad) { exit 1 }
