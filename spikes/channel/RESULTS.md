# Strandis Wave 0 Spike — Tauri v2 Channel Binary Frame Streaming

Status: **PASS** — 1600x900 synthetic JPEG frames streamed from an async Rust command over
`tauri::ipc::Channel<InvokeResponseBody>` to a `<canvas>`, measured end-to-end p95 =
**10.903 ms** against the loopback frame→paint budget of **<= 120 ms** (G2 reference).

- Date: 2026-12-25
- Machine: Windows, x86_64, devicePixelRatio 1, window 960x600 (canvas 1600x900 CSS-scaled by `object-fit`-style aspect fit)
- Tauri resolved version: **2.13.1** (`tauri-build` 2.8.1, `tauri-runtime-wry` 2.14.0, `wry` 0.58.2, `tao` 0.38.0, `webview2-com` 0.39.1, `jpeg-encoder` 0.7.1)
- Rust: `rustc 1.98.0`, `cargo 1.98.0`; target dir `P:\Strandis\target\spikes\channel`

## Files

```
spikes/channel/
  RESULTS.md                     this report
  RESULTS.json                   primary run, 240 measured frames @ 20 fps (written by Rust)
  RESULTS-24fps.json             confirmation run @ 24 fps (STRANDIS_SPIKE_FPS=24)
  run-spike.ps1                  build + run wrapper (sets env, timeout, prints logs, runs invariants)
  ui/index.html                  static page, no bundler, no node_modules
  ui/app.js                      channel receive, decode/draw/rAF measurement, reporting
  ui/report.js                   percentile/summary/report shaping (shared definitions with Rust)
  src-tauri/Cargo.toml           standalone workspace ([workspace] empty table)
  src-tauri/build.rs             tauri_build::build()
  src-tauri/tauri.conf.json      productName "Strandis Channel Spike", withGlobalTauri: true, bundle.active: false
  src-tauri/capabilities/default.json   {"permissions": ["core:default"]}
  src-tauri/src/main.rs          commands: clock_now, spike_config, start_stream, report_stats; watchdog
  src-tauri/src/stream.rs        paced encode/send loop on a dedicated std::thread
  src-tauri/src/pattern.rs       synthetic frame generator (LCG base + moving block, clock hand, strip, noise, counter)
  src-tauri/src/report.rs        Rust-side stats, JSON writer, stdout summary
  src-tauri/icons/icon.ico       32x32 generated icon (required by tauri-build on Windows)
```

Every source file is <= 400 lines (largest: `src-tauri/src/main.rs`, 290 lines after formatting).
No forbidden tokens (`unsafe`, `todo!`, `unimplemented!`, `TODO`, `FIXME`).

## Commands and exit codes

All commands ran in Windows PowerShell from `P:\Strandis` unless noted.

| Step | Command | Exit code |
|---|---|---|
| Format | `cargo fmt` (cwd `spikes/channel/src-tauri`) | 0 |
| Format check | `cargo fmt --check` | 0 |
| Build | `. P:\Strandis\tools\env.ps1; $env:CARGO_TARGET_DIR='P:\Strandis\target\spikes\channel'; cargo build --release` (cwd `spikes/channel/src-tauri`) | 0 |
| Lint | `cargo clippy --all-targets -- -D warnings` | 0 |
| Primary run | `powershell -NoProfile -ExecutionPolicy Bypass -File P:\Strandis\spikes\channel\run-spike.ps1` | 0 |
| Confirmation run | `... run-spike.ps1 -Fps 24 -OutFile P:\Strandis\spikes\channel\RESULTS-24fps.json` | 0 |
| Invariants | `powershell -NoProfile -ExecutionPolicy Bypass -File P:\Strandis\tools\check-invariants.ps1` | 0 (26 files scanned, 0 violations) |

The app itself exited with code 0 both runs (status `ok`); the runner reports the app's exit code.
Build notes: first build compiled ~300 crates; the tauri-build step requires `icons/icon.ico` on
Windows (it failed with exit 1 until a 32x32 icon was generated — no other config change was needed).

## What was measured, and how

- Rust (`start_stream(channel, frames, width, height, fps, quality)`) spawns a named thread and
  returns immediately. The thread emits one JSON control message `{type:"start", warmup,
  measuredFrames, intervalMicros, headerBytes, ...}`, then `warmup + frames` binary messages.
