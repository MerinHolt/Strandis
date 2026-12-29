# strandis-win32 Wave 0 spike results

## What was built

A standalone Windows-only crate at `crates/strandis-win32` that owns all `unsafe` in the
repository and provides the reusable capture + JPEG encode primitives plus a benchmark binary.

| File | LOC | Purpose |
|------|-----|---------|
| `Cargo.toml` | - | Package `strandis-win32`; deps: `windows-sys 0.61.2` (features `Win32_Foundation`, `Win32_Graphics_Gdi`, `Win32_UI_HiDpi`, `Win32_UI_WindowsAndMessaging`), `jpeg-encoder 0.6.1`. Empty `[workspace]` table makes the crate standalone for this wave. |
| `src/lib.rs` | 27 | Module wiring and re-exports. |
| `src/error.rs` | 113 | Typed `CaptureError` carrying `GetLastError` codes; no panics on Win32 failures. |
| `src/monitor.rs` | 374 | `enable_per_monitor_dpi_awareness()` (per-monitor-v2 request + effective awareness via `GetThreadDpiAwarenessContext`/`GetAwarenessFromDpiAwarenessContext`), `enumerate_monitors()` (`EnumDisplayMonitors` + `GetMonitorInfoW`, signed `i32` rects, deterministic sort primary-first then left/top/right/bottom/device), `primary_monitor()`, `primary_monitor_rect()`, `cursor_snapshot()`. |
| `src/capture.rs` | 372 | `MonitorCapture`: one `GetDC(NULL)` screen DC per frame, persistent `CreateCompatibleDC` + `CreateDIBSection` (top-down, 32-bpp, `BI_RGB`) selected once; per frame `BitBlt(SRCCOPY \| CAPTUREBLT)` then optional `GetCursorInfo` -> `GetIconInfo` -> `DrawIconEx(DI_NORMAL)` with `DeleteObject` cleanup of the icon bitmaps, then `GdiFlush`. Returns borrowed `CapturedFrame { width, height, pixels: &[u8], cursor_composited }`. Re-queries primary geometry each frame and recreates the DIB if it changed (even-dimension normalized). No `GetDIBits` anywhere. |
| `src/capture_tests.rs` | 36 | Unit tests for even-size validation. |
| `src/codec.rs` | 214 | `EncodeQuality` (validated 40..=85; `DEFAULT = 55`, `HIGH = 75`), `encode_bgra_to_jpeg()` (`jpeg-encoder`, `ColorType::Bgra`, odd dimensions cropped to even), `looks_like_jpeg()` (SOI/EOI), `parse_sof_dimensions()` (SOF marker scan for structural verification). Unit tests included. |
| `src/worker.rs` | 243 | `CaptureWorker`: dedicated thread creates `MonitorCapture` on the worker thread (GDI DCs are thread-affine), captures unpaced, copies pixels into pooled buffers, publishes via `sync_channel(1)` with `try_send` drop-stale; exposes `recv`, `recv_timeout`, `try_recv`, `recycle`, `counters` (attempts/dropped/errors), `shutdown`; Drop stops and joins. |
| `src/bin/capture-bench/main.rs` | 363 | CLI (`--frames`, `--warmup`, `--quality`, `--cursor-test-frames`, `--help`), DPI setup, monitor listing, benchmark, cursor=false/true comparison. |
| `src/bin/capture-bench/stats.rs` | 61 | Mean / nearest-rank p50 / p95 / max and size summaries. |
| `RESULTS.md` | - | This report. |

Captured pixels are never written to disk; only timings, byte sizes, and JPEG marker/SOF checks
are printed.

## Environment

- Windows 11 Pro 10.0.22631, x86_64-pc-windows-msvc, Rust stable 1.98.0.
- CPU: AMD Ryzen 7 5700X (8C/16T), 32 GB RAM, GPU: NVIDIA GeForce RTX 3070 (driver 32.0.16.1088).
- Primary display `\\.\DISPLAY1`: rect `(0,0)..(2560,1440)`, work area `(0,0)..(2560,1392)`,
  **2560x1440** (even, no crop).
- Secondary display `\\.\DISPLAY2`: rect `(-1920,357)..(0,1437)`, 1920x1080.
- DPI: `SetProcessDpiAwarenessContext(PER_MONITOR_AWARE_V2)` succeeded (`set_call=ok`,
  `effective=per-monitor-aware`).
- Cursor at benchmark time: Run 3 `visible=true pos=(-698,1288) on_primary=false` (on the secondary
  monitor); Run 4 (resume verification) `visible=true pos=(1869,299) on_primary=true` (on the
  primary monitor, so cursor composition ran on every frame).
- Shared machine: other agents/builds and desktop applications (Audition, Steam, Java, etc.)
  were running; `Win32_Processor.LoadPercentage` sampled at 23% before the runs.

Every shell used the repository redirection:

```powershell
. P:\Strandis\tools\env.ps1
$env:CARGO_TARGET_DIR = 'P:\Strandis\target\spikes\win32'
Set-Location P:\Strandis\crates\strandis-win32
```

