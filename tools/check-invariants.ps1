# tools/check-invariants.ps1
# Repository invariants enforced for every wave:
#   1. Source files must not exceed 400 lines.
#   2. The Rust unsafe keyword is allowed only inside crates/strandis-win32.
#   3. Stub markers are forbidden in source code files.
#
# Scanned extensions: .rs .ts .tsx .vue .kt .kts .java .ps1 .gradle .groovy
# Skipped directories: .git .toolchains .tmp target node_modules dist .gradle build
# Exits 0 when all invariants hold, 1 when any violation is found.

[CmdletBinding()]
param(
    [string]$RepoRoot = ''
)

$ErrorActionPreference = 'Stop'

if ([string]::IsNullOrWhiteSpace($RepoRoot)) {
    $RepoRoot = [System.IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
}
$root = [System.IO.Path]::GetFullPath($RepoRoot)
if (-not (Test-Path -LiteralPath $root -PathType Container)) {
    Write-Host ("Invariant check FAILED: repository root not found: {0}" -f $root)
    exit 1
}
$rootPrefix = $root.TrimEnd('\', '/') + '\'

$maxLines = 400
$skippedDirectoryNames = @('.git', '.toolchains', '.tmp', 'target', 'node_modules', 'dist', '.gradle', 'build')
$sourceExtensions = @('.rs', '.ts', '.tsx', '.vue', '.kt', '.kts', '.java', '.ps1', '.gradle', '.groovy')
$selfRelativePath = 'tools/check-invariants.ps1'
$win32CratePrefix = 'crates/strandis-win32/'

# Walk the repository tree, pruning skipped directories and reparse points.
$sourceFiles = New-Object System.Collections.Generic.List[string]
$pendingDirectories = New-Object System.Collections.Generic.Stack[string]
$pendingDirectories.Push($root)
while ($pendingDirectories.Count -gt 0) {
    $currentDirectory = $pendingDirectories.Pop()
    foreach ($childDirectory in [System.IO.Directory]::GetDirectories($currentDirectory)) {
        $directoryName = [System.IO.Path]::GetFileName($childDirectory)
        if ($skippedDirectoryNames -contains $directoryName) {
            continue
        }
        $directoryAttributes = [System.IO.File]::GetAttributes($childDirectory)
        if (($directoryAttributes -band [System.IO.FileAttributes]::ReparsePoint) -ne 0) {
            continue
        }
        $pendingDirectories.Push($childDirectory)
    }
    foreach ($candidateFile in [System.IO.Directory]::GetFiles($currentDirectory)) {
        $extension = [System.IO.Path]::GetExtension($candidateFile).ToLowerInvariant()
        if ($sourceExtensions -contains $extension) {
            $sourceFiles.Add($candidateFile)
        }
    }
}

$violations = New-Object System.Collections.Generic.List[string]
$scannedCount = 0
$orderedFiles = @($sourceFiles | Sort-Object)
foreach ($file in $orderedFiles) {
    $relativePath = $file
    if ($file.StartsWith($rootPrefix, [System.StringComparison]::OrdinalIgnoreCase)) {
        $relativePath = $file.Substring($rootPrefix.Length)
    }
    $relativePath = $relativePath -replace '\\', '/'
    $scannedCount++

    try {
        $lines = [System.IO.File]::ReadAllLines($file)
    } catch {
        $violations.Add(("{0}: unable to read file: {1}" -f $relativePath, $_.Exception.Message))
        continue
    }

    if ($lines.Length -gt $maxLines) {
        $violations.Add(("{0}: {1} lines exceeds the {2}-line limit" -f $relativePath, $lines.Length, $maxLines))
    }

    # The checker itself is excluded from token scans (it contains the patterns).
    if ($relativePath -ieq $selfRelativePath) {
        continue
    }

    $isWin32Crate = $relativePath.StartsWith($win32CratePrefix, [System.StringComparison]::OrdinalIgnoreCase)
    for ($index = 0; $index -lt $lines.Length; $index++) {
        $line = $lines[$index]
        $lineNumber = $index + 1
        if ((-not $isWin32Crate) -and ($line -cmatch '\bunsafe\b')) {
            $violations.Add(("{0}:{1}: unsafe keyword outside crates/strandis-win32" -f $relativePath, $lineNumber))
        }
        if ($line -cmatch 'todo!|unimplemented!|\bTODO\b|\bFIXME\b') {
            $violations.Add(("{0}:{1}: forbidden stub marker" -f $relativePath, $lineNumber))
        }
    }
}

if ($violations.Count -gt 0) {
    Write-Host ("Invariant check FAILED: {0} violation(s) in {1} source file(s)." -f $violations.Count, $scannedCount)
    foreach ($violation in $violations) {
        Write-Host ("  VIOLATION: {0}" -f $violation)
    }
    exit 1
}

Write-Host ("Invariant check PASSED: {0} source file(s) scanned, 0 violations." -f $scannedCount)
exit 0