- Synthetic pattern at 1600x900 RGB, quality 55 (`jpeg-encoder` 0.7.1), 4:2:0 subsampling:
  each frame differs from the previous one (moving block, rotating clock hand, scrolling checker
  strip, 320x240 noise patch jumping every frame, 16-bit frame counter).
- Pacing: hybrid `thread::sleep` + 1.5 ms spin until the target `start + interval*(i+1)`.
  Send lag was **0.0 ms** for every frame (p50/p95/p99/max all 0.0; late >2 ms: 0) at both 20 and 24 fps.
- Binary chunk layout: `[u64 LE sendUnixMicros][JPEG bytes]`. The JS `onmessage` does only shape
  logging, `DataView.getBigUint64(0, true)` and queueing; a sequential async pump does
  `Blob -> createImageBitmap -> ctx.drawImage -> bitmap.close() -> await requestAnimationFrame`.
- Timestamps: JS uses `Math.round((performance.timeOrigin + performance.now()) * 1000)`.
  `paintUnixMicros` is taken inside the `requestAnimationFrame` callback, i.e. at the frame
  commit boundary for the frame in which the draw was presented (rAF callbacks run before the
  browser paints that frame).
- Per frame (240 measured, 10 warmup excluded):
  - transport = `recv + offset - send`
  - decode+draw = `drawDone - recv` (Blob + createImageBitmap + drawImage + close)
  - rAF wait = `paint - drawDone`
  - JS-only decode+paint = `paint - recv`
  - end-to-end = `paint + offset - send`
- Percentiles: linear interpolation over sorted samples, `position = (n - 1) * q / 100`
  (identical implementation in `report.rs` and `report.js`). Raw per-frame arrays are in
  `RESULTS.json` under `raw.*` (JS) and `rust.raw.*` (Rust).

## Channel binary delivery shape (observed at runtime)

First `onmessage` (control message): plain JS object (`constructor: Object`,
`tag: [object Object]`), keys `epochUnixMicros, fps, headerBytes, height, intervalMicros,
measuredFrames, quality, tauriVersion, type, warmup, width`. Tauri injects JSON payloads as JS
literals, so they arrive parsed, not as strings.

First binary frame: **`ArrayBuffer`** (`constructor: ArrayBuffer`, `instanceof ArrayBuffer === true`,
`ArrayBuffer.isView === false`), `byteLength 140258` for the first warmup frame (= 8-byte header +
140250 JPEG bytes). All 250 binary messages arrived as `ArrayBuffer`; 0 decode errors.

This matches the Tauri 2.13.1 source: raw `InvokeResponseBody::Raw(Vec<u8>)` payloads >= 1024 bytes
are fetched from the Rust side by an injected script calling `plugin:__TAURI_CHANNEL__|fetch`
with a `Tauri-Channel-Id` header, which resolves to an `ArrayBuffer` in JS. (Payloads < 1024 bytes
would have arrived as `Uint8Array.buffer` from an inline eval; our frames are far above that.)

## Clock sync

Method: 7 sequential ping-pong calls to the Rust `clock_now` command (returns UNIX_EPOCH micros).
For each sample, `offset = rustUnixMicros - round((jsBefore + jsAfter) / 2)`; the sample with the
lowest RTT is used.

- Primary run: RTTs 1500, 1100, 1000, 800, 800, 800, 800 µs → best RTT 800 µs, **offset -11 µs**
- Confirmation run: RTTs 1200, 1000, 900, 800, 1000, 1000, 1000 µs → best RTT 800 µs, **offset -1 µs**

The offset is small (well under 1 ms), so the naive uncorrected end-to-end p50 differs from the
corrected value by about 0.01 ms (10.014 vs 10.003 ms). Both are in `RESULTS.json`
(`stats.endToEndMs` vs `stats.naiveEndToEndMs`).

## Primary run — 1600x900, 240 measured frames @ 20 fps, quality 55 (`RESULTS.json`)

Frames: requested measured 240, planned total 250 (10 warmup), **sent 250, received 250,
recorded 240, dropped 0**, decode errors 0, rAF fallbacks 0, max JS queue depth 1.
`sendError`: none. Achieved paint FPS **20.001** (paint span 11949.3 ms); Rust achieved send FPS
20.000 over 12500.095 ms. Inter-arrival p50 50.0 ms (min 49, max 51).

