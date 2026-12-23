# Starts a Windows build of Massif as a user would, and fails unless it shows a
# frame and is still there a little later: a crash in Windows' shader compiler
# once ended every start on DirectX 12, and no other check saw it.
#
#   pwsh tools/windows-start.ps1 <Massif.exe> [<map.massif>]
#
# GitHub's machine has no graphics card: DirectX 12 draws in software (WARP).
param(
  [Parameter(Mandatory = $true)][string]$Exe,
  [string]$Map
)
$log = Join-Path $env:LOCALAPPDATA 'Massif\startup.log'
Remove-Item $log -ErrorAction SilentlyContinue
$start = @{ FilePath = (Resolve-Path $Exe).Path; PassThru = $true }
if ($Map) { $start.ArgumentList = "`"$((Resolve-Path $Map).Path)`"" }
$p = Start-Process @start
$shown = $false
for ($s = 0; $s -lt 120 -and -not $p.HasExited -and -not $shown; $s++) {
  Start-Sleep 1
  $shown = [bool](Select-String -Path $log -Pattern 'the start is over' -Quiet -ErrorAction SilentlyContinue)
}
for ($s = 0; $s -lt 30 -and -not $p.HasExited; $s++) { Start-Sleep 1 }
$up = -not $p.HasExited
Get-Content $log -ErrorAction SilentlyContinue
if ($up) { Stop-Process $p -Force }
if (-not ($up -and $shown)) {
  Write-Host "::error::Massif $(if ($shown) { 'showed a frame, then ended' } else { 'showed no frame' })$(if (-not $up) { " (code 0x{0:X8})" -f $p.ExitCode })"
  exit 1
}
Write-Host 'windows-start: Massif starts and stays up'