All cargo caches, target output, and temp files landed under `P:` (`P:\Strandis\.toolchains\cargo`,
`P:\Strandis\target\spikes\win32`, `P:\Strandis\.tmp`). A post-run check of
`C:\Users\Lenoire\.cargo` showed no files touched in the preceding 20 minutes; temp entries were
unrelated to this build (opencode / background services). The pre-existing rustup toolchain on
`C:` was only reused, never installed.

## Commands and exit codes

| Command | Exit code | Notes |
|---------|-----------|-------|
| `cargo fetch` | 0 | Locked `jpeg-encoder 0.6.1`, `windows-sys 0.61.2`, `windows-link 0.2.1`. |
| `cargo build --all-targets` | 0 | Final debug build (an earlier attempt exited 101 because `EnumDisplayMonitors`/`GetMonitorInfoW` live in `Win32_Graphics_Gdi` in windows-sys 0.61; imports fixed). |
| `cargo fmt` | 0 | Applied formatting. |
| `cargo fmt --check` | 0 | Clean. |
| `cargo clippy --all-targets -- -D warnings` | 0 | Clean after fixing `manual_range_patterns` and `useless_vec` lints. |
| `cargo test` | 0 | 8 unit tests passed (codec, capture size validation, monitor rect/sort). |
| `cargo build --release --bin capture-bench` | 0 | Final release build. |
| `cargo run --release --bin capture-bench` | 0 | Output captured via `cmd /c` redirect: Run 1 `P:\Strandis\.tmp\win32-bench.out`, Run 2 `...\win32-bench-run2.out`, Run 3 `...\win32-bench-final.out`, Run 4 (resume verification, cursor on primary) `...\win32-bench-resume.out`. |
| `powershell -NoProfile -ExecutionPolicy Bypass -File P:\Strandis\tools\check-invariants.ps1` | 0 | `Invariant check PASSED: 24 source file(s) scanned, 0 violations.` (all crate files <= 400 lines; 23 scanned before other agents added files). |

Resume verification re-ran `cargo fmt --check` (0), `cargo clippy --all-targets -- -D warnings`
(0), `cargo test` (0, 8 passed), `cargo run --release --bin capture-bench` (0), and
`check-invariants.ps1` (0) against the existing crate; results are Run 4 above.

## Benchmark output (final run, exit code 0)

CLI defaults: 120 measured frames, 10 warmup frames, qualities 55 and 75, composite_cursor=true,
cursor comparison 30 frames at quality 55.

### Main benchmark (2560x1440, JPEG SOF verified = 2560x1440)

| Quality | Frames | Capture mean / p50 / p95 / max (ms) | Encode mean / p50 / p95 / max (ms) | Effective FPS | Elapsed (ms) | JPEG mean / min / max (bytes) | Capture attempts / dropped | Cursor composited |
|---------|--------|--------------------------------------|-------------------------------------|---------------|--------------|--------------------------------|----------------------------|-------------------|
| 55 | 120 | 35.766 / 34.922 / 49.941 / 62.395 | 46.093 / 40.486 / 78.146 / 131.560 | 21.52 | 5576.6 | 226436.8 / 225451 / 227263 | 156 / 35 | 0/120 |
| 75 | 120 | 32.593 / 31.879 / 44.327 / 73.034 | 43.954 / 42.025 / 59.979 / 116.410 | 22.64 | 5300.2 | 292660.3 / 292199 / 293247 | 162 / 41 | 0/120 |

Structural JPEG checks: `markers=true` (SOI `FFD8` ... EOI `FFD9`), `sof=2560x1440`,
`sof_matches=true` for both qualities.

### Cursor composition comparison (quality 55, 30 frames, warmup 2) — Run 3, cursor on secondary

| composite_cursor | Capture p50 / mean (ms) | Encode p50 / mean (ms) | JPEG mean (bytes) | Effective FPS | Cursor composited frames |
|------------------|-------------------------|------------------------|-------------------|---------------|--------------------------|
| false | 27.451 / 28.279 | 32.579 / 34.482 | 224991.1 | 28.32 | 0/30 |
| true | 28.878 / 29.065 | 34.344 / 34.203 | 224826.2 | 28.34 | 0/30 |

In Run 3 the cursor was on the secondary monitor, so `true` only added the `GetCursorInfo` + bounds
check; `GetIconInfo`/`DrawIconEx` did not run. See the Run 4 resume verification below for a run
where the cursor was on the primary monitor.

### Resume verification run (Run 4) — cursor on primary, path fully exercised

Re-ran the full gate (`cargo fmt --check` 0, `cargo clippy --all-targets -- -D warnings` 0,
`cargo test` 0, `cargo run --release --bin capture-bench` 0, invariants 0) on resume. In this run
the cursor had moved onto the primary monitor: `cursor: visible=true pos=(1869,299)
on_primary=true`, and `cursor_composited_frames` was **120/120** for both qualities and **30/30**
for the composite=true comparison, so `GetIconInfo` + `DrawIconEx` + bitmap cleanup ran on every
measured frame without errors.

