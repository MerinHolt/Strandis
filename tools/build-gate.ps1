# tools/build-gate.ps1
# Mandatory local build gate for Strandis.
#
#   powershell -ExecutionPolicy Bypass -File tools/build-gate.ps1
#   powershell -ExecutionPolicy Bypass -File tools/build-gate.ps1 -IncludeAndroid
#
# Steps:
#   1. Disk free space on the repository drive (>= 30 GB).
#   2. tools/check-invariants.ps1.
#   3. Cargo fmt/clippy/test when the root workspace has any members.
#   4. `npm run build` when desktop/package.json exists.
#   5. Optional Android gate via tools/android-build.ps1 with -IncludeAndroid.
#
# Never installs dependencies. Continues through all checks and prints a
# PASS/FAIL summary with exact commands and exit codes; exits 1 on any FAIL.

[CmdletBinding()]
param(
    [switch]$IncludeAndroid
)

$ErrorActionPreference = 'Stop'

$envScript = Join-Path $PSScriptRoot 'env.ps1'
if (-not (Test-Path -LiteralPath $envScript -PathType Leaf)) {
    Write-Host ("Build gate FAILED: missing {0}" -f $envScript)
    exit 1
}
. $envScript

$repoRoot = [System.IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
$gateResults = New-Object System.Collections.Generic.List[object]
$minimumFreeGb = 30
$gateFailed = $false

function Add-GateResult {
    param(
        [Parameter(Mandatory = $true)][string]$Name,
        [Parameter(Mandatory = $true)][string]$Command,
        [Parameter(Mandatory = $true)][string]$Outcome,
        [object]$ExitCode = $null,
        [string]$Note = ''
    )
    $gateResults.Add([pscustomobject]@{
            Name     = $Name
            Command  = $Command
            Outcome  = $Outcome
            ExitCode = $ExitCode
            Note     = $Note
        })
}

function Invoke-GateCommand {
    param(
        [Parameter(Mandatory = $true)][string]$FilePath,
        [string[]]$Arguments = @()
    )
    $savedPreference = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        & $FilePath @Arguments | Out-Host
        $code = $LASTEXITCODE
        if ($null -eq $code) {
            $code = 0
        }
    } catch {
        Write-Host ("ERROR: failed to start '{0}': {1}" -f $FilePath, $_.Exception.Message)
        $code = 127
    } finally {
        $ErrorActionPreference = $savedPreference
    }
    return [int]$code
}

