# Wave 0 TLS Pinning Spike — Results

Standalone crate `strandis-tls-spike` in `spikes/tls/` (temporary `[workspace]`
table in its `Cargo.toml`). Toolchain: `rustc 1.98.0 (88d9e12ae 2026-08-18)`,
`cargo 1.98.0 (797e8a9bc 2026-08-05)`, Windows x86_64-pc-windows-msvc.

## Resolved crate versions (`spikes/tls/Cargo.lock`)

| Crate | Resolved | Notes |
| --- | --- | --- |
| `rustls` | 0.23.49 | `default-features = false`, features `ring`, `std`, `tls12`, `logging` |
| `tokio-rustls` | 0.26.6 | `default-features = false`, features `ring`, `tls12`, `logging` |
| `rcgen` | 0.14.12 | `default-features = false`, features `crypto`, `pem`, `ring` |
| `ring` | 0.17.14 | only crypto backend |
| `rustls-webpki` | 0.103.17 | ring backend, used for signature verification helpers |
| `rustls-pki-types` | 1.16.0 | |
| `tokio` | 1.55.0 | features `rt-multi-thread`, `macros`, `net`, `io-util`, `time` |
| `sha2` | 0.10.9 | |
| `hex` | 0.4.3 | |
| `subtle` | 2.6.1 | transitive via `rustls`; pin compare uses a manual constant-time loop |
| `pem` | 4.0.1 | transitive via `rcgen` |
| `time` | 0.3.55 | transitive via `rcgen` |
| `serde_json` | 1.0.157 | dev-dependency for the golden-file test |

### No aws-lc / NASM confirmation

- `cargo tree --edges normal` and `cargo tree --edges all` were inspected:
  zero matches for `aws-lc`, `aws-lc-rs`, `aws-lc-sys`, `aws_lc`, or `nasm`.
- Compilation succeeds with no NASM toolchain installed; the only C/asm build
  dependency is `ring` (built through `cc`/MSVC).
- `rcgen` default features were disabled explicitly even though 0.14.12's
  default still includes `ring`; enabling only `crypto`, `pem`, `ring` cannot
  pull the `aws_lc_rs` feature.
- `rustls` / `tokio-rustls` compile with no default features, so the aws-lc
  provider is not compiled at all. The runtime provider is always
  `ring_provider()`.

## Implementation

- `src/pinning.rs`: SHA-256 fingerprint (pin) of leaf cert DER, 64-char
  lowercase hex rendering, safety code `XXXX-XXXX-XXXX-XXXX` (first 8 bytes,
  uppercase hex), strict hex pin parser, manual constant-time 32-byte compare
  (`pins_equal`), and `PinVerifier` implementing
  `rustls::client::danger::ServerCertVerifier`:
  - `verify_server_cert`: accepts only leaf DER whose SHA-256 equals the pin,
    compared in constant time; ignores intermediates, hostname, WebPKI roots
    and OCSP;
  - `verify_tls12_signature` / `verify_tls13_signature`: delegate to
    `rustls::crypto::verify_tls12_signature` / `verify_tls13_signature` with
    the provider's `signature_verification_algorithms` and presented cert;
  - `supported_verify_schemes`: taken from the provider.
- `src/config.rs`: `ring_provider`, TLS 1.2 + 1.3 builders for server/client,
  ALPN `strandis/1`, `connect_pinned` which rejects ALPN != `strandis/1` and
  negotiated version other than 1.2/1.3 *before* returning a stream, plus
  `server_config_with_resolver` for the forged-signature test.
- `tests/common/mod.rs`: rcgen P-256 self-signed identity generator,
  `ForgedSigningKey` wrapper that flips one bit in every handshake signature,
  static `ResolvesServerCert` resolver.
- No `unsafe`, no `todo!`/`unimplemented!`/`TODO`/`FIXME`, all `.rs` files
  <= 400 lines (max 351). No product stubs.

## Commands and exit codes

All commands ran in PowerShell from `P:\Strandis\spikes\tls` after:

```powershell
. P:\Strandis\tools\env.ps1
$env:CARGO_TARGET_DIR = 'P:\Strandis\target\spikes\tls'
```

| Command | Exit code |
| --- | --- |
| `cargo tree --edges normal` | 0 |
| `cargo tree --edges all` (grep `aws-lc\|aws_lc\|nasm`: none) | 0 |
| `cargo fmt --all` | 0 |
| `cargo clippy --all-targets -- -D warnings` | 0 |
| `cargo test -- --nocapture` | 0 |
| `powershell -NoProfile -ExecutionPolicy Bypass -File P:\Strandis\tools\check-invariants.ps1` | 0 (31 files scanned, 0 violations) |

Note: PowerShell wrapped cargo's stderr lines in `NativeCommandError` records
because of `2>&1`; the cargo exit codes above are the authoritative results.

## Test results: 23 passed, 0 failed

### Unit tests (`src/pinning.rs`, 5 passed)

- `pinning::tests::safety_code_matches_golden_vectors` — 4 synthetic SHA-256
  vectors including all-zero and leading-zero bytes.
- `pinning::tests::parse_pin_accepts_upper_and_lower_hex`
- `pinning::tests::parse_pin_rejects_bad_length_and_characters`
- `pinning::tests::pins_equal_is_exact`
- `pinning::tests::safety_code_is_derived_from_certificate_digest`

### Integration: `tests/handshake.rs` (10 passed, real loopback Tokio/TCP)

- `tls13_pinned_handshake_round_trips_data` (a) — TLS 1.3 succeeds with pin,
  ALPN `strandis/1`, payload echoes end-to-end; server name is
  `strandis.invalid` to prove hostname is irrelevant.
