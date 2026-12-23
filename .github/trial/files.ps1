# The packaged command line on Windows: maps of the last release opened, and
# exports over a world that is there, in every place that has bitten someone.
$PSNativeCommandUseErrorActionPreference = $false
$ErrorActionPreference = 'Continue'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
New-Item -ItemType Directory -Force seen | Out-Null
$seen = (Resolve-Path seen).Path
$script:bad = @()
function Says([bool]$ok, [string]$what) { if ($ok) { "PASS  $what" } else { "FAIL  $what"; $script:bad += $what }; Add-Content "$seen/table.txt" ("{0}  {1}" -f $(if ($ok) { 'PASS' } else { 'FAIL' }), $what) }
$home2 = "C:\Users\runneradmin\Île d'été é\Massif 1.6"
New-Item -ItemType Directory -Force $home2 | Out-Null
Expand-Archive (Get-Item pkg/*.zip) $home2
curl.exe -sSfL -o old.zip https://github.com/M-U-C-K-A/Massif/releases/download/v1.5.2/Massif-1.5.2-windows-x86_64.zip
Expand-Archive old.zip old
"--- the package"; Get-Item pkg/*, old.zip | Format-Table Name, Length
$files = { param($d) Get-ChildItem $d -Recurse -File | ForEach-Object { "{0,12} {1}" -f $_.Length, $_.Name } | Sort-Object { $_.Substring(13) } }
"new:"; & $files $home2; "1.5.2:"; & $files old
Get-ChildItem $home2 -Recurse -File -Include *.exe, *.dll | ForEach-Object { "{0} {1} signed: {2}" -f $_.Name, $_.VersionInfo.FileVersion, (Get-AuthenticodeSignature $_).Status }
$cli = (Get-ChildItem $home2 -Recurse -Filter massif-cli.exe).FullName
$old = (Get-ChildItem old -Recurse -Filter massif-cli.exe).FullName
"PATH=$cli" ; (Get-ChildItem $home2 -Recurse -Filter Massif.exe).FullName | Set-Content "$seen/massif.txt"

"--- maps made by 1.5.2"
$maps = "C:\Users\runneradmin\Documents\Cartes d'été"
New-Item -ItemType Directory -Force $maps | Out-Null
& $old new "$maps\Forêt.massif" --size 8x8 --landform mountains --seed 7 --name "Forêt d'été"
& $old rivers "$maps\Forêt.massif" "$maps\Rivières.massif"
& $old caves "$maps\Rivières.massif" "$maps\Grottes.massif"
& $old village-test-pack "$maps\pack"
& $old village "$maps\Grottes.massif" "$maps\Village.massif" 300 300 600 600 --pack "$maps\pack"
Copy-Item "$maps\Village.massif" "$seen\village-152-windows.massif" -ErrorAction SilentlyContinue
foreach ($m in Get-ChildItem $maps -Filter *.massif) {
  $v = & $cli verify $m.FullName 2>&1; $ok = $LASTEXITCODE -eq 0
  $i = (& $cli info $m.FullName 2>&1) -join "`n"; $j = (& $old info $m.FullName 2>&1) -join "`n"
  Says $ok "1.5.2's $($m.Name) opens: $v"
  if ($i -ne $j) { "info differs:"; $i; "was:"; $j }
}
$map = if (Test-Path "$maps\Village.massif") { "$maps\Village.massif" } else { "$maps\Grottes.massif" }
& $cli new "$maps\Autre.massif" --size 8x8 --landform hills --seed 3 --name "Autre"
$other = "$maps\Autre.massif"

"--- exports"
$saves = "$env:APPDATA\.minecraft\saves"; New-Item -ItemType Directory -Force $saves | Out-Null
& $old export $map "$saves\par 1.5.2"
& $cli export $map "$saves\neuf"; Says ($LASTEXITCODE -eq 0) 'an export into a new folder'
"1.5.2's export against this one:"; python .github/trial/regions.py "$saves\par 1.5.2" "$saves\neuf"
python .github/trial/regions.py "$saves\neuf" | Tee-Object "$seen/export-windows.txt"
& $cli export $other "$saves\autre"
function L([string]$p) { if ($p.StartsWith("\\")) { "\\?\UNC\" + $p.Substring(2) } else { "\\?\$p" } }
function Over([string]$dir, [string]$what, [scriptblock]$before, [scriptblock]$after) {
  "== $what"
  & $cli export $map $dir | Out-Null
  if ($LASTEXITCODE) { Says $false "$what (first export)"; return }
  New-Item -ItemType Directory -Force (L "$dir\playerdata") -ErrorAction SilentlyContinue | Out-Null
  [IO.File]::WriteAllText((L "$dir\mine.txt"), 'kept')
  $script:held = $null
  if ($before) { & $before $dir }
  $t = Get-Date
  & $cli export $other $dir --overwrite 2>&1 | Out-Host
  $code = $LASTEXITCODE
  "took $(((Get-Date) - $t).TotalSeconds) s, code $code"
  if ($after) { & $after $dir $code } else {
    $r = Join-Path $dir region
    $same = -not (Compare-Object (& python .github/trial/regions.py "$saves\autre\region") (& python .github/trial/regions.py $r))
    $left = [IO.Directory]::Exists((L "$dir\.massif-export"))
    $kept = [IO.File]::Exists((L "$dir\mine.txt"))
    Says ($code -eq 0 -and $same -and $kept -and -not $left) "$what (code $code, new regions $same, other files kept $kept, leftovers $left)"
  }
  if ($script:held) { $script:held | ForEach-Object { $_.Dispose() }; $script:held = $null }
}
Over "$saves\Île d'été 日本 (2)" 'over a world, accents and spaces'
Over ("$saves\" + ((1..5 | ForEach-Object { "un dossier au nom vraiment très long $_ " + ('x' * 20) + "\" }) -join '') + 'monde') 'over a world, a path of more than 260 characters'
Over "$saves\lecture seule" 'over read-only and hidden files' { param($d) Get-ChildItem $d -Recurse -File | ForEach-Object { $_.Attributes = 'ReadOnly, Hidden' } }
$share = [IO.FileShare]'ReadWrite, Delete'
Over "$saves\partagé" 'over files open in a program that shares them (the game, Explorer)' { param($d) $script:held = Get-ChildItem "$d\region", "$d\level.dat" -File | ForEach-Object { [IO.File]::Open($_.FullName, 'Open', 'Read', $share) } }
Over "$saves\tenu" 'over a file another program holds: refused' {
  param($d)
  python .github/trial/regions.py $d | Set-Content before.txt
  $script:held = @([IO.File]::Open("$d\level.dat", 'Open', 'Read', 'Read'))
} { param($d, $code)
  $script:held | ForEach-Object { $_.Dispose() }; $script:held = $null
  python .github/trial/regions.py $d | Set-Content after.txt
  $same = -not (Compare-Object (Get-Content before.txt) (Get-Content after.txt))
  Says ($code -ne 0 -and $same) "a file held for good: refused, the old world whole (code $code, same $same)"
}
Over "$saves\tué" 'killed while it exports, then again' {
  param($d)
  foreach ($ms in 60, 150, 300, 450, 600, 800, 1000) { $p = Start-Process $cli -ArgumentList "export `"$other`" `"$d`" --overwrite" -PassThru -WindowStyle Hidden; Start-Sleep -Milliseconds $ms; Stop-Process $p -Force -ErrorAction SilentlyContinue; "killed at $ms, leftovers: $(Test-Path "$d\.massif-export")" }
}
"--- Windows itself: a folder renamed while a file in it is open and shared"
New-Item -ItemType Directory -Force t\old | Out-Null; 'x' | Set-Content t\old\a; $f = [IO.File]::Open((Resolve-Path t\old\a).Path, 'Open', 'Read', $share)
try { [IO.Directory]::Move((Resolve-Path t\old).Path, (Join-Path (Resolve-Path t).Path replaced)); 'renamed' } catch { "refused: $($_.Exception.InnerException.Message)" }; $f.Dispose()

"--- another drive"
foreach ($fs in @('exFAT', 'E'), @('FAT32', 'F'), @('NTFS', 'G')) {
  $vhd = "$env:RUNNER_TEMP\$($fs[0]).vhd"
  $letter = 'RST'[@('E','F','G').IndexOf($fs[1])]
  "create vdisk file=`"$vhd`" maximum=2000 type=expandable`nselect vdisk file=`"$vhd`"`nattach vdisk`ncreate partition primary`nformat fs=$($fs[0]) quick`nassign letter=$letter" | Set-Content -Encoding ascii dp.txt
  diskpart /s dp.txt | Select-Object -Last 3
  Over "${letter}:\Île monde" "over a world on another drive ($($fs[0]))"
  Over "${letter}:\Île lecture seule" "over read-only files on another drive ($($fs[0]))" { param($d) Get-ChildItem $d -Recurse -File | ForEach-Object { $_.Attributes = 'ReadOnly' } }
}
Over "$saves\jonction" 'over a world whose region folder is a link to another drive' {
  param($d)
  Copy-Item "$d\region" 'T:\region' -Recurse; Remove-Item "$d\region" -Recurse -Force; New-Item -ItemType Junction -Path "$d\region" -Target 'T:\region' | Out-Null
}
Over '\\localhost\C$\Users\runneradmin\réseau' 'over a world on a network path'
"--- Defender on"
Set-MpPreference -DisableRealtimeMonitoring $false; Get-MpComputerStatus | Format-List RealTimeProtectionEnabled, AMRunningMode
1..5 | ForEach-Object { Over "$saves\antivirus $_" "over a world, Defender watching, time $_" }
"--- read-only folder"
& $cli new "$maps\lecture.massif" --size 2x2; Set-ItemProperty "$maps\lecture.massif" IsReadOnly $true
& $cli new "$maps\lecture.massif" --size 2x2 2>&1; Says ($LASTEXITCODE -ne 0) 'saving over a read-only map says so'
Get-Content "$seen/table.txt"
if ($script:bad) { exit 1 }