$initialLocation = Get-Location
try {
    Set-Location -LiteralPath $repoRoot

    # 1. Free space on the repository drive.
    $driveLetter = [System.IO.Path]::GetPathRoot($repoRoot).Trim('\', ':')
    $diskCommand = ("{0}: free space >= {1} GB" -f $driveLetter, $minimumFreeGb)
    try {
        $drive = Get-PSDrive -Name $driveLetter -PSProvider FileSystem -ErrorAction Stop
        $freeGb = [math]::Round($drive.Free / 1GB, 2)
        if ($freeGb -ge $minimumFreeGb) {
            Add-GateResult -Name 'disk-free-space' -Command $diskCommand -Outcome 'PASS' -ExitCode 0 -Note ("{0} GB free" -f $freeGb)
        } else {
            Add-GateResult -Name 'disk-free-space' -Command $diskCommand -Outcome 'FAIL' -ExitCode 1 -Note ("only {0} GB free" -f $freeGb)
        }
    } catch {
        Add-GateResult -Name 'disk-free-space' -Command $diskCommand -Outcome 'FAIL' -ExitCode 1 -Note $_.Exception.Message
    }

    # 2. Repository invariants.
    $invariantScript = Join-Path $PSScriptRoot 'check-invariants.ps1'
    $invariantCommand = 'powershell -NoProfile -ExecutionPolicy Bypass -File tools/check-invariants.ps1'
    if (Test-Path -LiteralPath $invariantScript -PathType Leaf) {
        Write-Host '=== check-invariants ==='
        $code = Invoke-GateCommand -FilePath 'powershell.exe' -Arguments @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $invariantScript)
        $outcome = 'PASS'
        if ($code -ne 0) {
            $outcome = 'FAIL'
        }
        Add-GateResult -Name 'invariants' -Command $invariantCommand -Outcome $outcome -ExitCode $code
    } else {
        Add-GateResult -Name 'invariants' -Command $invariantCommand -Outcome 'FAIL' -ExitCode 1 -Note 'check-invariants.ps1 not found'
    }

    # 3. Cargo workspace checks, only when members exist.
    $memberManifests = New-Object System.Collections.Generic.List[string]
    $memberCandidates = @('crates\*\Cargo.toml', 'spikes\*\Cargo.toml', 'desktop\src-tauri\Cargo.toml')
    foreach ($candidate in $memberCandidates) {
        $candidatePattern = Join-Path $repoRoot $candidate
        $foundManifests = @(Get-ChildItem -Path $candidatePattern -File -ErrorAction SilentlyContinue)
        foreach ($manifest in $foundManifests) {
            $memberManifests.Add($manifest.FullName)
        }
    }

    if ($memberManifests.Count -eq 0) {
        Add-GateResult -Name 'cargo-workspace' -Command 'cargo fmt/clippy/test (workspace)' -Outcome 'SKIP' -ExitCode $null -Note 'no workspace members yet (crates/*, spikes/*, desktop/src-tauri)'
    } else {
        Write-Host ("=== cargo workspace ({0} member manifest(s)) ===" -f $memberManifests.Count)
        $cargoSteps = @(
            @{ Name = 'cargo-fmt'; Arguments = @('fmt', '--all', '--check'); Display = 'cargo fmt --all --check' },
            @{ Name = 'cargo-clippy'; Arguments = @('clippy', '--workspace', '--all-targets', '--', '-D', 'warnings'); Display = 'cargo clippy --workspace --all-targets -- -D warnings' },
            @{ Name = 'cargo-test'; Arguments = @('test', '--workspace'); Display = 'cargo test --workspace' }
        )
        foreach ($step in $cargoSteps) {
            Write-Host ("=== {0} ===" -f $step.Display)
            $code = Invoke-GateCommand -FilePath 'cargo' -Arguments $step.Arguments
            $outcome = 'PASS'
            if ($code -ne 0) {
                $outcome = 'FAIL'
            }
            Add-GateResult -Name $step.Name -Command $step.Display -Outcome $outcome -ExitCode $code
        }
    }

    # 4. Desktop build, only when desktop/package.json exists.
    $desktopDirectory = Join-Path $repoRoot 'desktop'
    $desktopPackage = Join-Path $desktopDirectory 'package.json'
    $desktopCommand = 'npm run build (in desktop/)'
    if (Test-Path -LiteralPath $desktopPackage -PathType Leaf) {
        Write-Host '=== npm run build (desktop) ==='
        Push-Location -LiteralPath $desktopDirectory
        try {
            $code = Invoke-GateCommand -FilePath 'npm.cmd' -Arguments @('run', 'build')
        } finally {
            Pop-Location
        }
        $outcome = 'PASS'
        if ($code -ne 0) {
            $outcome = 'FAIL'
        }
        Add-GateResult -Name 'desktop-build' -Command $desktopCommand -Outcome $outcome -ExitCode $code
    } else {
        Add-GateResult -Name 'desktop-build' -Command $desktopCommand -Outcome 'SKIP' -ExitCode $null -Note 'desktop/package.json not found'
    }

    # 5. Optional Android gate (off by default).
    $androidScript = Join-Path $PSScriptRoot 'android-build.ps1'
    $androidCommand = 'powershell -NoProfile -ExecutionPolicy Bypass -File tools/android-build.ps1'
    if ($IncludeAndroid) {
        if (Test-Path -LiteralPath $androidScript -PathType Leaf) {
            Write-Host '=== android build ==='
            $code = Invoke-GateCommand -FilePath 'powershell.exe' -Arguments @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $androidScript)
            $outcome = 'PASS'
            if ($code -ne 0) {
                $outcome = 'FAIL'
            }
            Add-GateResult -Name 'android-build' -Command $androidCommand -Outcome $outcome -ExitCode $code
        } else {
            Add-GateResult -Name 'android-build' -Command $androidCommand -Outcome 'SKIP' -ExitCode $null -Note 'tools/android-build.ps1 not found'
        }
    } else {
        Add-GateResult -Name 'android-build' -Command $androidCommand -Outcome 'SKIP' -ExitCode $null -Note 'not requested; pass -IncludeAndroid to run'
    }
} finally {
    Set-Location $initialLocation
}

# Final summary.
Write-Host ''
Write-Host '==================== BUILD GATE SUMMARY ===================='
foreach ($result in $gateResults) {
    $exitText = 'n/a'
    if ($null -ne $result.ExitCode) {
        $exitText = [string]$result.ExitCode
    }
    $summaryLine = "[{0}] {1} | {2} | exit {3}" -f $result.Outcome, $result.Name, $result.Command, $exitText
    if ($result.Note) {
        $summaryLine = "{0} | {1}" -f $summaryLine, $result.Note
    }
    Write-Host $summaryLine
    if ($result.Outcome -eq 'FAIL') {
        $gateFailed = $true
    }
}
if ($gateFailed) {
    Write-Host 'Overall: FAIL'
    exit 1
}
Write-Host 'Overall: PASS'
exit 0
