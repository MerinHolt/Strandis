# Strandis Release and Distribution

This document describes how Strandis desktop (Windows) and Android builds are released, how the apps discover and install updates, which GitHub Actions secrets are required, and how to cut a release.

## 1. Architecture and release flow

```
git tag vX.Y.Z  ->  git push origin vX.Y.Z
                          |
                          v
             GitHub Actions: .github/workflows/release.yml
             +----------------------+   +-----------------------+
             | desktop job          |   | android job           |
             | windows-latest       |   | ubuntu-latest         |
             | - npm ci / build     |   | - JDK 21              |
             | - invariants, fmt,   |   | - Android SDK 37.0    |
             |   clippy, cargo test |   | - testReleaseUnitTest |
             | - NSIS installer +   |   | - assembleRelease     |
             |   .sig (minisign)    |   | - apksigner/zipalign  |
             | - latest.json        |   | - Strandis-X.Y.Z.apk  |
             |                      |   |   + .apk.sha256       |
             +----------+-----------+   +-----------+-----------+
                        |                           |
                        +-------------+-------------+
                                      v
                        publish job (ubuntu-latest)
                        - creates GitHub Release for the tag
                          (non-draft, non-prerelease)
                        - uploads all assets
                                      |
                                      v
                   GitHub Release "latest" for the tag
                   - <installer>.exe
                   - <installer>.exe.sig
                   - latest.json
                   - Strandis-X.Y.Z.apk
                   - Strandis-X.Y.Z.apk.sha256
                                      |
              +-----------------------+-----------------------+
              v                                               v
   Desktop (Tauri updater)                       Android (GitHub API)
   GET .../releases/latest/download/latest.json  GET .../releases/latest
   verify minisign signature                     compare semver, require SHA-256
   download installer, user confirms             download APK, verify checksum
   app restarts into new version                 user confirms OS install prompt
```

`.github/workflows/ci.yml` runs the same checks on every branch push and pull request without any signing secrets: Windows invariant/Rust/desktop checks and Android debug unit tests.

## 2. Repository visibility

The repository **must remain public**.

Both apps check for updates anonymously against the GitHub REST API and release download URLs:

- Desktop requests `https://github.com/<owner>/<repo>/releases/latest/download/latest.json`.
- Android requests `https://api.github.com/repos/<owner>/<repo>/releases/latest` and downloads the APK and checksum assets.

Unauthenticated requests to a private repository return `404`, so updates would silently stop working if the repository were made private. Do not put private data, signing keys, or keystores in the repository.

## 3. Versioning and tags

- Release tags use strict `vMAJOR.MINOR.PATCH`, for example `v0.1.0`. The tag pattern in `release.yml` is `v*`, and every release job (`desktop`, `android`, and independently `publish`) invokes `.github/scripts/validate-release-tag.sh`, which rejects anything that is not exactly `v<digits>.<digits>.<digits>` with no leading zeros, no pre-release or build suffixes, `major <= 2000`, and `minor`/`patch <= 999`. The script also rejects `v0.0.0` because the Android `versionCode` must be positive. The `publish` job does not rely on upstream validation alone.
- `VERSION` is the tag without the leading `v`.
- Tags must be monotonic: every release must have a higher semver than the previous one. Both apps only offer an update when the published version is newer than the installed version.
- Android `versionCode` is derived from the version name:

  ```
  VERSION_CODE = major * 1000000 + minor * 1000 + patch
  ```

  Examples: `0.1.0 -> 1000`, `0.1.1 -> 1001`, `0.2.0 -> 2000`, `1.0.0 -> 1000000`. Major must be at most `2000` and minor and patch must each be below `1000` so the encoding stays unambiguous and fits a signed 32-bit integer. `0.0.0` is rejected because `versionCode` must be greater than zero.
- The Windows workflow patches `desktop/src-tauri/tauri.conf.json` `version` to `VERSION` in the CI workspace only. Local defaults in the repository are not bumped by the workflow and should not be edited for a release.
- The Android workflow passes `STRANDIS_VERSION_NAME=$VERSION` and `STRANDIS_VERSION_CODE=<computed>` as environment variables to Gradle; `android/app/build.gradle.kts` defaults stay untouched.

## 4. Release assets and what each app expects

