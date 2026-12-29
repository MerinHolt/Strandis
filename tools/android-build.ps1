#requires -Version 5.1
<#
Builds and verifies the Strandis Android release APK.
All caches, temp files and toolchains stay under P:\Strandis.
#>
[CmdletBinding()]
param()

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$RepoRoot = Split-Path -Parent $PSScriptRoot
$Toolchains = Join-Path $RepoRoot '.toolchains'
$TmpDir = Join-Path $RepoRoot '.tmp'
$SdkRoot = Join-Path $Toolchains 'android-sdk'
$JdkDir = Join-Path $Toolchains 'jdk21'
$AndroidDir = Join-Path $RepoRoot 'android'
$DistDir = Join-Path $RepoRoot 'dist'
$SecretFile = Join-Path $RepoRoot '.secrets\android\release-signing.properties'
$LogFile = Join-Path $TmpDir 'android-build-gradle.log'

foreach ($dir in @($TmpDir, (Join-Path $Toolchains 'gradle'), (Join-Path $Toolchains '.android'), $DistDir)) {
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
}

# Optional shared environment. Overridden below so the Android build never depends on C:.
$envScript = Join-Path $PSScriptRoot 'env.ps1'
if (Test-Path -LiteralPath $envScript) {
    . $envScript
}

$env:TMP = $TmpDir
$env:TEMP = $TmpDir
$env:TMPDIR = $TmpDir
$env:JAVA_HOME = $JdkDir
$env:ANDROID_HOME = $SdkRoot
$env:ANDROID_SDK_ROOT = $SdkRoot
$env:ANDROID_USER_HOME = Join-Path $Toolchains '.android'
Remove-Item -Path 'Env:ANDROID_PREFS_ROOT' -ErrorAction SilentlyContinue
$env:GRADLE_USER_HOME = Join-Path $Toolchains 'gradle'
$env:JAVA_TOOL_OPTIONS = "-Djava.io.tmpdir=$TmpDir -Duser.home=$(Join-Path $Toolchains 'home')"
$env:Path = "$JdkDir\bin;$SdkRoot\build-tools\36.0.0;$SdkRoot\platform-tools;$env:Path"

function Fail([string]$Message) {
    Write-Host "ERROR: $Message"
    exit 1
}

function Show-Space([string]$Label) {
    $p = Get-PSDrive P
    $c = Get-PSDrive C
    Write-Host ("[{0}] P: free {1:N2} GB | C: free {2:N2} GB" -f $Label, ($p.Free / 1GB), ($c.Free / 1GB))
}

function Invoke-Capture {
    param(
        [Parameter(Mandatory)][string]$FilePath,
        [Parameter(Mandatory)][string[]]$Arguments
    )
    $previousEap = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $text = (& $FilePath @Arguments 2>&1 | Out-String)
        $code = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $previousEap
    }
    return [pscustomobject]@{ ExitCode = $code; Output = $text }
}

Show-Space 'start'

$required = @(
    (Join-Path $JdkDir 'bin\java.exe'),
    (Join-Path $SdkRoot 'platforms\android-37.0\android.jar'),
    (Join-Path $SdkRoot 'build-tools\36.0.0\aapt2.exe'),
    (Join-Path $SdkRoot 'build-tools\36.0.0\apksigner.bat'),
    (Join-Path $SdkRoot 'build-tools\36.0.0\zipalign.exe'),
    (Join-Path $AndroidDir 'gradlew.bat'),
    (Join-Path $AndroidDir 'gradle\wrapper\gradle-wrapper.jar')
)
foreach ($file in $required) {
    if (-not (Test-Path -LiteralPath $file)) {
        Fail "Missing $file. Run tools\bootstrap-android.ps1 first."
    }
}

if (-not (Test-Path -LiteralPath $SecretFile)) {
    Fail "Missing release signing secrets file: $SecretFile"
}