- `tls12_forced_client_handshake_round_trips_data` (b) — client restricted to
  TLS 1.2, negotiated `TLSv1_2`, ALPN `strandis/1`, data round-trips.
- `tls13_only_client_completes_tls13` — sanity check of TLS 1.3-only client.
- `wrong_alpn_is_rejected_before_app_data` (c) — ALPN `strandis/2` rejected,
  client error `received fatal alert: NoApplicationProtocol`, server received
  zero bytes.
- `absent_alpn_is_rejected_before_app_data` (c) — no ALPN offered; client
  rejects with `TlsError::AlpnMismatch { negotiated: None }` before returning a
  stream, server received zero bytes.
- `wrong_pin_with_one_flipped_hex_char_is_rejected` (d) — one hex character
  flipped; error `certificate pin mismatch: ...`, server received zero bytes.
- `pin_for_other_certificate_is_rejected` (e) — valid pin for cert A, server
  presents cert B (different key); error `certificate pin mismatch: ...`, server
  received zero bytes.
- `forged_tls13_signature_with_matching_pin_is_rejected` (f) — server presents
  the pinned leaf certificate via custom resolver but signs with
  `ForgedSigningKey` (real key + one flipped signature bit); client fails with
  `invalid peer certificate: BadSignature` (not a pin mismatch), server received
  zero bytes.
- `forged_tls12_signature_with_matching_pin_is_rejected` (f) — same proof forced
  to TLS 1.2; client fails with `invalid peer certificate: BadSignature`, server
  received zero bytes.
- `provider_fingerprint_is_stable_across_calls` — provider scheme list is stable.

### Integration: `tests/verifier.rs` (5 passed)

- `accepts_matching_pin_and_ignores_hostname`
- `accepts_matching_pin_even_with_unrelated_intermediates`
- `rejects_non_matching_pin`
- `verifier_from_hex_parses_pin`
- `supported_schemes_come_from_the_provider` (includes P-256 ECDSA and Ed25519)

### Integration: `tests/safety_codes.rs` (3 passed)

- `synthetic_vectors_with_leading_zero_bytes` — 4 vectors, including all-zero
  and `0x00,0x01,...` leading-zero cases.
- `golden_file_vectors_match_implementation` — reads
  `protocol/golden/safety_codes.json` (4 vectors) and confirms fingerprint
  (lowercase 64 hex) and safety code formatting match exactly.
- `generated_certificate_pin_and_safety_code_are_derived_from_der` —
  rcgen P-256 leaf DER hashed with SHA-256, safety code format verified.

## What is proven

1. The approved stack (rustls 0.23 + tokio-rustls 0.26 + rcgen 0.14, ring
   only) builds and negotiates real TLS 1.3 and TLS 1.2 over loopback with no
   aws-lc dependency and no NASM build.
2. Leaf-certificate SHA-256 pinning works as the sole trust anchor, without
   WebPKI roots or hostname checks.
3. A pin-matched leaf with a forged handshake signature is rejected in both
   TLS 1.3 and TLS 1.2 because signature verification is delegated to the
   rustls crypto provider.
4. Wrong pin, wrong certificate/key, wrong ALPN, and missing ALPN all fail
   before any application data is exchanged; `strandis/1` ALPN is enforced by
   the client connect helper.
5. Safety-code formatting matches `protocol/golden/safety_codes.json` exactly.

## API limitations and notes

- **TLS version / ALPN are not inputs to `ServerCertVerifier`.** The rustls
  0.23 `ServerCertVerifier` callbacks receive no negotiated protocol version or
  ALPN. Version restriction is enforced at builder time
  (`with_protocol_versions(&[TLS13, TLS12])`; rustls supports only TLS 1.2/1.3)
  and re-checked in `connect_pinned` on the negotiated connection. ALPN is
  requested on `ClientConfig` and enforced by `connect_pinned` (rejecting
  `AlpnMismatch`) before it returns a stream; the server also aborts with
  `NoApplicationProtocol` when the offered ALPN list has no overlap.
- **`DigitallySignedStruct` cannot be constructed outside rustls.** In rustls
  0.23.49 its constructor and signature payload are private (`pub(crate)`), so
  a direct unit test calling `verify_tls13_signature` with a hand-built
  tampered `DigitallySignedStruct` is not possible via the public API. The
  forged-signature proof was therefore implemented at the real handshake level
  with a custom `SigningKey`/`Signer` wrapper (`ForgedSigningKey` +
  `CertifiedKey` + `ResolvesServerCert`), which is stronger than a synthetic
  unit test and covers both TLS 1.3 and TLS 1.2.
- **`ring::default_provider()` deprecation.** rustls 0.23.48+ marks it
  deprecated (no post-quantum key exchange). Because the approved stack
  excludes aws-lc, `ring_provider()` acknowledges the deprecation with
  `#[allow(deprecated)]` and a comment instead of switching providers; no
  compiler warnings remain under `-D warnings`.
- `protocol/golden/safety_codes.json` was read only; it was not modified.

## Next integration step

For `strandis-core` integration / root workspace:

1. Remove the empty `[workspace]` table from `spikes/tls/Cargo.toml`.
2. Add `spikes/tls` to the root `Cargo.toml` workspace members (e.g.
   `members = ["spikes/tls"]`, or `members = ["crates/*", "spikes/*"]` once
   other crates exist).
3. Move `src/pinning.rs` and the `ring`/TLS config helpers from
   `src/config.rs` into `strandis-core`, keeping the verifier and
   fingerprint/safety-code helpers unchanged.