| Asset | Produced by | Consumed by |
| --- | --- | --- |
| `Strandis_X.Y.Z_x64-setup.exe` (exact name enforced by the release workflow) | Tauri NSIS bundle | Desktop updater downloads it from the URL in `latest.json` |
| `Strandis_X.Y.Z_x64-setup.exe.sig` | Tauri updater signing (`TAURI_SIGNING_PRIVATE_KEY`) | Published as-is; its content is embedded into `latest.json` |
| `latest.json` | Windows release job | Desktop updater manifest (Tauri v2 static JSON format) |
| `Strandis-X.Y.Z.apk` | Android release build | Android updater downloads this exact name |
| `Strandis-X.Y.Z.apk.sha256` | Android release job | Android updater verifies the APK checksum |

`latest.json` has this shape (the `url` and `signature` are generated dynamically from the actual installer filename, tag, repository, and `.sig` content):

```json
{
  "version": "0.1.0",
  "notes": "Strandis 0.1.0. See the GitHub release notes for details.",
  "pub_date": "2026-12-29T12:00:00Z",
  "platforms": {
    "windows-x86_64": {
      "signature": "<exact trimmed content of the .sig file>",
      "url": "https://github.com/<owner>/<repo>/releases/download/v0.1.0/<installer filename>"
    }
  }
}
```

The `Strandis-X.Y.Z.apk.sha256` file contains one line in standard `sha256sum` format:

```
<sha256 hex>  Strandis-X.Y.Z.apk
```

GitHub also computes an asset `digest` (`sha256:...`) for every uploaded file; the Android app accepts either the sidecar file or the GitHub digest.

Asset names are contractual. Renaming, deleting, or replacing published assets breaks update checks for installed clients.

## 5. Update behavior

### Desktop (Windows)

- The Tauri v2 updater plugin checks the endpoint compiled into the app: `https://github.com/<owner>/<repo>/releases/latest/download/latest.json`. The repository slug comes from the `STRANDIS_GITHUB_REPO` build-time environment variable (set to `${{ github.repository }}` in both workflows; local default is `MerinHolt/Strandis`).
- The updater downloads `latest.json`, compares `version` with the installed version, and downloads the installer from `platforms.windows-x86_64.url`.
- The installer is verified against the minisign public key embedded in `tauri.conf.json` before anything runs. A mismatch, a missing signature, or an unreachable manifest aborts the update.
- Installation is never silent: the user confirms the update in the app, the NSIS installer runs, and the app restarts into the new version.
- `latest.json` must be attached to the latest non-draft, non-prerelease GitHub Release.

### Android

- The app queries `https://api.github.com/repos/<owner>/<repo>/releases/latest` unauthenticated (public repository required). The repository slug is compiled from `STRANDIS_GITHUB_REPO` via `BuildConfig`.
- The release version is parsed as semver and compared with the installed version; only a newer version is offered.
- Required assets: `Strandis-X.Y.Z.apk` and `Strandis-X.Y.Z.apk.sha256` (or the GitHub asset `digest` field). The app downloads the APK, verifies its SHA-256 digest, and refuses to install on mismatch. Missing checksums stop the update.
- The user confirms the download and installation. The app then hands the APK to the system installer through a `FileProvider` URI and the `android.permission.REQUEST_INSTALL_PACKAGES` permission (unknown sources / install unknown apps).
- Android always shows its own OS-level confirmation dialog; the app cannot install silently. If "install unknown apps" is not granted for Strandis, Android sends the user to the corresponding settings screen.
- Exact asset selection: the updater accepts only the asset named exactly `Strandis-<version>.apk` for the release tag version, with no fallback to other APK names (debug, unsigned, Wave 1, or mismatched-version assets are rejected). Its SHA-256 is taken from the GitHub asset `digest` field only when `digest` is a well-formed `sha256:<64-hex>` value; a malformed `sha256:` value fails closed with a checksum-format error, while an absent or non-`sha256:` digest falls back to the strict sha256sum-style sidecar `Strandis-<version>.apk.sha256`: a single line with a 64-hex digest, whitespace, an optional `*` binary marker, and the exact selected APK filename. Malformed sidecars, filename mismatches, and checksum mismatches fail closed.
- Network restrictions: updater requests are HTTPS-only, and every redirect hop is re-validated against an exact host allowlist (`api.github.com`, `github.com`, `objects.githubusercontent.com`, `release-assets.githubusercontent.com`, `codeload.github.com`) on the default HTTPS port (443) only. Automatic redirects are disabled; at most 5 redirects are followed.
- Archive verification before install: before launching the system installer, the downloaded APK is inspected with `PackageManager.getPackageArchiveInfo`. Its package name must match the app's own package name and its `versionCode` must equal the release versionCode derived from the tag version.
- Release signing guard: Gradle enforces the four `STRANDIS_*` signing environment variables both for common task-name patterns (`release`, `build`, `assemble`, `bundle`) and through a `gradle.taskGraph.whenReady` guard for resolved release tasks (`assembleRelease`, `bundleRelease`, `packageRelease*`, `installRelease*`); unit-test tasks are excluded and need no signing key.