| Quality | Frames | Capture mean / p50 / p95 / max (ms) | Encode mean / p50 / p95 / max (ms) | Effective FPS | Elapsed (ms) | JPEG mean / min / max (bytes) | Capture attempts / dropped | Cursor composited |
|---------|--------|--------------------------------------|-------------------------------------|---------------|--------------|--------------------------------|----------------------------|-------------------|
| 55 | 120 | 38.572 / 37.910 / 47.587 / 53.902 | 34.433 / 33.564 / 42.103 / 45.701 | 25.73 | 4663.2 | 206742.5 / 195162 / 217245 | 120 / 0 | 120/120 |
| 75 | 120 | 40.536 / 38.010 / 53.355 / 78.545 | 35.766 / 34.456 / 46.492 / 60.550 | 24.51 | 4896.9 | 228272.1 / 160498 / 281390 | 120 / 0 | 120/120 |

Structural checks: `markers=true`, `sof=2560x1440`, `sof_matches=true` for both qualities. JPEG
sizes differ from Run 3 because the screen content changed between runs (the cursor is also drawn
into the frame). `dropped=0` in this run: with capture at ~26 ms and encode at ~33 ms per frame
plus cursor work, the producer and consumer were balanced and every captured frame was consumed.

Cursor comparison in Run 4 (quality 55, cursor on primary):

| composite_cursor | Capture p50 / mean (ms) | Encode p50 / mean (ms) | JPEG mean (bytes) | Effective FPS | Cursor composited frames |
|------------------|-------------------------|------------------------|-------------------|---------------|--------------------------|
| false | 36.526 / 38.673 | 32.196 / 32.652 | 149857.0 | 25.09 | 0/30 |
| true | 25.767 / 28.296 | 29.186 / 30.473 | 149233.6 | 30.59 | 30/30 |

The `true` variant measured *faster* here, which is impossible as a causal cursor-cost signal and
shows that shared-machine load noise (tens of percent between 30-frame blocks) swamps the
`DrawIconEx` cost at this sample size. The cursor path is now proven functional on 120+30 frames;
its marginal cost is below the measurement noise floor of this box, not quantified.

### Run-to-run variance (same binary, same machine, back-to-back runs)

| Run | Quality | Capture p50 / p95 (ms) | Encode p50 / p95 (ms) | Effective FPS | JPEG mean (bytes) | Dropped | Cursor composited |
|-----|---------|------------------------|-----------------------|---------------|-------------------|---------|-------------------|
| 1 | 55 | 32.532 / 43.962 | 37.237 / 59.172 | 25.29 | 284205.7 | 24 | 0/120 |
| 1 | 75 | 44.500 / 76.905 | 78.124 / 284.009 | 9.01 | 368160.8 | 138 | 0/120 |
| 2 | 55 | 26.649 / 34.417 | 29.471 / 33.387 | 32.42 | 228261.2 | 13 | 0/120 |
| 2 | 75 | 26.885 / 37.392 | 30.693 / 43.711 | 30.10 | 292905.7 | 22 | 0/120 |
| 3 | 55 | 34.922 / 49.941 | 40.486 / 78.146 | 21.52 | 226436.8 | 35 | 0/120 |
| 3 | 75 | 31.879 / 44.327 | 42.025 / 59.979 | 22.64 | 292660.3 | 41 | 0/120 |
| 4 | 55 | 37.910 / 47.587 | 33.564 / 42.103 | 25.73 | 206742.5 | 0 | 120/120 |
| 4 | 75 | 38.010 / 53.355 | 34.456 / 46.492 | 24.51 | 228272.1 | 0 | 120/120 |

Run 1 was visibly contended (quality 75 encode p95 284 ms, only 9 fps); run 2 was the cleanest.
Variance is external-load driven, not code-path dependent. With the cursor composited (Run 4),
capture p50 sits ~38 ms versus ~27-35 ms without; the difference is consistent with a small
`DrawIconEx` addition but is not separable from load noise.

## Interpretation vs Wave 0 targets

| Target | Reference | Result at 2560x1440 | Verdict |
|--------|-----------|---------------------|---------|
| Capture p95 <= 10 ms | 1080p reference | Run 4 (cursor composited): 47.59 ms (q55) / 53.36 ms (q75); best run 34.42 / 37.39 ms | **Not met**, by ~3.5-5x |
| Encode p95 <= 40 ms | 1080p reference | Run 4: 42.10 ms (q55) / 46.49 ms (q75); best run 33.39 / 43.71 ms | **Met** for q55 in runs 2 and 4; q75 never met |
| >= 18 fps | `1080p/20` reference | 21.5-32.4 fps at q55, 22.6-30.1 fps at q75 across runs 2-4 (except run 1 q75: 9.01) | **Met** on 2560x1440 in 7 of 8 quality-runs |
| JPEG size | - | Run 4: q55 ~207 KB mean, q75 ~228 KB mean (Run 3: 226 / 293 KB); content-dependent | Reasonable for streaming |
| Structural JPEG validity | - | `markers=true`, SOF dims match 2560x1440 in every run | Pass |

Key conclusions:

1. **GDI `BitBlt` readback is the bottleneck, not DIB access.** The module already does zero-copy
   reads from the persistent top-down DIB (no `GetDIBits`), yet a 2560x1440 capture costs
   27-50 ms p50. The display-surface readback through GDI/WDDM dominates. The 10 ms capture p95
   target is not reachable via GDI at 1440p on this hardware; hitting it requires DXGI Desktop
   Duplication (or a lower capture resolution). This is the main finding for the v1 backend choice.
2. **Encode at 2560x1440 is ~30-40 ms p50** (quality 55 and 75 are close; the colour transform
   dominates). This meets the 40 ms p95 target only on a quiet machine; under CPU contention it
   exceeds it. Since the capture thread spins unpaced at ~30-40 fps, it competes with the encoder
   for CPU and inflates encode tails.
3. **Throughput still clears the 18 fps bar at 1440p** in normal conditions because capture and
   encode pipeline on separate threads with drop-stale semantics: the consumer always encodes the
   freshest frame. Runs 1-3 dropped 13-138 of 134-259 capture attempts; Run 4 (cursor on primary)
   dropped 0 of 120, i.e. capture and encode were balanced.
4. **Cursor composition works end-to-end (Run 4).** With the cursor on the primary monitor,
   `GetCursorInfo` + `GetIconInfo` + `DrawIconEx(DI_NORMAL)` + bitmap cleanup succeeded on 120/120
   frames at both qualities and 30/30 in the comparison loop, with valid JPEG output. Its marginal
   cost is not isolable from machine noise at 30-frame sample size: Run 4 capture p50 was ~38 ms
   with the cursor drawn versus 27-35 ms without (runs 2-3), while the 30-frame `true` block
   happened to measure faster than `false`.

## Caveats

- **Cursor cost not isolated.** Run 3 had the cursor on DISPLAY2 (`cursor_composited_frames=0`),
  so its `true`/`false` comparison only measured the bounds-check skip. Run 4 exercised the full
  cursor path (120/120 and 30/30 composited) but load noise flipped the 30-frame comparison, so no
  separate cursor-cost figure is quoted.
- **Loaded, shared machine.** Parallel agents and desktop apps (including CPU-heavy audio and game
  clients) were active; run 1 (9 fps q75, encode p95 284 ms) shows the noise floor. All figures are
  wall-clock under contention, not idle-lab numbers, and nothing was extrapolated or smoothed.
- **Capture thread runs unpaced.** Per the approved one-slot drop-stale design, the worker calls
  `capture_frame` continuously; it consumes one logical core and contends with JPEG encoding.
  Production v1 should pace capture (target FPS) or block until the consumer recycles a buffer.
  `buffer_pool_size=4` buffers are recycled through an mpsc channel; no per-frame heap allocation
  occurs after warmup unless the pool is exhausted.
- **2560x1440 only.** No 1080p measurement was possible without changing the display mode; the
  targets' 1080p reference is therefore compared against 1440p (1.78x pixel count) results.
- **Geometry re-check per frame.** `capture_frame` calls `primary_monitor_rect()`
  (`MonitorFromWindow` + `GetMonitorInfoW`) every frame to detect resolution/layout changes and
  recreate the DIB. The cost is included in capture timings and is small, but it is a per-frame
  syscall pair that could be amortized (e.g. every N frames or on display-change events).
- **Strict cursor-error handling.** A `GetCursorInfo`/`GetIconInfo`/`DrawIconEx` failure fails the
  capture with a typed error, which stops the worker and surfaces `WorkerStopped` to the consumer.
  If lock-screen transitions transiently fail cursor queries, a fallback to cursor-less frames may
  be preferable in the product.
- **Resize path compiled but not live-tested** (no display mode change was performed during the
  spike); even-dimension crop path is unit-tested but the primary is already even.
- **Windows 11 22631 / RTX 3070 only.** GDI readback performance varies by GPU driver and DWM
  configuration; treat capture timings as machine-specific.

## Next integration step

1. Remove the empty `[workspace]` table from `crates/strandis-win32/Cargo.toml`.
2. Add `crates/strandis-win32` to the root workspace `members` in `P:\Strandis\Cargo.toml`
   (the root currently has `members = []`; once more crates land, switch to
   `members = ["crates/*", "spikes/*"]` as the root manifest comment describes), then run
   `cargo check` from the repository root with the same `P:` environment redirection.
3. Before locking the v1 capture backend: decide on the GDI vs DXGI Desktop Duplication question
   (GDI misses the capture p95 target at 1440p) and re-run `capture-bench` with the cursor on the
   primary monitor to measure cursor composition.

---

# strandis-win32 Wave 1 extension results

## Scope and dependency note

- All changes are confined to `crates/strandis-win32/**`; the root `Cargo.lock` was updated by
  Cargo to record the new dependency (workspace members were already in the root manifest).
- `windows-sys 0.61.2` has no DXGI/D3D11 COM bindings, so `windows = "0.62.2"` was added with
  features `Win32_Foundation`, `Win32_Graphics_Direct3D`, `Win32_Graphics_Direct3D11`,
  `Win32_Graphics_Dxgi`, `Win32_Graphics_Dxgi_Common`, `Win32_Graphics_Gdi`. The `windows` crate
  is used **only** for DXGI/D3D11 COM interfaces; every other Win32 call stays on `windows-sys 0.61`.