| Metric (ms) | min | p50 | p90 | p95 | p99 | max | mean |
|---|---|---|---|---|---|---|---|
| End-to-end (sync-corrected) | 9.003 | 10.003 | 10.603 | **10.903** | 11.164 | 11.403 | 10.018 |
| Transport (send→JS recv, corrected) | 3.303 | 3.503 | 3.903 | 4.003 | 4.303 | 4.403 | 3.603 |
| Decode+draw (Blob→bitmap→drawImage) | 4.500 | 5.500 | 5.900 | 6.000 | 6.561 | 6.700 | 5.513 |
| rAF wait (draw done→rAF callback) | 0.700 | 0.900 | 1.000 | 1.100 | 1.261 | 1.900 | 0.902 |
| JS-only decode+paint (paint−recv) | 5.400 | 6.400 | 6.800 | **7.000** | 7.400 | 7.700 | 6.415 |
| Naive end-to-end (uncorrected) | 9.014 | 10.014 | 10.614 | 10.914 | 11.175 | 11.414 | 10.029 |

Rust side (240 measured frames):

| Metric (ms) | min | p50 | p90 | p95 | p99 | max | mean |
|---|---|---|---|---|---|---|---|
| Generate (pattern) | 0.537 | 0.574 | 0.654 | 0.694 | 0.769 | 0.918 | 0.591 |
| Encode (JPEG q55) | 11.152 | 11.407 | 12.526 | **13.104** | 14.511 | 16.193 | 11.716 |
| Send lag vs target | 0.000 | 0.000 | 0.000 | 0.000 | 0.000 | 0.000 | 0.000 |

JPEG size: average **153303.7 bytes** (min 144550, max 158856, p50 154168.5). Total payload
including the 8-byte header per frame: 38,293,436 bytes over 250 frames (~30.6 MB/s at 20 fps).
Generate+encode p95 is about 13.8 ms of the 50 ms frame interval, so 1600x900 runs with headroom;
no fallback to 1280x720 was needed.

## Confirmation run — 24 fps (`RESULTS-24fps.json`)

Frames: sent 250/250, received 250, recorded 240, dropped 0, decode errors 0, rAF fallbacks 0.
Achieved paint FPS 23.998 (span 9959 ms); Rust send FPS 24.000 over 10416.622 ms.
Inter-arrival p50 41.7 ms. Clock offset -1 µs (best RTT 800 µs).

| Metric (ms) | p50 | p95 | max |
|---|---|---|---|
| End-to-end (sync-corrected) | 10.144 | **10.960** | 11.813 |
| Decode+paint (JS-only) | 6.500 | 7.000 | 8.300 |
| Decode+draw | 5.600 | 6.000 | 7.200 |
| rAF wait | 0.900 | 1.100 | 1.900 |
| Transport | 3.613 | 4.193 | 5.149 |
| Rust encode | 11.464 | 13.064 | 17.163 |

JPEG average is identical (the pattern is deterministic in frame index and independent of fps).

## Verdict

**PASS** against the loopback frame→paint criterion p95 <= 120 ms:
end-to-end p95 = 10.9 ms at 20 fps and 11.0 ms at 24 fps, roughly 11x under the budget.
JS-side decode+paint alone is 7.0 ms p95. With the Rust encode p95 at ~13.1 ms and 50 ms frame
budget, there is comfortable headroom at 1600x900 / quality 55 for 20-24 fps.

## Caveats and limitations

- **Not the production path.** The production protocol will not use `jpeg-encoder` on every
  frame or the `Channel::send` eval-per-frame path for large payloads. This spike measures the
  mechanism, not final pipeline cost.
- **Channel large-payload delivery uses `webview.eval` per message** (Tauri 2.13.1 source:
  payloads >= 1024 bytes inject a script that calls `plugin:__TAURI_CHANNEL__|fetch`). It cost
  ~3.5 ms transport p50 and ~1 ms receive jitter at this size. This is per-frame script text of
  ~190 KB (base64-ish/binary string), i.e. the mechanism copies the payload through a JS eval
  rather than a zero-copy path. At 2x or 4x the bitrate this overhead should be re-measured.
