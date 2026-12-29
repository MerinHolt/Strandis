#requires -Version 5.1
<#
Idempotent Android build-tool bootstrap for Strandis.
All downloads, SDK/JDK/Gradle installs and caches stay under P:\Strandis.
#>
[CmdletBinding()]
param(
    [switch]$ForceDownload
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$RepoRoot = Split-Path -Parent $PSScriptRoot
$Toolchains = Join-Path $RepoRoot '.toolchains'
$TmpDir = Join-Path $RepoRoot '.tmp'
$Downloads = Join-Path $Toolchains '_downloads'
$ToolHome = Join-Path $Toolchains 'home'
$SdkRoot = Join-Path $Toolchains 'android-sdk'

foreach ($dir in @($Toolchains, $TmpDir, $Downloads, $ToolHome, (Join-Path $Toolchains '.android'), (Join-Path $Toolchains 'gradle'))) {
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
}

# Redirect every child process away from C:.
$env:TMP = $TmpDir
$env:TEMP = $TmpDir
$env:TMPDIR = $TmpDir
$env:JAVA_TOOL_OPTIONS = "-Djava.io.tmpdir=$TmpDir -Duser.home=$ToolHome"
$env:ANDROID_USER_HOME = Join-Path $Toolchains '.android'
Remove-Item -Path 'Env:ANDROID_PREFS_ROOT' -ErrorAction SilentlyContinue
$env:ANDROID_HOME = $SdkRoot
$env:ANDROID_SDK_ROOT = $SdkRoot
$env:GRADLE_USER_HOME = Join-Path $Toolchains 'gradle'

$JdkVersion = '21.0.13.1+2'
$JdkZipName = 'OpenJDK21U-jdk_x64_windows_hotspot_21.0.13.1_2.zip'
$JdkUrl = "https://github.com/adoptium/temurin21-binaries/releases/download/jdk-21.0.13.1%2B2/$JdkZipName"
$JdkSha256 = 'bbebea1469996b276683c9299c227b294f85c847039c82633218186a4ad4fbf2'

$GradleVersion = '9.6.1'
$GradleUrl = "https://services.gradle.org/distributions/gradle-$GradleVersion-bin.zip"
$GradleSha256 = '9c0f7faeeb306cb14e4279a3e084ca6b596894089a0638e68a07c945a32c9e14'

$CmdlineUrl = 'https://dl.google.com/android/repository/commandlinetools-win-17093898_latest.zip'
$CmdlineSha1 = '967ec3b35648fec8bb5720e2745b04073767a1ce'
$CmdlineSize = 148405829

function Show-Space([string]$Label) {
    $p = Get-PSDrive P
    Write-Host ("[{0}] P: free {1:N2} GB" -f $Label, ($p.Free / 1GB))
}

function Get-Sha256([string]$Path) {
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Invoke-Download {
    param(
        [Parameter(Mandatory)][string]$Url,
        [Parameter(Mandatory)][string]$Destination,
        [string]$Sha256,
        [string]$Sha1,
        [long]$Size = 0
    )
    if ((Test-Path -LiteralPath $Destination) -and -not $ForceDownload) {
        $ok = $true
        if ($Sha256) { $ok = $ok -and ((Get-Sha256 $Destination) -eq $Sha256.ToLowerInvariant()) }
        if ($Sha1) { $ok = $ok -and ((Get-FileHash -LiteralPath $Destination -Algorithm SHA1).Hash.ToLowerInvariant() -eq $Sha1.ToLowerInvariant()) }
        if ($Size -gt 0) { $ok = $ok -and ((Get-Item -LiteralPath $Destination).Length -eq $Size) }
        if ($ok) {
            Write-Host "cached: $Destination"
            return
        }
        Remove-Item -LiteralPath $Destination -Force
    }

    $part = "$Destination.part"
    Remove-Item -LiteralPath $part -Force -ErrorAction SilentlyContinue
    Write-Host "download: $Url"
    & curl.exe -fL --retry 4 --retry-delay 3 --connect-timeout 30 -o $part $Url
    if ($LASTEXITCODE -ne 0) {
        throw "curl failed with exit code $LASTEXITCODE for $Url"
    }
    if ($Sha256 -and ((Get-Sha256 $part) -ne $Sha256.ToLowerInvariant())) {
        throw "SHA-256 mismatch for $Url"
    }
    if ($Sha1 -and ((Get-FileHash -LiteralPath $part -Algorithm SHA1).Hash.ToLowerInvariant() -ne $Sha1.ToLowerInvariant())) {
        throw "SHA-1 mismatch for $Url"
    }
    if ($Size -gt 0 -and (Get-Item -LiteralPath $part).Length -ne $Size) {
        throw "Size mismatch for $Url"
    }
    Move-Item -LiteralPath $part -Destination $Destination -Force
    Write-Host "verified: $Destination"
}

function Expand-ZipTo {
    param(
        [Parameter(Mandatory)][string]$Zip,
        [Parameter(Mandatory)][string]$Destination
    )
    New-Item -ItemType Directory -Force -Path $Destination | Out-Null
    & tar.exe -xf $Zip -C $Destination
    if ($LASTEXITCODE -ne 0) {
        throw "tar extraction failed with exit code $LASTEXITCODE for $Zip"
    }
}

function Install-SingleRootZip {
    param(
        [Parameter(Mandatory)][string]$Zip,
        [Parameter(Mandatory)][string]$TargetDir,
        [Parameter(Mandatory)][string]$Marker,
        [Parameter(Mandatory)][string]$Label
    )
    if (Test-Path -LiteralPath (Join-Path $TargetDir $Marker)) {
        Write-Host "present: $Label -> $TargetDir"
        return
    }
    $extract = Join-Path $TmpDir ("extract-" + $Label)
    if (Test-Path -LiteralPath $extract) { Remove-Item -LiteralPath $extract -Recurse -Force }
    Expand-ZipTo -Zip $Zip -Destination $extract
    $inner = Get-ChildItem -LiteralPath $extract -Directory | Select-Object -First 1
    if (-not $inner) { throw "No top-level directory found in $Zip" }
    $innerMarker = Join-Path $inner.FullName $Marker
    if (-not (Test-Path -LiteralPath $innerMarker)) {
        throw "Expected marker '$Marker' missing in extracted $Label archive"
    }
    if (Test-Path -LiteralPath $TargetDir) { Remove-Item -LiteralPath $TargetDir -Recurse -Force }
    Move-Item -LiteralPath $inner.FullName -Destination $TargetDir
    Remove-Item -LiteralPath $extract -Recurse -Force -ErrorAction SilentlyContinue
    Write-Host "installed: $Label -> $TargetDir"
}

Show-Space 'start'

# --- JDK 21 (Temurin) ---
$jdkZip = Join-Path $Downloads $JdkZipName
Invoke-Download -Url $JdkUrl -Destination $jdkZip -Sha256 $JdkSha256
$jdkDir = Join-Path $Toolchains 'jdk21'
Install-SingleRootZip -Zip $jdkZip -TargetDir $jdkDir -Marker 'bin\java.exe' -Label 'jdk21'

$env:JAVA_HOME = $jdkDir
$env:Path = "$jdkDir\bin;$env:Path"
$previousEap = $ErrorActionPreference
$ErrorActionPreference = 'Continue'
$javaVersion = (& "$jdkDir\bin\java.exe" -version 2>&1 | Out-String).Trim()
$javaExit = $LASTEXITCODE
$ErrorActionPreference = $previousEap
if ($javaExit -ne 0) { throw "Bootstrapped java.exe failed to run with exit code $javaExit" }
Write-Host ("JDK: " + (($javaVersion -split "`r?`n") -join ' | '))

# --- Gradle 9.6.1 ---
$gradleZip = Join-Path $Downloads "gradle-$GradleVersion-bin.zip"
Invoke-Download -Url $GradleUrl -Destination $gradleZip -Sha256 $GradleSha256
$gradleDir = Join-Path $Toolchains "gradle-$GradleVersion"
Install-SingleRootZip -Zip $gradleZip -TargetDir $gradleDir -Marker 'bin\gradle.bat' -Label "gradle-$GradleVersion"
$gradleBat = Join-Path $gradleDir 'bin\gradle.bat'

# --- Android cmdline-tools 24.0 ---
$cmdZip = Join-Path $Downloads 'commandlinetools-win-17093898_latest.zip'
Invoke-Download -Url $CmdlineUrl -Destination $cmdZip -Sha1 $CmdlineSha1 -Size $CmdlineSize
$cmdlineLatest = Join-Path $SdkRoot 'cmdline-tools\latest'
$sdkManager = Join-Path $cmdlineLatest 'bin\sdkmanager.bat'
if (-not (Test-Path -LiteralPath $sdkManager)) {
    $extract = Join-Path $TmpDir 'extract-cmdline-tools'
    if (Test-Path -LiteralPath $extract) { Remove-Item -LiteralPath $extract -Recurse -Force }
    Expand-ZipTo -Zip $cmdZip -Destination $extract
    $inner = Join-Path $extract 'cmdline-tools'
    if (-not (Test-Path -LiteralPath $inner)) {
        $inner = (Get-ChildItem -LiteralPath $extract -Directory | Select-Object -First 1).FullName
    }
    if (-not (Test-Path -LiteralPath (Join-Path $inner 'bin\sdkmanager.bat'))) {
        throw 'sdkmanager.bat missing in cmdline-tools archive'
    }
    New-Item -ItemType Directory -Force -Path (Split-Path -Parent $cmdlineLatest) | Out-Null
    if (Test-Path -LiteralPath $cmdlineLatest) { Remove-Item -LiteralPath $cmdlineLatest -Recurse -Force }
    Move-Item -LiteralPath $inner -Destination $cmdlineLatest
    Remove-Item -LiteralPath $extract -Recurse -Force -ErrorAction SilentlyContinue
    Write-Host "installed: cmdline-tools 24.0 -> $cmdlineLatest"
} else {
    Write-Host "present: cmdline-tools -> $cmdlineLatest"
}

# --- SDK licenses and packages (non-interactive) ---
# cmdline-tools 24.0 ships the new Android CLI (`android sdk install`); the
# legacy sdkmanager.bat is deprecated and rejects semicolon package specs.
$androidCli = Join-Path $cmdlineLatest 'bin\android.exe'
if (-not (Test-Path -LiteralPath $androidCli)) { throw "Missing Android CLI: $androidCli" }

$sdkPackages = @(
    @{ Cli = 'platforms/android-37.0'; Probe = 'platforms\android-37.0\android.jar' },
    @{ Cli = 'build-tools/36.0.0'; Probe = 'build-tools\36.0.0\aapt2.exe' },
    @{ Cli = 'platform-tools'; Probe = 'platform-tools\adb.exe' }
)
$yesLines = (1..40 | ForEach-Object { 'y' }) -join "`n"
foreach ($pkg in $sdkPackages) {
    $probe = Join-Path $SdkRoot $pkg.Probe
    if (Test-Path -LiteralPath $probe) {
        Write-Host ("present: " + $pkg.Cli)
        continue
    }
    Write-Host ("android sdk install " + $pkg.Cli)
    $previousEap = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    $yesLines | & $androidCli "--sdk=$SdkRoot" sdk install $pkg.Cli 2>&1 | ForEach-Object { Write-Host $_ }
    $installExit = $LASTEXITCODE
    $ErrorActionPreference = $previousEap
    if ($installExit -ne 0) { throw "android sdk install $($pkg.Cli) failed with exit code $installExit" }
}

$requiredFiles = @(
    (Join-Path $SdkRoot 'platforms\android-37.0\android.jar'),
    (Join-Path $SdkRoot 'build-tools\36.0.0\aapt2.exe'),
    (Join-Path $SdkRoot 'build-tools\36.0.0\apksigner.bat'),
    (Join-Path $SdkRoot 'build-tools\36.0.0\zipalign.exe'),
    (Join-Path $SdkRoot 'platform-tools\adb.exe')
)
foreach ($file in $requiredFiles) {
    if (-not (Test-Path -LiteralPath $file)) { throw "Required SDK file missing after install: $file" }
}
Write-Host ("SDK: installed " + (($sdkPackages | ForEach-Object { $_.Cli }) -join ', '))

# --- Gradle wrapper in android/ ---
$androidDir = Join-Path $RepoRoot 'android'
$wrapperJar = Join-Path $androidDir 'gradle\wrapper\gradle-wrapper.jar'
$wrapperProps = Join-Path $androidDir 'gradle\wrapper\gradle-wrapper.properties'
if (-not (Test-Path -LiteralPath $wrapperJar)) {
    $gen = Join-Path $TmpDir 'wrapper-gen'
    if (Test-Path -LiteralPath $gen) { Remove-Item -LiteralPath $gen -Recurse -Force }
    New-Item -ItemType Directory -Force -Path $gen | Out-Null
    Set-Content -LiteralPath (Join-Path $gen 'settings.gradle.kts') -Value 'rootProject.name = "wrapper-gen"' -Encoding ASCII
    Write-Host "gradle: generating wrapper $GradleVersion"
    $previousEap = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    & $gradleBat -p $gen wrapper "--gradle-version=$GradleVersion" '--distribution-type=bin' '--no-daemon' '--console=plain' | ForEach-Object { Write-Host $_ }
    $wrapperExit = $LASTEXITCODE
    $ErrorActionPreference = $previousEap
    if ($wrapperExit -ne 0) { throw "Gradle wrapper generation failed with exit code $wrapperExit" }
    New-Item -ItemType Directory -Force -Path (Join-Path $androidDir 'gradle\wrapper') | Out-Null
    Copy-Item -LiteralPath (Join-Path $gen 'gradlew') -Destination (Join-Path $androidDir 'gradlew') -Force
    Copy-Item -LiteralPath (Join-Path $gen 'gradlew.bat') -Destination (Join-Path $androidDir 'gradlew.bat') -Force
    Copy-Item -LiteralPath (Join-Path $gen 'gradle\wrapper\gradle-wrapper.jar') -Destination $wrapperJar -Force
    Copy-Item -LiteralPath (Join-Path $gen 'gradle\wrapper\gradle-wrapper.properties') -Destination $wrapperProps -Force
    Remove-Item -LiteralPath $gen -Recurse -Force -ErrorAction SilentlyContinue
    Write-Host "installed: Gradle wrapper -> $androidDir"
} else {
    Write-Host "present: Gradle wrapper -> $androidDir"
}

if (-not (Test-Path -LiteralPath $wrapperProps)) { throw "Missing $wrapperProps" }
$propsText = Get-Content -LiteralPath $wrapperProps -Raw
if ($propsText -notmatch '(?m)^distributionSha256Sum=') {
    $propsText = $propsText.TrimEnd() + "`ndistributionSha256Sum=$GradleSha256`n"
    Set-Content -LiteralPath $wrapperProps -Value $propsText -Encoding ASCII -NoNewline
}
if ($propsText -notmatch [regex]::Escape("gradle-$GradleVersion-bin.zip")) {
    throw "Wrapper distributionUrl does not point at gradle-$GradleVersion-bin.zip"
}
Write-Host "wrapper: distributionSha256Sum verified in gradle-wrapper.properties"

Show-Space 'done'
Write-Host 'Android toolchain bootstrap complete.'