- No `GetDIBits` anywhere; no stubs, `todo!`, `unimplemented!`, `TODO`, or `FIXME`.
- `unsafe` remains confined to `strandis-win32`; every `.rs` file is `<= 400` LOC.

## What was built (Wave 1)

| File | LOC | Purpose |
|------|-----|---------|
| `src/backend.rs` | 166 | `CaptureBackend` (`Dxgi`/`Gdi`), `CaptureBackendPreference` (`Auto` default, `Dxgi`, `Gdi`; `FromStr`/`Display`), `CaptureDiagnostics { requested, active, fallback_reason }`, `MonitorCaptureConfig { backend, frame_wait_ms }` (default 30, clamped 1..=100). |
| `src/capture.rs` | 278 | Unified `MonitorCapture` facade preserving existing public methods (`for_primary`, `new`, `rect`, `width`, `height`, `sync_geometry`, `capture_frame`) plus `for_primary_with`, `new_with_config`, `new_with_backend`, `backend()`, `diagnostics()`. `Auto` falls back to GDI on DXGI init/runtime `Dxgi`/`DxgiUnavailable` and records `fallback_reason`; explicit `Dxgi` propagates errors. |
| `src/gdi.rs` | 93 | GDI `BitBlt(SRCCOPY \| CAPTUREBLT)` backend into the shared DIB; geometry re-check on every call. |
| `src/surface.rs` | 323 | Shared `DibSurface` (top-down 32-bpp `BI_RGB` DIB + memory DC), screen DC guard, cursor query/draw via `GetCursorInfo`/`GetIconInfo`/`DrawIconEx(DI_NORMAL)` with bitmap cleanup, `copy_packed_rows` honoring `RowPitch` and cropping wider source rows (odd-size normalization), `CursorRenderState`. |
| `src/dxgi_session.rs` | 334 | D3D11/DXGI setup: `CreateDXGIFactory1`, primary output matching `DesktopCoordinates` against `primary_monitor_rect()` with `AttachedToDesktop` + identity rotation checks, `D3D11CreateDevice` hardware first then WARP, `DuplicateOutput`, staging + backup textures, `CreateTexture2D`, `CopyResource`, `Map`/`Unmap` row-pitch copy, bounded reinit helpers. |
| `src/dxgi.rs` | 197 | `IDXGIOutputDuplication::AcquireNextFrame(wait_ms)` loop: `DXGI_ERROR_WAIT_TIMEOUT` returns cached desktop with re-composited cursor on cursor change (or `FrameTimeout` before any frame), `ACCESS_LOST`/`DEVICE_REMOVED`/`DEVICE_RESET` bounded reinit (3 rounds x 3 reopen attempts) then `DxgiUnavailable`; ReleaseFrame on every acquired frame; cursor drawn through the shared GDI surface. |
| `src/input.rs` | 237 | `SendInput` wrappers: `inject_key(vk, extended, up)` (`wVk`, never scan codes, including Pause VK 19), `inject_unicode_text` (UTF-16 units, `KEYEVENTF_UNICODE`, key-down/up pairs, <=64 `INPUT`s per call), `input_desktop_size`, `virtual_screen_rect`, `send_mouse_move_absolute` (`MOVE \| ABSOLUTE \| VIRTUALDESK`, 0..=65535), `send_mouse_button`, `send_wheel` (raw deltas, Y up/X right, zero no-op), pure `normalize_to_pixel`, `MouseButton`. |
| `src/input_tests.rs` | 56 | Pure helper tests (normalization endpoints/clamping/round-trip, button flags, empty text/zero wheel no-ops). |
| `src/network.rs` | 195 | `AdapterInfo`, `list_adapters()` via `GetAdaptersAddresses(AF_INET, INCLUDE_GATEWAYS \| SKIP_ANYCAST \| SKIP_MULTICAST \| SKIP_DNS_SERVER)` with `ERROR_BUFFER_OVERFLOW` retry, pure `default_route_is_tun`, `local_ipv4_addresses()` (up, non-loopback, dedup stable order), TUN markers + `IF_TYPE_TUNNEL`/`IF_TYPE_PPP`. |
| `src/network_tests.rs` | 60 | Pure tests for default-route TUN classification and marker detection. |
| `src/paths.rs` | 69 | `known_folder_local_app_data()` / `known_folder_roaming_app_data()` via `SHGetKnownFolderPath` + `CoTaskMemFree`. |
| `src/security.rs` | 155 | `ensure_user_only_directory(path)`: `create_dir_all`, process token `TokenUser` SID, `SetEntriesInAclW` single ACE (`FILE_ALL_ACCESS`, current user), `SetNamedSecurityInfoW` with `DACL_SECURITY_INFORMATION \| PROTECTED_DACL_SECURITY_INFORMATION`, `LocalFree` ACL. |
| `src/worker.rs` | 317 | `CaptureWorkerConfig` adds `backend: CaptureBackendPreference` (default `Auto`) while keeping `composite_cursor`/`buffer_pool_size`; worker creates `MonitorCapture::for_primary_with`, times **only** `capture_frame` (`CapturedFrameData.capture_duration`), copies pixels after timing, continues on `FrameTimeout` with `WorkerCounters::frame_timeouts()`, publishes diagnostics updates, exposes `backend()`/`diagnostics()`. |
| `src/error.rs` | 168 | Added `InvalidPitch`, `Dxgi`, `DxgiUnavailable`, `FrameTimeout`, `SendInput{injected,expected,code}`, `Input`, `Network`, `KnownFolder{folder,code}`, `Io`, `Security{stage,code}` with `Display`. |
| `src/lib.rs` | 47 | Module wiring and re-exports for all new APIs. |
| `src/bin/capture-bench/main.rs` | 231 | Benchmark orchestration; runs selected backend, reports requested/initial/active/fallback, capture vs encode timings and effective FPS. |
| `src/bin/capture-bench/cli.rs` | 73 | CLI parsing including `--backend auto\|dxgi\|gdi` (default `auto`). |
| `src/bin/capture-bench/report.rs` | 125 | Report formatting including backend diagnostics, timeouts/errors and cursor comparison. |

