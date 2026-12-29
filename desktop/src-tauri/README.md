# Strandis Desktop Shell (Tauri v2)

Tauri v2 shell for Strandis. It hosts the already verified Vue renderer
(`desktop/src`, built into `desktop/dist`) and wires it to `crates/strandis-core`
through async commands. All persistence, TLS identity, limits and networking
live in the core crate; this shell only bridges IPC, events and video frames.
It also adds a Windows system tray icon, per-user autostart and a keep-awake
request while the host is running.

**Status: beta.** The shell ships as a Windows NSIS installer
(`bundle.active: true`, `targets: ["nsis"]`) with signed auto-updates from
GitHub Releases. Run it locally with `cargo run` or launch the built executable
from `target/debug/strandis-desktop.exe`.

## Build and run

```powershell
# From the repository root
. .\tools\env.ps1
cargo build -p strandis-desktop
cargo run -p strandis-desktop
```

The renderer bundle is embedded at compile time from `desktop/dist`
(`frontendDist: "../dist"`, no `devUrl`). Rebuild the renderer first if
`desktop/src` changed:

```powershell
Set-Location desktop
npm run build
```

Creating the installer with Tauri CLI also requires the updater signing key,
which is provided only in CI through environment variables:

```powershell
$env:TAURI_SIGNING_PRIVATE_KEY = "<contents of the minisign private key>"
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = "<key password>"
npx tauri build
```

The matching public key is committed in `tauri.conf.json`
(`plugins.updater.pubkey`) and pinned in `.github/scripts/verify-minisign.mjs`: the key id is
`118e9ecee1b9dfe0` and the SHA-256 of the 42-byte decoded public key blob is
`c3137dd365acfd3ff9c752e208be995aebe914c1da7e93fcc6b79da8755a63e9`. Changing the signing key
requires updating that pin. CI runs
`node .github/scripts/verify-minisign.mjs --check-pubkey` to validate the config alone. Never
commit the private key.

## Shell layout

- `src/main.rs` - builds `Core` via `Core::with_default_paths(CoreConfig::default())`
  (initialization failure is fatal), starts `KeepAwake` and `ShellState`,
  registers the updater plugin and commands, builds the tray icon, starts the
  event bridge, loads settings to apply `preventSleep` and runs `core.shutdown()`
  after the Tauri event loop exits.
- `src/commands_update.rs` - GitHub Releases update check/install commands and
  progress events.
- `src/events.rs` - forwards every `EventEnvelope` from the core broadcast bus
  to the renderer as `strandis://event`; `Lagged` keeps the loop alive and
  `Closed` stops it. `hostStatus` envelopes also sync `ShellState` host state.
- `src/commands_host.rs` - host lifecycle and network diagnostics commands;
  `host_start`/`host_stop` update `ShellState`.
- `src/commands_settings.rs` - settings, saved hosts and history commands;
  `settings_save` applies the saved `preventSleep` value to `ShellState`.
- `src/commands_system.rs` - per-user Windows autostart commands
  (`autostart_get`, `autostart_set`).
- `src/commands_client.rs` - client session, input, stream configuration and
  binary video channel commands.
- `src/shell_state.rs` - shared host/prevent-sleep state that drives `KeepAwake`.
- `src/tray.rs` - system tray icon, Russian menu and tray action mapping.
- `build.rs` - resolves the GitHub repository slug compiled into the binary.
- `capabilities/default.json` - capability for window `main` only:
  `core:event:allow-listen` and `core:event:allow-unlisten`.
- `tauri.conf.json` - single `main` window (1280x820, min 960x640, centered,
  resizable), strict CSP, `withGlobalTauri: false`, NSIS bundle, updater
  public key.

All command arguments are mapped from renderer camelCase keys to Rust
snake_case parameters by Tauri's default argument renaming.

## Auto-updates (GitHub Releases)

Updates use `tauri-plugin-updater = "=2.14.1"` with GitHub Releases. The
update endpoint is compiled into the binary and never supplied by the
renderer:

`https://github.com/<owner>/<repository>/releases/latest/download/latest.json`

The repository slug defaults to `MerinHolt/Strandis`. Override it at build
time with `STRANDIS_GITHUB_REPO=owner/repo`; `build.rs` trims the value and
emits `cargo:rerun-if-env-changed=STRANDIS_GITHUB_REPO`. An invalid or empty
slug makes update checks fail with `updateCheckFailed`.

Two app commands are exposed to the renderer (both take no arguments):

- `update_check() -> UpdateInfo` - `{ currentVersion, latestVersion,
  available, notes, publishedAt, repository }`. When no update is available,
  `available` is `false`, `latestVersion` equals `currentVersion`, and
  `notes`/`publishedAt` are `null`.