- **CSP is `null`** in `tauri.conf.json` for the spike (Tauri default warns about it in dev);
  production must set a strict CSP.
- **Capabilities**: only `core:default`; custom app commands are allowed because the app has no
  app-level ACL manifest. `plugin:__TAURI_CHANNEL__|fetch` is exempt from ACL. No fs/shell/http
  permissions were granted.
- **`performance.now()` resolution** in Chromium is clamped (typically 100 µs without
  cross-origin isolation), so sub-0.1 ms differences in JS timestamps are quantised; percentiles
  are still sound at the ~1 ms level.
- **Timer granularity**: Rust pacing uses sleep + 1.5 ms spin (burns a little CPU on the stream
  thread for the last 1.5 ms of each interval); send lag measured 0.0 ms, so it did not affect
  results, but a production streamer should prefer timer coalescing or vsync-driven pacing.
- **Clock sync precision**: lowest-RTT (800 µs) NTP-style midpoint; asymmetric IPC latency would
  bias the offset. Observed bias check: corrected and naive p50 differ by < 0.02 ms, so the
  offset is below measurement noise here.
- **rAF paint timestamp**: measured at the start of the rAF callback that follows `drawImage`,
  which is the commit point for that display frame. If the compositor (WebView2) defers
  presentation to a later vsync under load, actual pixels appear up to one refresh (~16.7 ms at
  60 Hz) after the timestamp. Even adding a full 16.7 ms worst-case slip, p95 stays at ~27.6 ms,
  well under 120 ms.
- **Scope**: one machine, one WebView2 version, one run per fps, warm window, 960x600 logical
  window with the 1600x900 canvas scaled down by CSS. No GPU contention, no background load, no
  long soak. The pattern is deterministic (LCG), so JPEG sizes are reproducible.
- **Windows-only**: the crate has not been built for macOS/Linux webviews (WKWebView / WebKitGTK),
  where `createImageBitmap(Blob)` and channel delivery behaviour should be re-verified.
- **Control message arrives as a parsed object**, not a JSON string; `app.js` accepts both
  defensively. `report_stats` receives the JS report as a JSON string and parses it on the
  Rust side (IPC input validation).
- **Input validation**: `start_stream` validates width/height (64..3840 x 64..2160, even),
  fps (1..60), frames (1..10000), quality (1..100), and rejects a second start.
- **Watchdog**: if the UI never calls `report_stats`, the app writes a `timeout` report and exits
  with code 2 after 90 s. On error status it exits with code 1. Not triggered in these runs.
- **Icon**: `icons/icon.ico` was generated by the spike author (32x32) because
  `tauri-build` requires `icons/icon.ico` on Windows when compiling the Windows resource;
  replace with real branding in the app crate.

## Integration notes for the real app

1. Copy the channel shape as-is: `Channel<InvokeResponseBody>` in the command signature, pass
   `new Channel()` in `invoke('start_stream', { channel, ... })`, handle `ArrayBuffer` in
   `onmessage`. Keep the `onmessage` handler minimal and hand off to a queue/pump, as here.
2. Frame header: an 8-byte little-endian `u64` unix-micros timestamp is enough to measure
   true end-to-end latency without making the transport a data-channel concern; real frames can
   carry an index/sequence instead and timestamp on arrival for transport stats.
3. At ~150 KB per frame the eval-based large-payload path is fine for 20-24 fps; if frame sizes
   grow (quality 80+ or higher resolution), measure transport p95 again or split frames into
   multiple smaller sends / use a custom URI scheme for the bulk bytes.
4. `clock_now` plus lowest-RTT midpoint offset is adequate; keep the sync step before streaming
   and re-sync if the stream runs for hours (Windows wall clock can be stepped by NTP).
5. Do not use `app.withGlobalTauri` in production; it was for the bundler-free spike. A bundled
   frontend imports `Channel` and `invoke` from `@tauri-apps/api/core`.
6. Keep `report_stats` accepting a JSON string and validating + merging Rust-side stats on the
   privileged side, as the spike does; the renderer never receives filesystem or shell access.
7. The spike left the console subsystem on (`main.rs` has no `windows_subsystem = "windows"`) so
   stdout is visible while running from PowerShell; the production app should hide the console.