# Load release signing variables from the untracked secrets file into the child environment.
$loaded = 0
Get-Content -LiteralPath $SecretFile | ForEach-Object {
    $line = $_.Trim()
    if ($line -and -not $line.StartsWith('#')) {
        $pair = $line -split '=', 2
        if ($pair.Count -ne 2) { Fail "Malformed line in $SecretFile" }
        $name = $pair[0].Trim()
        if ($name -notin @('STRANDIS_KEYSTORE_PATH', 'STRANDIS_KEYSTORE_PASSWORD', 'STRANDIS_KEY_ALIAS', 'STRANDIS_KEY_PASSWORD')) {
            Fail "Unexpected key in $SecretFile`: $name"
        }
        Set-Item -Path "Env:$name" -Value $pair[1].Trim()
        $loaded++
    }
}
if ($loaded -ne 4) { Fail "Expected 4 signing variables in $SecretFile, found $loaded" }
foreach ($name in @('STRANDIS_KEYSTORE_PATH', 'STRANDIS_KEYSTORE_PASSWORD', 'STRANDIS_KEY_ALIAS', 'STRANDIS_KEY_PASSWORD')) {
    if (-not [Environment]::GetEnvironmentVariable($name)) { Fail "Signing variable $name is empty" }
}
if (-not (Test-Path -LiteralPath $env:STRANDIS_KEYSTORE_PATH)) {
    Fail "Release keystore not found: $env:STRANDIS_KEYSTORE_PATH"
}

$javaResult = Invoke-Capture -FilePath "$JdkDir\bin\java.exe" -Arguments @('-version')
$javaVersion = $javaResult.Output.Trim()
Write-Host ("JDK: " + (($javaVersion -split "`r?`n") -join ' | '))
if ($javaResult.ExitCode -ne 0) { Fail "Bootstrapped JDK failed to run with exit code $($javaResult.ExitCode)" }

$gradlew = Join-Path $AndroidDir 'gradlew.bat'
$gradleArgs = @('-p', $AndroidDir, ':app:assembleRelease', '--no-daemon', '--console=plain')
Write-Host ("RUN: gradlew.bat " + ($gradleArgs -join ' '))
$previousEap = $ErrorActionPreference
$ErrorActionPreference = 'Continue'
& $gradlew @gradleArgs 2>&1 | Tee-Object -FilePath $LogFile | ForEach-Object { Write-Host ($_ | Out-String).TrimEnd() }
$buildExit = $LASTEXITCODE
$ErrorActionPreference = $previousEap
Write-Host "GRADLE_EXIT=$buildExit"
if ($buildExit -ne 0) {
    if (Test-Path -LiteralPath $LogFile) {
        Write-Host '--- last 40 Gradle log lines ---'
        Get-Content -LiteralPath $LogFile -Tail 40 | ForEach-Object { Write-Host $_ }
    }
    Fail "Gradle assembleRelease failed with exit code $buildExit (log: $LogFile)"
}

$apk = Join-Path $AndroidDir 'app\build\outputs\apk\release\app-release.apk'
if (-not (Test-Path -LiteralPath $apk)) {
    $found = Get-ChildItem -LiteralPath (Join-Path $AndroidDir 'app\build\outputs\apk\release') -Filter '*.apk' -ErrorAction SilentlyContinue
    if (-not $found) { Fail 'No release APK found under android\app\build\outputs\apk\release' }
    $apk = $found[0].FullName
}

$apksigner = Join-Path $SdkRoot 'build-tools\36.0.0\apksigner.bat'
$aapt2 = Join-Path $SdkRoot 'build-tools\36.0.0\aapt2.exe'
$zipalign = Join-Path $SdkRoot 'build-tools\36.0.0\zipalign.exe'

