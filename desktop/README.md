# Strandis Desktop Renderer

Strandis Desktop is the web renderer for the Strandis LAN-only remote desktop client. It is a
Vue 3 + TypeScript (strict) + Vite + SCSS single-page application that talks to a local Tauri v2
shell exclusively through the IPC contract implemented in `src/api.ts` and `src/apiUpdate.ts`.

This directory contains the renderer only (`desktop/`). The Tauri shell (Rust, `src-tauri/`,
window configuration, capabilities and CSP) is owned by a separate workstream and is not generated
from the renderer.

## Requirements

- Node.js 20+ (verified on Node 24.19.0 / npm 11.17.0).
- Dependencies are limited to `vue` and `@tauri-apps/api` at runtime; dev tooling is Vite,
  `@vitejs/plugin-vue`, TypeScript, `vue-tsc`, Sass and `@types/node`. No UI library, router or
  state-management package is used.

Version pins of note:

- `typescript` is pinned to `~5.9.3`. `vue-tsc@3.4.4` resolves `typescript/lib/tsc`, which the
  TypeScript 7 package no longer exports.
- `sass` is pinned to `^1.109.0` because Vite 8 declares a peer dependency on `sass@^1.70.0`.
- Vite 8 and `@vitejs/plugin-vue` 6 are used with `"type": "module"`.

In the repository workspace, dot-source `tools/env.ps1` first so npm caches and temporary files stay
on the workspace drive, and invoke `npm.cmd`.

## Commands

Run from `desktop/`:

| Command | Purpose |
| --- | --- |
| `npm install --no-fund --no-audit` | Install dependencies; creates `package-lock.json`. |
| `npm run typecheck` | `vue-tsc --noEmit` strict type check of `.ts` and `.vue` files. |
| `npm run dev` | Vite dev server on `http://127.0.0.1:1420` (`strictPort: true`). |
| `npm run build` | `vue-tsc --noEmit && vite build` into `desktop/dist`. |
| `npm run preview` | Serve the production build locally. |

Build output: `dist/index.html` references only external, content-hashed module scripts and
stylesheets (`assetsInlineLimit: 0`, `sourcemap: false`, target `es2022`). There are no inline
scripts, no `eval`/`new Function`, and no `v-html`.

### Recommended CSP for the Tauri shell

The renderer never needs inline scripts, so `script-src` must stay free of `'unsafe-inline'`:

```
default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline';
img-src 'self' data: blob:; connect-src 'self' ipc: http://ipc.localhost;
object-src 'none'; base-uri 'none'; frame-ancestors 'none'
```

`style-src 'unsafe-inline'` is required only for dynamic inline `style` attributes (canvas
aspect-fit sizing, progress widths). The shell capability must grant
`core:event:allow-listen` and `core:event:allow-unlisten` so the renderer can subscribe to
`strandis://event` and `strandis://update-progress` and release both listeners. Nothing else is
needed: every other call is a custom `invoke` command or a `Channel`, which require no capability,
and the renderer uses no other plugin commands and no core window, webview, app, menu, tray or path
commands.

## Structure

