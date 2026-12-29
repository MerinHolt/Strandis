# tools/env.ps1
# Dot-source this file to redirect tool caches and temporary directories to the
# repository volume (P:) instead of the nearly full system drive (C:).
#
#   . .\tools\env.ps1
#
# Scope: creates directories under the repository root only and sets
# process-level environment variables. It never changes user or machine
# environment variables and never modifies the registry.

$previousErrorAction = $ErrorActionPreference
try {
    $ErrorActionPreference = 'Stop'

    $repoRoot = [System.IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
    if (-not (Test-Path -LiteralPath $repoRoot -PathType Container)) {
        throw "env.ps1: repository root not found: $repoRoot"
    }

    function New-StrandisDirectory {
        param([Parameter(Mandatory = $true)][string]$Path)
        if (-not (Test-Path -LiteralPath $Path -PathType Container)) {
            [System.IO.Directory]::CreateDirectory($Path) | Out-Null
        }
    }

    $toolchainsRoot = Join-Path $repoRoot '.toolchains'
    $paths = [ordered]@{
        CargoHome       = Join-Path $toolchainsRoot 'cargo'
        NpmCache        = Join-Path $toolchainsRoot 'npm-cache'
        GradleUserHome  = Join-Path $toolchainsRoot 'gradle'
        AndroidUserHome = Join-Path $toolchainsRoot '.android'
        AndroidAvdHome  = Join-Path $toolchainsRoot '.android\avd'
        AndroidSdk      = Join-Path $toolchainsRoot 'android-sdk'
        JavaHome        = Join-Path $toolchainsRoot 'jdk21'
        TargetDir       = Join-Path $repoRoot 'target'
        TempDir         = Join-Path $repoRoot '.tmp'
    }

    New-StrandisDirectory $toolchainsRoot
    foreach ($directory in $paths.Values) {
        New-StrandisDirectory $directory
    }

    $env:CARGO_HOME = $paths.CargoHome
    $env:CARGO_TARGET_DIR = $paths.TargetDir
    $env:TMP = $paths.TempDir
    $env:TEMP = $paths.TempDir
    $env:npm_config_cache = $paths.NpmCache
    $env:GRADLE_USER_HOME = $paths.GradleUserHome
    $env:ANDROID_USER_HOME = $paths.AndroidUserHome
    $env:ANDROID_AVD_HOME = $paths.AndroidAvdHome
    $env:ANDROID_HOME = $paths.AndroidSdk
    $env:ANDROID_SDK_ROOT = $paths.AndroidSdk
    $env:JAVA_HOME = $paths.JavaHome

    # Put a JDK on PATH only when one is actually present in .toolchains\jdk21.
    $jdkBin = Join-Path $paths.JavaHome 'bin'
    if (Test-Path -LiteralPath $jdkBin -PathType Container) {
        $currentEntries = @($env:PATH -split ';' | Where-Object {
                $_ -and ($_.TrimEnd('\') -ine $jdkBin.TrimEnd('\'))
            })
        $env:PATH = (@($jdkBin) + $currentEntries) -join ';'
    }
} finally {
    $ErrorActionPreference = $previousErrorAction
    Remove-Item -Path Function:\New-StrandisDirectory -ErrorAction SilentlyContinue
    Remove-Variable -Name repoRoot, toolchainsRoot, paths, jdkBin, currentEntries, directory, previousErrorAction -ErrorAction SilentlyContinue
}
