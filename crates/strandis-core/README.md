# strandis-core

Runtime core for Strandis: host hosting, client controller, persistence,
event fan-out and connection history. The crate is runtime-agnostic and exposes
a single `Core` facade whose async methods mirror the desktop IPC contract
(`desktop/src/api.ts`) with serde `camelCase` payloads.

## Highlights

- Host: TCP + TLS 1.3/1.2 (rustls with the ring provider), self-signed ECDSA
  P-256 identity pinned by leaf SHA-256, ALPN `strandis/1`, session passwords,
  Argon2id permanent credentials, manual approval prompts, authentication
  limiter and single-controller ownership.
- Client: pinned-first-trust handshake, password/approval authentication,
  stream configuration, coalesced input forwarding, `VIDEO_CHUNK` reassembly
  and delivery of `[8-byte LE unix micros][JPEG]` messages to an injected sink.
- Persistence: atomic JSON files under `data_dir` for settings, saved hosts,
  history, credential hash and limiter; corrupt files fail closed or are
  quarantined as `<name>.corrupt`.
- Events: `broadcast` channel of `v1` envelopes (`seq`, `ts`, `sessionId`,
  `type`, `payload`) for `hostStatus`, `clientStatus`, `history` and
  `permissionUpdate`.

## Public API

`Core::new(paths, config)`, `Core::new_with(paths, config)`,
`Core::with_default_paths(config)`, `Core::subscribe_events()`,
`Core::shutdown()`.

Host commands: `host_get_status`, `host_start`, `host_stop`,
`host_set_control`, `host_reset_limiter`, `host_approve`,
`host_rotate_password`.

Data commands: `network_diagnostics`, `settings_get`, `settings_save`,
`settings_set_permanent_password`, `settings_clear_permanent_password`,
`hosts_list`, `hosts_save`, `hosts_remove`, `hosts_reset_trust`,
`history_list`, `history_clear`.

Client commands: `client_get_status`, `client_connect`,
`client_confirm_trust`, `client_submit_auth`, `client_cancel_connect`,
`client_disconnect`, `client_send_input`, `client_configure_stream`,
`client_subscribe_video`.

All fallible methods return `Result<T, StrandisError>` where `StrandisError`
carries a stable `code` (`invalidInput`, `invalidState`, `internalError`,
`pinMismatch`, `connectionRefused`, `timeout`, `protocolError`, ...) and an
optional `retryAfterMs`.

## Platform seams

`CoreConfig` allows production Windows implementations to be replaced in
tests: `Timings`, `InputSink`, `FrameSourceFactory` (`None` disables video
capture), `RectProvider` and an optional address provider for network
diagnostics. `CorePaths` selects separate `data_dir` and `identity_dir`
directories.

## Layout

| Module | Responsibility |
| --- | --- |
| `lib.rs` | Crate root, re-exports and `Core` constructors |
| `core_host.rs`, `core_data.rs` | Public host and data/persistence commands |
| `client_controller.rs` | Public client commands and connect orchestration |
| `client_run.rs`, `client_session.rs`, `client_commands.rs` | Client frame loop and protocol handling |
| `client_handshake.rs`, `client_target.rs`, `client_input.rs`, `client_video.rs` | TLS setup, target resolution, input and video |
| `host_listener.rs`, `host_auth.rs`, `host_session.rs` | Accept loop, pre-auth and active session |
| `host_stream.rs`, `host_video.rs`, `host_writer.rs`, `host_input.rs` | Stream control, capture worker, writer and input worker |
| `tls.rs`, `identity.rs` | Rustls configuration, pinning and host identity |
| `credentials.rs`, `limiter.rs`, `settings.rs`, `hosts_store.rs`, `history.rs`, `storage.rs` | Persistence and security helpers |
| `frames.rs`, `network.rs`, `paths.rs`, `platform.rs`, `state.rs`, `events.rs`, `types.rs`, `wire.rs`, `util.rs`, `error.rs` | Protocol framing, diagnostics and shared types |

## Tests and checks

Integration tests live under `tests/` and use loopback sockets, ephemeral
ports and injected input/frame/rect seams; temporary data stays under the
approved temp directory.

```powershell
. .\tools\env.ps1
cargo fmt -p strandis-core -- --check
cargo clippy -p strandis-core --all-targets -- -D warnings
cargo test -p strandis-core
powershell -NoProfile -ExecutionPolicy Bypass -File tools\check-invariants.ps1
cargo tree -p strandis-core | Select-String 'aws-lc'
```

The crate compiles without `unsafe`, keeps every source file at or below 400
lines, and deliberately avoids `aws-lc` (rustls uses the `ring` provider).