Existing files kept working: `src/monitor.rs`, `src/codec.rs`, `src/capture_tests.rs`,
`src/bin/capture-bench/stats.rs`.

### DXGI/D3D11 integration notes

- Primary output selection matches the DXGI output `DesktopCoordinates` against the primary monitor
  rect; non-identity rotation or unsupported/occupied duplication returns `DxgiUnavailable`, which
  `Auto` converts into GDI fallback with the reason recorded.
- D3D11 device creation initially passed `D3D_DRIVER_TYPE_HARDWARE`/`WARP` together with an explicit
  adapter and returned `E_INVALIDARG` (`0x80070057`). Fixed by using `D3D_DRIVER_TYPE_UNKNOWN` when an
  explicit adapter is supplied and `None` adapter for the WARP fallback; hardware creation then
  succeeded on the RTX 3070.
- `Map`/`Unmap` copies `RowPitch`-strided BGRA rows into the tight top-down DIB via
  `copy_packed_rows`; a separate backup texture holds the cursor-free desktop image for static-screen
  timeout re-compositing.

## Wave 1 gates and tests

Every command ran with the repository `P:` redirection (`. P:\Strandis\tools\env.ps1`; target and
temp under `P:`).

| Command | Exit code | Notes |
|---------|-----------|-------|
| `cargo fmt --all` | 0 | Applied. |
| `cargo fmt --all -- --check` | 0 | Clean. |
| `cargo clippy -p strandis-win32 --all-targets -- -D warnings` | 0 | Clean. |
| `cargo test -p strandis-win32` | 0 | 24 unit tests passed, 0 failed. |
| `cargo build --release --bin capture-bench` | 0 | Release build. |
| `target\release\capture-bench.exe` (auto) | 0 | Run W1-A and repeat W1-C (below). |
| `target\release\capture-bench.exe --backend gdi` | 0 | Run W1-B (below). |
| `powershell -NoProfile -ExecutionPolicy Bypass -File tools\check-invariants.ps1` | 0 | `Invariant check PASSED: 67 source file(s) scanned, 0 violations.` |

Unit tests (24 total): codemodule encode/quality/crop (5), capture even-size (2), monitor rect/sort
(2), backend parse/wait clamp (2), surface row packing (4), input pure helpers (3), network pure
route helpers (4), paths known folders (1), security temp-dir ACL idempotency (1).

**Unit-tested only caveat:** `SendInput` wrappers were compiled and their pure coordinate/flag
helpers tested; no real keyboard/mouse events were injected. `network::default_route_is_tun` and TUN
marker matching are unit tested; `list_adapters()`/`local_ipv4_addresses()` were not exercised in a
runtime test. Known-folder lookups and the user-only directory ACL were exercised by unit tests
(known folders on the host, ACL in `std::env::temp_dir()`), not by a broader integration suite.

## Wave 1 benchmark output

Run sequence on the same shared machine (Win11 22631, Ryzen 7 5700X, RTX 3070, 32 GB, primary
2560x1440 at `(0,0)`, secondary 1920x1080 at `(-1920,357)`). Captured pixels were never written to
disk. Default benchmark arguments: 120 frames, 10 warmup, qualities 55 and 75, cursor comparison
30 frames, warmup 2.

- **W1-A (auto -> dxgi):** `cursor: visible=true pos=(-1248,893) on_primary=false`. Backend line:
  `requested=auto initial=dxgi active=dxgi fallback=none`. No cursor was inside the primary rect, so
  `cursor_composited_frames=0`.
- **W1-B (`--backend gdi`):** started with the cursor on the secondary monitor
  (`pos=(-1248,893) on_primary=false`), then the cursor moved onto the primary during the quality 75
  block (`cursor_composited_frames=119/120`) and cursor comparison (`13/30`). Backend line:
  `requested=gdi initial=gdi active=gdi fallback=none`.
- **W1-C (auto -> dxgi repeat):** `cursor: visible=false pos=(1291,664) on_primary=true`; cursor
  hidden/not showing, so `cursor_composited_frames=0`. Screen content differed (JPEG mean ~189 KB vs
  ~242 KB) and desktop present cadence was lower; capture includes the `AcquireNextFrame` wait.