```
desktop/
  index.html                 Entry HTML (lang="ru", dark color scheme, module script only)
  package.json               Scripts and pinned dependency set
  tsconfig.json              Strict TS config, `@/*` -> `src/*`
  vite.config.ts             Dev server 127.0.0.1:1420, dist output, `@` alias
  src/
    main.ts                  Creates the Vue app and loads the stylesheets
    App.vue                  App shell: sidebar, core banner, four screens, toast stack
    api.ts                   Exact Tauri IPC contract, error normalization, event listener
    apiUpdate.ts             GitHub auto-update commands and progress listener (re-exported by api.ts)
    store.ts                 Reactive singleton state, bootstrap, event bridge, toasts
    actions.ts               UI-callable actions returning Result<T> / StrandisError | null; settings saves serialized
    invite.ts                Invite URI parser + host input normalization
    keymap.ts                Supported key codes (from protocol/keymap.json), UTF-8 splitting
    input.ts                 Pointer/wheel/text translation helpers
    video.ts                 Video frame parsing and canvas aspect-fit math
    useRemoteInput.ts        Pointer/keyboard/wheel forwarding gated on control permission
    useTextInput.ts          Text-mode composer and modifier-key passthrough
    format.ts                Safety codes, invite building, address choice, validation helpers
    clientErrors.ts          Russian copy for connection error codes
    labels.ts                Russian labels for auth modes, history, phases
    clipboard.ts             Clipboard copy with error return
    icons.ts                 Hand-authored inline SVG icon paths
    styles/                  tokens.scss, base.scss, controls.scss
    components/              Screens and reusable UI components
  dist/                      Production build output (generated)
```

Every source file (`.ts`, `.vue`, `.scss`, `.html`) stays at or below 400 lines.

## Screens

- **Connect (`ConnectScreen`)**: invite URI or manual host/port entry, saved hosts, trust
  confirmation with the safety code, password/approval flow, error presentation, retry/edit.
- **This PC (`ThisPcScreen`)**: start/stop host, invitation and session password, guest
  control toggle, pending approval actions, limiter reset, network diagnostics, recent history.
- **Session (`SessionScreen`)**: live remote canvas with toolbar (stream config, text mode,
  disconnect), or waiting/error cards, or the host-side panel when the local host is running.
- **Settings (`SettingsScreen`)**: host name/port/password mode, permanent password management,
  Windows integration card (`SystemIntegrationCard`: autostart toggle that retries the read on
  error, prevent-sleep toggle, offline/disabled states), saved hosts trust management, history
  management, about card.

All user-facing strings are Russian and live in components or `labels.ts` / `clientErrors.ts`.
Code comments, identifiers and this document are English.

## State and event flow

- `store.ts` owns a single reactive `state` (`activeTab`, `host`, `client`, `settings`,
  `savedHosts`, `history`, `network`, `toasts`, `lastEventSeq`, `connectAttempt`, core/bridge
  status). `actions.ts` imports the store (never the reverse) and wraps every command in
  `Result<T>`.
- Startup (`App.vue` -> `runBootstrap`): register the single event listener, then issue the six
  initial snapshot commands in parallel with `Promise.allSettled`:
  `host_get_status`, `client_get_status`, `settings_get`, `hosts_list`, `history_list`,
  `network_diagnostics`.
- Events arriving before `bootstrapped` are buffered; after bootstrap they are sorted by `seq`,
  deduplicated (`seq <= lastEventSeq` dropped) and applied.
- If all six snapshot commands fail with a core-unavailable error (browser dev mode, shell not
  reachable), `state.coreError` is set and `App.vue` shows the Russian offline banner (local core
  unreachable) with a retry button. The app keeps rendering with empty states; no call is left
  unhandled.
- Toasts are bounded to 5 with per-level auto-dismiss timers (5 s info/success, 7 s warn, 9 s error).
- History is capped at 200 entries in the renderer (`HISTORY_LIMIT`).
- `updateSettings(patch)` merges the patch into `state.settings` and serializes every
  `settings_save` call through a FIFO queue, so rapid toggles (such as prevent sleep) cannot
  race each other.

### Trust and connect rules

- Invite connect parses the URI locally (`src/invite.ts`, mirrors the protocol golden vectors),
  normalizes the host, looks up a trusted saved host by host+port and either reuses its saved pin
  or starts the first-contact flow with `pin: null`.
- Manual connect uses a trusted saved pin when available; an untrusted saved entry is passed with
  `pin: null` and `savedHostId`, which forces explicit trust confirmation.
- `pinMismatch` never auto-trusts: the UI requires `hosts_reset_trust` and then reconnects with
  `pin: null` + `savedHostId` so the operator re-confirms the safety code.
- Client errors thrown by IPC or returned as `phase: 'error'` are normalized to a synthetic
  `ClientStatus`; `state.clientErrorAt` anchors the live lockout countdown for `locked`.

### Video and input

- `RemoteCanvas.vue` subscribes once per active session with a Tauri `Channel` via
  `client_subscribe_video`. Messages are `[8-byte little-endian u64 sendUnixMicros][JPEG bytes]`.
  Frames with a non-increasing timestamp are dropped; a single pump conflates to the latest frame,
  decodes via `createImageBitmap`, and draws at decoded dimensions. The canvas is aspect-fit in the
  stage via `ResizeObserver`; stats (`rxFps`, `dropped`, `received`, `hasFrame`, `width`, `height`)
  are emitted to the toolbar every 400 ms.
- Remounting `RemoteCanvas` (keyed by session id/host/port) unsubscribes the old channel;
  the shell should treat each `client_subscribe_video` call as a new subscription for the current
  connection and drop old ones when the connection ends.
- Input (`useRemoteInput.ts`) is sent only while `phase === 'active'` and `permissions.control === true`.
  Coordinates are normalized to u16 `0..65535`; pointer moves are coalesced with `requestAnimationFrame`;
  wheel deltas are `sign * 120` clamped to `+-1200`; key codes are restricted to the protocol keymap;
  held keys/buttons are released on blur, visibility change, permission loss, tab change and unmount.
- Text mode (`useTextInput.ts`) buffers typed text and sends `text` events on Enter, split into
  chunks of at most 1024 UTF-8 bytes. Ctrl/Alt/Meta combinations bypass the buffer and are sent as
  key down/up events.

## Shell IPC contract

The renderer expects a Tauri v2 shell with serde default (camelCase) field naming. All commands are
plain `invoke` calls. Fields typed `T | null` must be accepted as JSON `null`.

### Error shape

Commands reject with an object (or a JSON string, or a plain string) normalized by
`extractError` into `StrandisError`:

```ts
interface StrandisError {
  code: string;            // default "unknown"
  message: string;         // "message", else string "error", else fallback
  retryAfterMs?: number | null; // accepts retryAfterMs or retry_after_ms
}
```

### Event stream

- One core-event listener: `listen<StrandisEvent>('strandis://event', ...)` — permissions
  `core:event:allow-listen` and `core:event:allow-unlisten` (used when the listener is dropped).
  (Update progress uses a separate `strandis://update-progress` listener in `apiUpdate.ts`, with
  the same two permissions.) `core:default` and `core:event:default` are not granted; custom
  `invoke` commands and `Channel` subscriptions need no capability.
- Envelope:

```ts
interface StrandisEvent<T = unknown> {
  v: 1;
  seq: number;       // strictly increasing; non-increasing seq values are ignored
  ts: number;
  sessionId: string;
  type: 'hostStatus' | 'clientStatus' | 'permissionUpdate' | 'notification' | 'history';
  payload: T;
}
```

Handled payloads:

| `type` | Accepted payload | Effect |
| --- | --- | --- |
| `hostStatus` | `HostStatus` (must contain boolean `running`) | Replaces `state.host`. |
| `clientStatus` | `ClientStatus` (must contain string `phase`) | Replaces `state.client`. |
| `permissionUpdate` | `boolean` or `{ control: boolean }` | Updates `client.permissions.control`. |
| `notification` | `{ level: 'info' \| 'warn' \| 'error', message: string }` | Shows a toast. |
| `history` | `HistoryEntry[]`, `{ entries: HistoryEntry[] }`, or one `HistoryEntry` | Replaces history or prepends/dedupes by `id`, capped at 200. |

Unknown types and envelopes with `v !== 1` are ignored.

### Data shapes

```ts
type AuthMode = 'password' | 'approval';
type PasswordMode = 'session' | 'permanent' | 'approval';
type ClientPhase = 'disconnected' | 'connecting' | 'awaitingTrust' | 'awaitingPassword'
  | 'authenticating' | 'awaitingApproval' | 'active' | 'error';

interface HostStatus {
  running: boolean;
  port: number;
  hostName: string;
  authMode: AuthMode;
  addresses: string[];
  invite: string | null;
  pin: string | null;
  safetyCode: string | null;
  sessionPassword: string | null;
  control: boolean;
  paused: boolean;
  controllerName: string | null;
  sessionId: number | null;
  pendingApproval: { requestId: string; clientName: string; remoteAddress: string } | null;
  limiter: { failures: number; locked: boolean; retryAfterMs: number; persistentError: string | null };
  error: string | null;
}

interface ClientStatus {
  phase: ClientPhase;
  host: string | null;
  port: number | null;
  label: string | null;
  savedHostId: string | null;
  authMode: AuthMode | null;
  pin: string | null;
  safetyCode: string | null;
  destination: string | null;
  trustedPin: boolean;
  permissions: { control: boolean } | null;
  sessionId: number | null;
  stream: { maxWidth: number; maxFps: number; quality: number } | null;
  effective: { width: number; height: number; fps: number; quality: number } | null;
  streamState: 'running' | 'paused' | 'stopped' | 'error' | null;
  streamReason: string | null;
  error: { code: string; message: string; retryAfterMs?: number | null } | null;
  approvalPending: boolean;
}

interface Settings {
  hostName: string;
  port: number;
  passwordMode: PasswordMode;
  permanentPasswordConfigured: boolean;
  preventSleep: boolean; // default true; missing field in legacy JSON means true
}

interface SavedHost {
  id: string;
  label: string;
  host: string;
  port: number;
  pin: string;
  safetyCode: string;
  lastConnectedAt: string | null;
}

interface HistoryEntry {
  id: string;
  timestamp: string;
  direction: 'hosted' | 'controlled';
  peer: string;
  host: string;
  port: number;
  result: 'connected' | 'authFailed' | 'disconnected' | 'error';
  detail: string | null;
}

interface NetworkAdapter {
  name: string;
  description: string;
  ipv4: string[];
  gateways: string[];
  isUp: boolean;
  isTunLike: boolean;
}

interface NetworkDiagnostics {
  adapters: NetworkAdapter[];
  defaultRouteIsTun: boolean;
  warning: string | null;
}

type InputEvent =
  | { event: 'pointerMove'; x: number; y: number }
  | { event: 'pointerButton'; x: number; y: number; button: 'left' | 'right' | 'middle'; pressed: boolean }
  | { event: 'wheel'; x: number; y: number; deltaX: number; deltaY: number }
  | { event: 'key'; code: string; action: 'down' | 'up' }
  | { event: 'text'; text: string };
```

### Commands

The renderer invokes 31 async Tauri commands in total.

Host:

| Command | Arguments | Returns |
| --- | --- | --- |
| `host_get_status` | — | `HostStatus` |
| `host_start` | — | `HostStatus` |
| `host_stop` | — | `HostStatus` |
| `host_set_control` | `{ control: boolean }` | `HostStatus` |
| `host_reset_limiter` | — | `HostStatus` |
| `host_approve` | `{ requestId: string, allow: boolean }` | `HostStatus` |
| `host_rotate_password` | — | `HostStatus` |
| `network_diagnostics` | — | `NetworkDiagnostics` |

Settings:

| Command | Arguments | Returns |
| --- | --- | --- |
| `settings_get` | — | `Settings` |
| `settings_save` | `{ settings: Settings }` | `Settings` |
| `settings_set_permanent_password` | `{ password: string }` | `Settings` |
| `settings_clear_permanent_password` | — | `Settings` |

Windows integration:

| Command | Arguments | Returns |
| --- | --- | --- |
| `autostart_get` | — | `boolean` |
| `autostart_set` | `{ enabled: boolean }` | `boolean` |

- `autostart_set` writes the per-user registry value
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\Strandis` = quoted path of the current
  executable (or removes it when disabled) and returns the resulting state. `autostart_get`
  returns `true` only when the stored value matches the current executable path
  (case-insensitive).
- `preventSleep` in `Settings` is persisted in `settings.json`. The shell keeps the system and
  display awake only while the host is running and `preventSleep` is `true`.

Updates (IPC lives in `apiUpdate.ts`, re-exported by `api.ts`):

| Command | Arguments | Returns |
| --- | --- | --- |
| `update_check` | — | `UpdateInfo` |
| `update_install` | — | `void` |

While `update_install` downloads, the shell emits `strandis://update-progress` with
`{ downloadedBytes: number, totalBytes: number | null }`.

Saved hosts and history:

| Command | Arguments | Returns |
| --- | --- | --- |
| `hosts_list` | — | `SavedHost[]` |
| `hosts_save` | `{ host: SavedHost }` | `SavedHost[]` |
| `hosts_remove` | `{ id: string }` | `SavedHost[]` |
| `hosts_reset_trust` | `{ id: string }` | `SavedHost[]` |
| `history_list` | — | `HistoryEntry[]` |
| `history_clear` | — | `HistoryEntry[]` |

Client:

| Command | Arguments | Returns |
| --- | --- | --- |
| `client_get_status` | — | `ClientStatus` |
| `client_connect` | `{ host: string, port: number, pin: string \| null, savedHostId: string \| null, label: string \| null }` | `ClientStatus` |
| `client_confirm_trust` | `{ accept: boolean, savePin: boolean, label: string \| null, password: string \| null }` | `ClientStatus` |
| `client_submit_auth` | `{ password: string }` | `ClientStatus` |
| `client_cancel_connect` | — | `ClientStatus` |
| `client_disconnect` | — | `ClientStatus` |
| `client_send_input` | `{ events: InputEvent[] }` | `void` |
| `client_configure_stream` | `{ maxWidth: number, maxFps: number, quality: number }` | `void` |
| `client_subscribe_video` | `{ channel: Channel<VideoRaw> }` | `void` |

`VideoRaw` is `ArrayBuffer | ArrayBufferView | number[]`. Channel messages are binary:
`[8-byte little-endian u64 send time in Unix microseconds][JPEG bytes]`. Messages of 8 bytes or
less are ignored.

### Contract assumptions

- `addresses` in `HostStatus` are host literals only (IPv4, IPv6 without brackets, or hostname) —
  no port and no brackets. The invite is built as
  `strandis://<primary-address>:<port>?fp=<pin>`, choosing the first non-loopback IPv4, else the
  first non-loopback address, else the first address. When no address or pin is available the UI
  falls back to `HostStatus.invite`.
- Any `host` value accepted by `client_connect` is a bare host literal (brackets stripped for IPv6).
- `client_connect` and `client_confirm_trust` send optional fields explicitly as `null`; the shell
  should deserialize them as `Option<T>`.
- `client_subscribe_video` receives `{ channel }`; the channel is registered per call and lives for
  the current connection. On session changes the renderer drops the old channel and subscribes
  again.
- `client_send_input` is only called while `phase === 'active'` and `permissions.control === true`;
  the shell should still drop input when control is disabled.
- `history` events may be a full snapshot array, `{ entries: [...] }`, or a single appended entry.
- `permissionUpdate` events may be a plain boolean or `{ control: boolean }`.
- Error codes surfaced in `ClientStatus.error.code` and command rejections (Russian copy exists in
  `clientErrors.ts` for each): `locked` (with `retryAfterMs` / `retry_after_ms`), `invalidCredentials`,
  `approvalDenied`, `busy`, `unsupportedVersion`, `timeout`, `protocolError`, `internalError`,
  `pinMismatch`, plus network/TLS transport codes `connectionRefused`, `networkError`, `network`,
  `connectionReset`, `dnsError`, `tlsError`, `tls`, `certificateError`. Unknown codes fall back to a
  generic message with the raw detail shown.
- When the renderer runs outside Tauri (plain browser), `invoke` throws; the UI catches this and
  shows the offline banner instead of crashing.