# --- apksigner ---
$signResult = Invoke-Capture -FilePath $apksigner -Arguments @('verify', '--verbose', '--print-certs', $apk)
$signOut = $signResult.Output.Trim()
$signExit = $signResult.ExitCode
Write-Host '--- apksigner verify --verbose --print-certs ---'
Write-Host $signOut
Write-Host "APKSIGNER_EXIT=$signExit"
if ($signExit -ne 0) { Fail "apksigner verification failed with exit code $signExit" }
if ($signOut -notmatch 'Verifies') { Fail 'apksigner did not report Verifies' }
if ($signOut -match 'CN=Android Debug') { Fail 'APK is signed with the Android debug key' }
if ($signOut -notmatch 'CN=Strandis Dev Release') { Fail 'APK is not signed with the Strandis dev release key' }
if ($signOut -notmatch 'v2 scheme \(APK Signature Scheme v2\): true') { Fail 'APK Signature Scheme v2 is not verified' }
if ($signOut -notmatch 'v3 scheme \(APK Signature Scheme v3\): true') { Fail 'APK Signature Scheme v3 is not verified' }

# --- aapt2 badging ---
$badgingResult = Invoke-Capture -FilePath $aapt2 -Arguments @('dump', 'badging', $apk)
$badging = $badgingResult.Output
$badgingExit = $badgingResult.ExitCode
Write-Host '--- aapt2 dump badging (selected) ---'
$badgingLines = $badging -split "`r?`n"
$selected = $badgingLines | Where-Object {
    $_ -match "^(package:|minSdkVersion:|sdkVersion:|targetSdkVersion:|uses-permission:|uses-permission-sdk-23:|application-label:|launchable-activity:|native-code:|application-debuggable)"
}
$selected | ForEach-Object { Write-Host $_ }
Write-Host "AAPT2_EXIT=$badgingExit"
if ($badgingExit -ne 0) { Fail "aapt2 dump badging failed with exit code $badgingExit" }
if ($badging -notmatch "package: name='dev\.strandis\.controller'") { Fail 'Unexpected package name' }
if ($badging -notmatch "minSdkVersion:'26'") { Fail 'minSdk is not 26' }
if ($badging -notmatch "targetSdkVersion:'35'") { Fail 'targetSdk is not 35' }
if ($badging -match 'application-debuggable') { Fail 'Release APK is marked debuggable' }
# AndroidX (core/activity) merges a self-scoped signature permission used by
# ContextCompat.registerReceiver. It is not a system/dangerous permission.
$allowedPermissions = @(
    'android.permission.INTERNET',
    'android.permission.ACCESS_NETWORK_STATE',
    'android.permission.CAMERA',
    'android.permission.REQUEST_INSTALL_PACKAGES',
    'dev.strandis.controller.DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION'
)
$permissions = @([regex]::Matches($badging, "(?m)^uses-permission(?:-sdk-23)?: name='([^']+)'") | ForEach-Object { $_.Groups[1].Value })
$unexpected = @($permissions | Where-Object { $_ -notin $allowedPermissions })
if ($permissions -notcontains 'android.permission.INTERNET') { Fail 'INTERNET permission missing' }
if ($unexpected.Count -gt 0) {
    Fail ("Unexpected permissions: " + ($unexpected -join ', '))
}

# --- zipalign ---
$alignResult = Invoke-Capture -FilePath $zipalign -Arguments @('-c', '-v', '4', $apk)
$alignOut = $alignResult.Output
$alignExit = $alignResult.ExitCode
$alignTail = ($alignOut.Trim() -split "`r?`n" | Select-Object -Last 2) -join ' | '
Write-Host ("ZIPALIGN_EXIT=$alignExit | " + $alignTail)
if ($alignExit -ne 0) {
    Write-Host $alignOut
    Fail "zipalign verification failed with exit code $alignExit"
}

# --- publish verified artifact ---
$apkName = 'Strandis-0.1.0.apk'
$distApk = Join-Path $DistDir $apkName
Copy-Item -LiteralPath $apk -Destination $distApk -Force
$hash = (Get-FileHash -LiteralPath $distApk -Algorithm SHA256).Hash.ToLowerInvariant()
$size = (Get-Item -LiteralPath $distApk).Length
Set-Content -LiteralPath "$distApk.sha256" -Value "$hash  $apkName" -Encoding ASCII

Write-Host '--- artifact ---'
Write-Host "APK=$distApk"
Write-Host "APK_SIZE_BYTES=$size"
Write-Host "APK_SHA256=$hash"
Show-Space 'done'
Write-Host 'Android release build verified.'