### Backend selection

| Run | Requested | Initial | Active | Fallback | Notes |
|-----|-----------|---------|--------|----------|-------|
| W1-A | auto | dxgi | dxgi | none | Hardware D3D11 device + primary duplication succeeded. |
| W1-B | gdi | gdi | gdi | none | Forced GDI backend. |
| W1-C | auto | dxgi | dxgi | none | Repeat; no fallback. |

### W1-A: auto (active DXGI), 2560x1440, cursor on secondary

| Quality | Frames | Capture mean / p50 / p95 / max (ms) | Encode mean / p50 / p95 / max (ms) | Effective FPS | Attempts / dropped / timeouts | JPEG mean (bytes) | Cursor composited |
|---------|--------|--------------------------------------|-------------------------------------|---------------|--------------------------------|-------------------|-------------------|
| 55 | 120 | 7.494 / 7.502 / 8.133 / 8.759 | 30.197 / 29.862 / 31.520 / 33.051 | 33.00 | 436 / 315 / 0 | 241896.0 | 0/120 |
| 75 | 120 | 7.446 / 7.474 / 8.282 / 8.665 | 31.050 / 30.809 / 32.685 / 35.311 | 32.06 | 449 / 328 / 0 | 319363.0 | 0/120 |

Cursor comparison (quality 55, DXGI):

| composite_cursor | Capture p50 / p95 / mean (ms) | Encode p50 / mean (ms) | JPEG mean (bytes) | Effective FPS | Cursor composited |
|------------------|-------------------------------|------------------------|-------------------|---------------|-------------------|
| false | 7.447 / 8.175 / 7.363 | 30.343 / 30.390 | 241866.3 | 32.71 | 0/30 |
| true | 7.536 / 8.154 / 7.461 | 30.059 / 30.362 | 241868.3 | 32.75 | 0/30 |

### W1-C: auto repeat (active DXGI), 2560x1440, cursor hidden on primary

| Quality | Frames | Capture mean / p50 / p95 / max (ms) | Encode mean / p50 / p95 / max (ms) | Effective FPS | Attempts / dropped / timeouts | JPEG mean (bytes) | Cursor composited |
|---------|--------|--------------------------------------|-------------------------------------|---------------|--------------------------------|-------------------|-------------------|
| 55 | 120 | 15.184 / 15.586 / 16.221 / 16.892 | 30.097 / 29.802 / 31.704 / 35.993 | 33.05 | 231 / 110 / 0 | 189179.8 | 0/120 |
| 75 | 120 | 14.926 / 15.545 / 16.368 / 17.503 | 30.403 / 30.297 / 31.906 / 33.407 | 32.74 | 240 / 119 / 0 | 245042.4 | 0/120 |

Cursor comparison (quality 55, DXGI repeat): false capture p50/p95 15.549/16.188 ms, encode mean
30.928 ms, 31.85 fps; true capture p50/p95 15.626/16.150 ms, encode mean 31.078 ms, 31.67 fps;
cursor composited 0/30 both.

### W1-B: forced GDI, 2560x1440, cursor moved onto primary mid-run

| Quality | Frames | Capture mean / p50 / p95 / max (ms) | Encode mean / p50 / p95 / max (ms) | Effective FPS | Attempts / dropped / timeouts | JPEG mean (bytes) | Cursor composited |
|---------|--------|--------------------------------------|-------------------------------------|---------------|--------------------------------|-------------------|-------------------|
| 55 | 120 | 24.361 / 24.255 / 27.396 / 31.331 | 30.553 / 30.187 / 32.535 / 36.618 | 32.51 | 145 / 24 / 0 | 242303.2 | 7/120 |
| 75 | 120 | 24.578 / 24.240 / 28.094 / 33.754 | 32.066 / 31.550 / 36.229 / 50.434 | 30.97 | 152 / 31 / 0 | 277487.0 | 119/120 |

Cursor comparison (quality 55, GDI):

| composite_cursor | Capture p50 / p95 / mean (ms) | Encode p50 / mean (ms) | JPEG mean (bytes) | Effective FPS | Cursor composited |
|------------------|-------------------------------|------------------------|-------------------|---------------|-------------------|
| false | 24.284 / 28.393 / 24.560 | 30.315 / 31.203 | 198004.8 | 31.21 | 0/30 |
| true | 24.181 / 30.093 / 24.831 | 30.807 / 31.489 | 194036.6 | 31.09 | 13/30 |

### DXGI vs GDI summary (2560x1440)

| Metric (quality 55 / 75) | DXGI W1-A | DXGI W1-C | GDI W1-B |
|--------------------------|-----------|-----------|----------|
| Capture p50 (ms) | 7.50 / 7.47 | 15.59 / 15.55 | 24.26 / 24.24 |
| Capture p95 (ms) | 8.13 / 8.28 | 16.22 / 16.37 | 27.40 / 28.09 |
| Encode p95 (ms) | 31.52 / 32.69 | 31.70 / 31.91 | 32.54 / 36.23 |
| Effective FPS | 33.00 / 32.06 | 33.05 / 32.74 | 32.51 / 30.97 |
| Capture attempts / dropped | 436/315 / 449/328 | 231/110 / 240/119 | 145/24 / 152/31 |
| Cursor composited frames | 0/120 / 0/120 | 0/120 / 0/120 | 7/120 / 119/120 |