## 6. Required GitHub Actions secrets

Configure these under **Settings -> Secrets and variables -> Actions** of the public repository. Never commit key material; `.secrets/` is gitignored and stays out of Git.

| Secret name | Value | Local source |
| --- | --- | --- |
| `TAURI_SIGNING_PRIVATE_KEY` | Content of the minisign private key file (Tauri v2 base64-encoded key) | `.secrets/updater/strandis.key` |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | Password protecting the Tauri signing key | `.secrets/updater/password.txt` |
| `ANDROID_KEYSTORE_BASE64` | Base64 encoding of the Android release keystore file | base64 of `.secrets/android/strandis-release.p12` |
| `ANDROID_KEYSTORE_PASSWORD` | Keystore password (`STRANDIS_KEYSTORE_PASSWORD`) | `.secrets/android/release-signing.properties` |
| `ANDROID_KEY_ALIAS` | Key alias (`STRANDIS_KEY_ALIAS`) | `.secrets/android/release-signing.properties` |
| `ANDROID_KEY_PASSWORD` | Key password (`STRANDIS_KEY_PASSWORD`) | `.secrets/android/release-signing.properties` |

The minisign public key corresponding to `TAURI_SIGNING_PRIVATE_KEY` must match `plugins.updater.pubkey` in `desktop/src-tauri/tauri.conf.json` and the pinned fingerprint checked by `.github/scripts/verify-minisign.mjs` (see "Release verification pins" below). The updater plugin's IPC permissions (`updater:*`) are not exposed in `desktop/src-tauri/capabilities/default.json`: that capability grants only `core:event:allow-listen` and `core:event:allow-unlisten`, so the renderer may only call the app's own `update_check` and `update_install` Rust commands, and it never passes URLs or file paths; those are resolved on the Rust side.

### Creating the secrets with the GitHub CLI

From the repository root on a machine that holds `.secrets/` (PowerShell):

```powershell
# Tauri updater signing key and password (file contents, no trailing newline required)
gh secret set TAURI_SIGNING_PRIVATE_KEY --body (Get-Content .secrets/updater/strandis.key -Raw).Trim()
gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD --body (Get-Content .secrets/updater/password.txt -Raw).Trim()

# Android release keystore as base64
$bytes = [System.IO.File]::ReadAllBytes((Resolve-Path .secrets/android/strandis-release.p12))
gh secret set ANDROID_KEYSTORE_BASE64 --body ([Convert]::ToBase64String($bytes))

# Android signing passwords and alias from the properties file
Get-Content .secrets/android/release-signing.properties | ForEach-Object {
  $line = $_.Trim()
  if ($line -and -not $line.StartsWith('#')) {
    $pair = $line -split '=', 2
    switch ($pair[0].Trim()) {
      'STRANDIS_KEYSTORE_PASSWORD' { gh secret set ANDROID_KEYSTORE_PASSWORD --body $pair[1].Trim() }
      'STRANDIS_KEY_ALIAS'         { gh secret set ANDROID_KEY_ALIAS --body $pair[1].Trim() }
      'STRANDIS_KEY_PASSWORD'      { gh secret set ANDROID_KEY_PASSWORD --body $pair[1].Trim() }
    }
  }
}
```

Verify with `gh secret list`.

Keep offline backups of `.secrets/updater/strandis.key`, `.secrets/updater/password.txt`, `.secrets/updater/strandis.key.pub`, and `.secrets/android/strandis-release.p12` plus its alias and passwords outside the repository and outside GitHub.

### Signing key rotation

- **Tauri updater key**: installed desktop copies only trust the public key compiled into them. Rotating the key pair requires generating a new key, posting the new private key/password, updating the public key in `tauri.conf.json`, updating the pinned fingerprint and key id in `.github/scripts/verify-minisign.mjs`, and shipping a release signed with the new key. Clients running an older build verify with the old embedded public key, so they will reject updates signed with the new key; plan rotation as a deliberate migration (optionally keep a bridge release signed with the old key that embeds the new public key before switching signing).
- **Android keystore**: Android only installs an update when the APK signing certificate matches the installed app. Losing or replacing the keystore means existing users cannot update in place and must uninstall and reinstall (losing app data unless exported). Back up the keystore and passwords; never regenerate it for convenience. Also note the CI workflow rejects debug-signed APKs.
- Rotating any secret in GitHub Actions only affects future workflow runs.

## 7. Release procedure