- `update_install()` - checks again, downloads, verifies the minisign
  signature through the plugin, installs, and restarts the app. On Windows
  the plugin launches the NSIS installer and exits the current process; on
  other targets the command requests an app restart before returning.

Errors use `StrandisError` with codes `updateCheckFailed` (check, network,
manifest/config failures) and `updateInstallFailed` (download, signature,
install failures; also `No update is available.` when nothing is pending).

While downloading, the backend emits `strandis://update-progress` with
`{ downloadedBytes, totalBytes }` (`totalBytes` is `null` when the server
does not send `Content-Length`). Events are throttled to roughly one every
150 ms and a final event is always emitted when the download finishes.

The updater plugin's own IPC commands (`plugin:updater|*`) are not permitted
in any capability, so the webview can only trigger updates through those two
commands and cannot pass URLs or file paths.

## Windows integration

### Autostart

`autostart_get() -> bool` (no arguments) and `autostart_set(enabled: bool) -> bool` are async
commands backed by `crates/strandis-win32::autostart`:

- Enabling writes the per-user registry value
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\Strandis` with the quoted path of
  `std::env::current_exe()`.
- `autostart_get` returns `true` only when the stored `REG_SZ` value matches that quoted current
  executable path (case-insensitive). A missing value, another path or another value type
  yields `false`; reading never writes.
- Disabling removes the value. Registry failures are returned as `StrandisError` with code
  `internal`.

### Prevent sleep

`crates/strandis-win32::KeepAwake` runs on a dedicated worker thread because
`SetThreadExecutionState` applies to the calling thread. Enabling sets
`ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED`; disabling (and dropping the handle)
sets `ES_CONTINUOUS` alone.

`ShellState` enables keep-awake only while the host is running AND `Settings.preventSleep` is
`true`. `preventSleep` defaults to `true`, is persisted in `settings.json`, and a missing field in
legacy JSON defaults to `true`. The state is synced from `host_start`/`host_stop`, `settings_save`,
`hostStatus` events, and the settings load at startup. A failure to start or toggle keep-awake is
logged and leaves the app running.

### Tray icon

Built with Tauri's `tray-icon` feature (`tray-icon 0.27.0`) from the default window icon. The
menu is Russian: open Strandis, stop host, a separator, quit. A left-click on the
icon shows, unminimizes and focuses the main window; stop host calls `core.host_stop()`;
quit exits the app. If the default window icon is missing, the shell logs the problem and runs
without a tray icon.

## Capabilities and CSP

The only capability is `default`, scoped to window `main`, with exactly two
permissions: `core:event:allow-listen` and `core:event:allow-unlisten`. They cover
`listen('strandis://event')` and `listen('strandis://update-progress')` plus the
matching `unlisten` calls. Everything else the renderer does is a custom `invoke`
command or a `Channel`, which need no capability. Neither `core:default` nor
`core:event:default` is granted: there are no updater, fs, shell, http or opener
permissions, and no window, webview, app, menu, tray or path core commands are
available to the webview.

CSP:

```
default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; connect-src 'self' ipc: http://ipc.localhost; object-src 'none'; base-uri 'none'; frame-ancestors 'none'
```

There is no API that accepts filesystem paths or update URLs from the
renderer.

## Command surface

All 31 async Tauri commands exposed to the renderer:

Update: `update_check`, `update_install`.

Host: `host_get_status`, `host_start`, `host_stop`, `host_set_control`,
`host_reset_limiter`, `host_approve`, `host_rotate_password`,
`network_diagnostics`.

Settings and data: `settings_get`, `settings_save`,
`settings_set_permanent_password`, `settings_clear_permanent_password`,
`hosts_list`, `hosts_save`, `hosts_remove`, `hosts_reset_trust`, `history_list`,
`history_clear`.

Client: `client_get_status`, `client_connect`, `client_confirm_trust`,
`client_submit_auth`, `client_cancel_connect`, `client_disconnect`,
`client_send_input`, `client_configure_stream`, `client_subscribe_video`.

Windows integration: `autostart_get`, `autostart_set`.

`client_subscribe_video` takes a `Channel<InvokeResponseBody>`; every frame is
sent as raw bytes `[8-byte LE unix micros][JPEG]`, exactly as `strandis-core`
produces it.

## Verification

```powershell
. .\tools\env.ps1
cargo fmt --all -- --check
cargo clippy -p strandis-desktop --all-targets -- -D warnings
cargo test -p strandis-desktop
powershell -ExecutionPolicy Bypass -File tools\check-invariants.ps1
cargo build -p strandis-desktop
```

`cargo test -p strandis-desktop` runs 20 shell unit tests: update endpoint and error contract
helpers, event bridge classification, tray menu and click mapping, shell keep-awake state,
stream config mapping and raw video channel forwarding.