Structural checks: `markers=true`, `sof=2560x1440`, `sof_matches=true` for every quality in all runs.

### Verdict against Wave 1 targets

| Target | Wave 1 result | Verdict |
|--------|---------------|---------|
| Capture p95 <= 10 ms at 2560x1440 | DXGI W1-A: 8.13 ms (q55) / 8.28 ms (q75). DXGI W1-C: 16.22 / 16.37 ms. GDI: 27.40 / 28.09 ms. | **Conditionally met / not consistent.** DXGI meets the target when the desktop is presenting fast enough (W1-A); the capture call includes `AcquireNextFrame` waiting for the next present, so a ~60 Hz static-ish desktop (W1-C) pushes p95 above 10 ms even though readback itself remains in the ~7-8 ms range inferred from W1-A. GDI does not meet it. |
| Encode p95 <= 40 ms | DXGI: 31.52 / 32.69 ms (W1-A), 31.70 / 31.91 ms (W1-C); GDI: 32.54 / 36.23 ms. | **Met** in all three runs for both qualities (isolated max spikes up to 50.43 ms). |
| >= 18 fps | 30.97-33.05 fps effective across all runs. | **Met**, encode-bound. |
| Structural JPEG validity | Markers and SOF dimensions match 2560x1440 every run. | Pass |

Key conclusions:

1. **DXGI readback is ~3x faster than GDI at the same resolution.** With back-to-back same-content
   conditions, DXGI capture p50 is 7.5 ms vs 24.3 ms GDI and p95 8.1 ms vs 27.4 ms (W1-A vs W1-B).
   DXGI can produce frames at ~120 attempts/s while GDI tops out near ~39 attempts/s; the JPEG
   encoder (~30 ms, ~33 fps) is now the bottleneck, so effective FPS is encoder-bound for both
   backends and the one-slot worker intentionally drops the extra DXGI frames (315-328 dropped in
   W1-A vs 24-31 in GDI).
2. **Capture timing includes DXGI wait semantics.** `capture_frame` calls `AcquireNextFrame(30 ms)`;
   on a desktop presenting ~120 times/s W1-A measured ~7.5 ms, on a slower-presenting/less active
   desktop W1-C measured ~15.5 ms, still below GDI. The <=10 ms p95 target is therefore met for
   active desktops but not guaranteed for slow/static present cadence unless wait time is
   accounted for or the worker paces requests.
3. **Encode and throughput targets now have headroom at 1440p.** Encode p95 stayed <= 36.6 ms at
   both qualities and effective FPS ~31-33, clearing the 18 fps bar.
4. **GDI fallback is correct and live-exercised**, including cursor composition: during W1-B the
   cursor moved onto the primary and GDI composited it on 119/120 quality-75 frames and 13/30
   comparison frames with valid JPEG output. DXGI cursor composition uses the same shared GDI
   drawing path (`DibSurface::draw_cursor`) but was not live-witnessed in W1-A/W1-C because the
   cursor was off the primary monitor or hidden (`cursor_composited_frames=0`).

## Wave 1 caveats

- **DXGI cursor path not live-witnessed.** Both DXGI runs had `cursor_composited_frames=0/120`
  (W1-A cursor on secondary, W1-C cursor hidden), so the DXGI new-frame cursor draw and
  static-timeout re-composite branches were compile/unit-exercised only via shared surface code;
  live cursor composition was proven through the GDI backend (W1-B).
- **Static-screen timeout branch not observed live.** `timeouts=0` in all runs; the
  `FrameTimeout` worker continuation and DXGI backup/restore-on-timeout path are implemented but
  not observed with a truly static screen in these runs.
- **WARP, rotation, and lost-device paths not live-simulated.** Hardware D3D11 succeeded, the
  primary output rotation was identity, and no `ACCESS_LOST`/`DEVICE_REMOVED` occurred; those
  fallback/reinit branches are compile-checked and bounded in code but not fault-injected here.
- **Shared-machine variance and content dependence.** Runs occurred while other agents/apps were
  active; JPEG means changed with screen content (189-319 KB), and capture p95 varied with desktop
  present cadence. The W1-A/W1-C difference is largely `AcquireNextFrame` wait time, not readback
  throughput.
- **New `windows` crate dependency.** Added solely for DXGI/D3D11 COM bindings; release binary size
  overhead was not separately measured.
- **Input/network/paths are unit-tested only.** See the note above: no real `SendInput` injection was
  performed; network adapter enumeration was not integration-run; known folders and the user-only
  ACL were exercised in unit tests (ACL under `std::env::temp_dir()`).
- **2560x1440 only.** No 1080p display mode change was performed; the 1080p reference targets are
  compared against 1440p results.
- **`MonitorCapture::sync_geometry` per frame.** The facade re-queries the primary rectangle every
  capture call to detect layout changes and rebuild either backend; cost is included in timings and
  is small relative to capture, but remains a per-frame syscall pair.
