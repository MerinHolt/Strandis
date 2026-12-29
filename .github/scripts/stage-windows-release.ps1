$ErrorActionPreference = 'Stop'
$version = $env:VERSION
$repo = $env:RELEASE_REPO
$tag = $env:RELEASE_TAG
if ([string]::IsNullOrWhiteSpace($version)) { throw 'VERSION is empty.' }
if ([string]::IsNullOrWhiteSpace($repo)) { throw 'RELEASE_REPO is empty.' }
if ([string]::IsNullOrWhiteSpace($tag)) { throw 'RELEASE_TAG is empty.' }
if ($tag -ne "v$version") { throw "RELEASE_TAG '$tag' does not match VERSION '$version'." }
$candidates = @('target\release\bundle\nsis', 'desktop\src-tauri\target\release\bundle\nsis')
$bundleDir = $null
foreach ($candidate in $candidates) {
  if (Test-Path -LiteralPath $candidate -PathType Container) {
    $bundleDir = $candidate
    break
  }
}
if (-not $bundleDir) {
  throw "NSIS bundle directory not found. Looked in: $($candidates -join ', ')"
}
$installers = @(Get-ChildItem -LiteralPath $bundleDir -Filter '*.exe' -File)
if ($installers.Count -ne 1) {
  throw "Expected exactly one NSIS installer in ${bundleDir}, found $($installers.Count)"
}
$installer = $installers[0]
$expectedName = "Strandis_${version}_x64-setup.exe"
if ($installer.Name -ne $expectedName) {
  throw "Unexpected NSIS installer name '$($installer.Name)'; expected '$expectedName'."
}
$sigPath = "$($installer.FullName).sig"
if (-not (Test-Path -LiteralPath $sigPath -PathType Leaf)) {
  $sigs = @(Get-ChildItem -LiteralPath $bundleDir -Filter '*.sig' -File)
  if ($sigs.Count -ne 1) {
    throw "No signature file matching $($installer.Name).sig and expected exactly one .sig in $bundleDir (found $($sigs.Count))"
  }
  $sigPath = $sigs[0].FullName
}
$signature = (Get-Content -LiteralPath $sigPath -Raw).Trim()
if ([string]::IsNullOrWhiteSpace($signature)) {
  throw "Updater signature file is empty: $sigPath"
}
$stageDir = Join-Path (Get-Location) 'desktop-release'
if (Test-Path -LiteralPath $stageDir) {
  Remove-Item -LiteralPath $stageDir -Recurse -Force
}
New-Item -ItemType Directory -Path $stageDir | Out-Null
Copy-Item -LiteralPath $installer.FullName -Destination (Join-Path $stageDir $installer.Name)
Copy-Item -LiteralPath $sigPath -Destination (Join-Path $stageDir "$($installer.Name).sig")
$encodedName = [System.Uri]::EscapeDataString($installer.Name)
$downloadUrl = "https://github.com/$repo/releases/download/$tag/$encodedName"
$pubDate = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
$latest = [ordered]@{
  version   = $version
  notes     = "Strandis $version. See the GitHub release notes for details."
  pub_date  = $pubDate
  platforms = [ordered]@{
    'windows-x86_64' = [ordered]@{
      signature = $signature
      url       = $downloadUrl
    }
  }
}
$latestPath = Join-Path $stageDir 'latest.json'
$json = ($latest | ConvertTo-Json -Depth 6) -replace "`r`n", "`n"
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)
[System.IO.File]::WriteAllText($latestPath, $json + "`n", $utf8NoBom)
$parsed = Get-Content -LiteralPath $latestPath -Raw | ConvertFrom-Json
if ($parsed.version -ne $version) { throw 'latest.json version mismatch' }
if ($parsed.platforms.'windows-x86_64'.url -ne $downloadUrl) { throw 'latest.json url mismatch' }
if ([string]::IsNullOrWhiteSpace($parsed.platforms.'windows-x86_64'.signature)) { throw 'latest.json signature missing' }
Write-Host "Installer: $($installer.Name)"
Write-Host "Signature file: $sigPath (trimmed length $($signature.Length))"
Write-Host "Download URL: $downloadUrl"
Get-ChildItem -LiteralPath $stageDir | ForEach-Object { Write-Host "Staged: $($_.Name) ($($_.Length) bytes)" }