1. Ensure `main` is green in the `CI` workflow and the working tree is clean.
2. Choose a new version `X.Y.Z` strictly greater than the previous release. The first public release is `v0.1.0`.
3. Create and push an annotated tag:

   ```bash
   git tag -a v0.1.0 -m "Strandis v0.1.0"
   git push origin v0.1.0
   ```

4. The `Release` workflow runs:
   - `desktop`: validates the tag, installs and builds `desktop/`, runs invariants, `cargo fmt --check`, Clippy with `-D warnings`, `cargo test --workspace`, patches the Tauri version, builds the NSIS installer with updater signing, generates `latest.json`, verifies the `.sig` and `latest.json` signatures against the pinned minisign public key, and uploads the `desktop-release` artifact.
   - `android`: validates the tag, installs Android SDK `platforms;android-37.0` and `build-tools;36.0.0`, decodes the keystore to `$RUNNER_TEMP`, runs `:app:testReleaseUnitTest :app:assembleRelease` with the tag version and `versionCode`, verifies the APK with `apksigner` (rejecting debug certificates) and `zipalign`, uploads the `android-release` artifact, and removes the decoded keystore in an `if: always()` step.
   - `publish`: waits for both jobs, re-validates the tag format independently, checks out the tag (`persist-credentials: false`), verifies the exact five asset names (`Strandis_X.Y.Z_x64-setup.exe`, its non-empty `.sig`, `latest.json`, `Strandis-X.Y.Z.apk`, and `Strandis-X.Y.Z.apk.sha256`) including `sha256sum -c` for the APK sidecar, creates the GitHub Release for the tag (or reuses it on a re-run) and uploads all five assets. The release is neither a draft nor a pre-release, so `/releases/latest` resolves to it.
5. Watch the workflow run and confirm the release page lists the installer, its `.sig`, `latest.json`, the APK, and the `.sha256` sidecar.
6. Verify the update endpoints from an unauthenticated client (or a browser):

   ```bash
   curl -fsSL https://github.com/<owner>/<repo>/releases/latest/download/latest.json
   curl -fsSL https://api.github.com/repos/<owner>/<repo>/releases/latest
   ```

7. Roll out by installing the first release manually on test machines, then let installed copies update themselves on later versions.

### Re-runs and immutability

- The `publish` job is idempotent: if the release for the tag already exists, assets are uploaded again with `--clobber`.
- Do not delete, rename, or move published release assets. Installed clients may be mid-update and `latest.json` references the exact installer filename.
- Do not publish pre-releases or drafts for versions that should reach users: GitHub's `latest` endpoints ignore pre-releases and drafts, so the apps would keep seeing the previous release (or a 404 on the first release).
- To ship a fix, create a new higher tag; never move an existing tag. Moving a tag would leave release assets and `latest.json` inconsistent with what clients already downloaded.
- If a release is broken, publish a new fixed version as soon as possible; there is no client-side downgrade path.

### Release verification pins

The release workflow fails closed if a signing identity changes silently:

- **Desktop minisign key**: `.github/scripts/verify-minisign.mjs` verifies the installer `.sig` file and the `latest.json` signature against `plugins.updater.pubkey` in `desktop/src-tauri/tauri.conf.json`, and also requires that embedded key to match a hard-pinned SHA-256 fingerprint of the decoded 42-byte public key blob (`c3137dd365acfd3ff9c752e208be995aebe914c1da7e93fcc6b79da8755a63e9`) and key id (`118e9ecee1b9dfe0`). If `EXPECTED_MINISIGN_PUBKEY_SHA256` is set in the environment, it must equal the pinned fingerprint and cannot override it. An unexpected key fails with an `unexpected minisign public key` error before any signature is accepted. `node .github/scripts/verify-minisign.mjs --check-pubkey` validates the config alone (no release artifacts needed).
- **Android signing certificate**: the `Verify APK signature and alignment` step in `.github/workflows/release.yml` runs `apksigner` and requires every signer certificate SHA-256 digest to equal the pinned value `89fe796b0b88d3cbce0f0d4ac2d00c7045d4f45a0ab3c38a8b16410a898a2610` while rejecting debug certificates.
- Updating either pin (for example during key rotation) must be a deliberate, reviewed code change paired with the corresponding key change.

### First release / Wave 1 migration

The earlier Wave 1 APK was built before the in-app updater existed and has no update check. Existing Wave 1 installations will not receive an in-app notification and must manually install the first GitHub Release APK once. After that, later releases are offered by the in-app updater. Desktop builds from before the updater similarly require one manual install of the first NSIS release.

## 8. Local verification commands

