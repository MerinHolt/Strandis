# spikes/channel/run-spike.ps1
# Builds the Tauri v2 channel spike in release mode and runs it unattended.
#
#   powershell -NoProfile -ExecutionPolicy Bypass -File P:\Strandis\spikes\channel\run-spike.ps1
#
# Optional overrides (environment variables are forwarded to the app):
#   -Fps 24 -Frames 240 -Quality 55 -Width 1600 -Height 900
#   -OutFile P:\Strandis\spikes\channel\RESULTS.json
#
# Exit codes: the app's own exit code (0 ok, 1 error report, 2 watchdog timeout,
# 3 Tauri failed to start), or 124 when the wrapper killed the process.

[CmdletBinding()]
param(
    [int]$Fps = 0,
    [int]$Frames = 0,
    [int]$Quality = 0,
    [int]$Width = 0,
    [int]$Height = 0,
    [string]$OutFile = '',
    [int]$TimeoutSeconds = 120
)

$ErrorActionPreference = 'Stop'

# Note: env.ps1 removes the variable named `repoRoot` from the caller scope when
# dot-sourced, so resolve the repository root only after it returns.
$envScript = [System.IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\..\tools\env.ps1'))
. $envScript
$repoRoot = [System.IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\..'))
$env:CARGO_TARGET_DIR = Join-Path $repoRoot 'target\spikes\channel'

$crateDir = Join-Path $PSScriptRoot 'src-tauri'
if ([string]::IsNullOrWhiteSpace($OutFile)) {
    $OutFile = Join-Path $PSScriptRoot 'RESULTS.json'
}

# Clear any stale overrides, then set only what was requested.
foreach ($name in @('STRANDIS_SPIKE_FPS', 'STRANDIS_SPIKE_FRAMES', 'STRANDIS_SPIKE_QUALITY', 'STRANDIS_SPIKE_WIDTH', 'STRANDIS_SPIKE_HEIGHT')) {
    Remove-Item -Path ("Env:\" + $name) -ErrorAction SilentlyContinue
}
if ($Fps -gt 0) { $env:STRANDIS_SPIKE_FPS = [string]$Fps }
if ($Frames -gt 0) { $env:STRANDIS_SPIKE_FRAMES = [string]$Frames }
if ($Quality -gt 0) { $env:STRANDIS_SPIKE_QUALITY = [string]$Quality }
if ($Width -gt 0) { $env:STRANDIS_SPIKE_WIDTH = [string]$Width }
if ($Height -gt 0) { $env:STRANDIS_SPIKE_HEIGHT = [string]$Height }
$env:STRANDIS_SPIKE_OUT = $OutFile

Push-Location -LiteralPath $crateDir
try {
    & cargo build --release
    $buildCode = $LASTEXITCODE
} finally {
    Pop-Location
}
if ($buildCode -ne 0) {
    Write-Host ("cargo build --release failed with exit code {0}" -f $buildCode)
    exit $buildCode
}

$exe = Join-Path $env:CARGO_TARGET_DIR 'release\strandis-channel-spike.exe'
if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) {
    Write-Host ("binary not found: {0}" -f $exe)
    exit 127
}

if (Test-Path -LiteralPath $OutFile -PathType Leaf) {
    Remove-Item -LiteralPath $OutFile -Force
}

$logDir = Join-Path $repoRoot '.tmp'
if (-not (Test-Path -LiteralPath $logDir -PathType Container)) {
    [System.IO.Directory]::CreateDirectory($logDir) | Out-Null
}
$stdoutLog = Join-Path $logDir 'strandis-channel-spike.stdout.log'
$stderrLog = Join-Path $logDir 'strandis-channel-spike.stderr.log'
Remove-Item -LiteralPath $stdoutLog, $stderrLog -Force -ErrorAction SilentlyContinue

Write-Host ("launching {0}" -f $exe)
$process = Start-Process -FilePath $exe -PassThru -RedirectStandardOutput $stdoutLog -RedirectStandardError $stderrLog
# Touching Handle forces PowerShell to cache the process handle so ExitCode is populated after exit.
$null = $process.Handle
if (-not $process.WaitForExit($TimeoutSeconds * 1000)) {
    try { $process.Kill() } catch { }
    Write-Host ("TIMEOUT: killed after {0} s" -f $TimeoutSeconds)
    $code = 124
} else {
    $process.WaitForExit()
    $code = $process.ExitCode
}

Write-Host '--- stdout ---'
if (Test-Path -LiteralPath $stdoutLog) { Get-Content -LiteralPath $stdoutLog }
Write-Host '--- stderr ---'
if (Test-Path -LiteralPath $stderrLog) { Get-Content -LiteralPath $stderrLog }
Write-Host ("exit code: {0}" -f $code)
if (Test-Path -LiteralPath $OutFile) {
    Write-Host ("results: {0}" -f $OutFile)
} else {
    Write-Host ("results file missing: {0}" -f $OutFile)
}
Write-Host '--- build gate ---'
& powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $repoRoot 'tools\check-invariants.ps1')
Write-Host ("invariants exit code: {0}" -f $LASTEXITCODE)
exit $code