These approximate what the workflows run. Local Windows toolchains live under `.toolchains/` and secrets under `.secrets/` (both gitignored); use `tools/env.ps1` or the repo's PowerShell tools to keep caches on the repository drive.

### Desktop (Windows, PowerShell)

```powershell
cd desktop
npm ci
npm run build            # also runs vue-tsc --noEmit
npm run typecheck
cd ..
pwsh -NoProfile -File tools/check-invariants.ps1
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

To rehearse the NSIS + updater build locally, temporarily set `version` in `desktop/src-tauri/tauri.conf.json` (or accept the local value), expose the signing key and password, then build with the `@tauri-apps/cli` devDependency installed by `npm ci`:

```powershell
$env:TAURI_SIGNING_PRIVATE_KEY = (Get-Content .secrets/updater/strandis.key -Raw).Trim()
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = (Get-Content .secrets/updater/password.txt -Raw).Trim()
$env:STRANDIS_GITHUB_REPO = 'MerinHolt/Strandis'
cd desktop
npm exec -- tauri build --bundles nsis
# Installer and .sig appear under ..\target\release\bundle\nsis (workspace root target)
```

Revert any local `tauri.conf.json` version change afterwards.

### Android

Local Windows flow (uses `.secrets/android/release-signing.properties` and bootstrapped SDK/JDK):

```powershell
powershell -ExecutionPolicy Bypass -File tools/android-build.ps1
```

CI-style flow on Linux/macOS (or approximate locally with JDK 21 and Android SDK `platforms;android-37.0`, `build-tools;36.0.0`):

```bash
export STRANDIS_KEYSTORE_PATH=/absolute/path/strandis-release.p12
export STRANDIS_KEYSTORE_PASSWORD=...
export STRANDIS_KEY_ALIAS=...
export STRANDIS_KEY_PASSWORD=...
export STRANDIS_VERSION_NAME=0.1.0
export STRANDIS_VERSION_CODE=1000
export STRANDIS_GITHUB_REPO=MerinHolt/Strandis
cd android
chmod +x ./gradlew
./gradlew :app:testReleaseUnitTest :app:assembleRelease --no-daemon --console=plain
"$ANDROID_HOME/build-tools/36.0.0/apksigner" verify --verbose --print-certs app/build/outputs/apk/release/app-release.apk
"$ANDROID_HOME/build-tools/36.0.0/zipalign" -c -v 4 app/build/outputs/apk/release/app-release.apk
```

For the CI debug-only test job (no signing secrets needed):

```bash
cd android
./gradlew :app:testDebugUnitTest --no-daemon --console=plain
```

### Workflow notes and assumptions

- `.github/scripts/validate-release-tag.sh` is the single source of truth for release tag validation across all three release jobs; it exports `VERSION` and `VERSION_CODE` for downstream steps.
- The Tauri bundle output directory is resolved dynamically: the workflow checks `target/release/bundle/nsis` and `desktop/src-tauri/target/release/bundle/nsis` and fails with a clear error if the directory, installer, or `.sig` file is missing. The installer must be exactly `Strandis_<version>_x64-setup.exe` and the `publish` job re-checks the exact five asset names before creating the release. Previous NSIS bundle output is removed before building to avoid stale artifacts from cache.
- Android SDK package names (`platforms;android-37.0`, `build-tools;36.0.0`) mirror the local bootstrapped SDK; update the workflow if the compile SDK or build-tools version in `android/app/build.gradle.kts` / `android/gradle/libs.versions.toml` changes.
- `android/gradle.properties` is shared by local Windows and Linux CI builds and does not hardcode a temp directory. Local Windows builds get their temp directory from `JAVA_TOOL_OPTIONS` and environment variables set by `tools/env.ps1` and `tools/android-build.ps1`. On Linux runners the workflow writes `org.gradle.jvmargs` to the user-level `~/.gradle/gradle.properties`, which takes precedence over the project file, so Gradle JVM arguments stay deterministic.
- The Android workflow runs `chmod +x android/gradlew` because executable bits can be lost when the repository is created on Windows.
- `release.yml` uses the default `GITHUB_TOKEN` with `contents: write` only in the `publish` job; the build jobs run with read-only permissions. No `pull_request_target` triggers are used. All `uses:` action references are pinned to full 40-character commit SHAs with a trailing version comment (for example `actions/checkout@11d5960a326750d5838078e36cf38b85af677262 # v4`), and every `actions/checkout` step sets `persist-credentials: false` because no job pushes via git. The NSIS build invokes the locked local Tauri CLI through `npm exec -- tauri build --bundles nsis` instead of fetching a package with `npx`.
