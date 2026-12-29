# Strandis Protocol v1 — Normative Specification

Status: **FROZEN v1 wire contract** (Wave 0). Protocol version: `1`. ALPN: `strandis/1`.
Companion machine-readable artifacts: `protocol/keymap.json`, `protocol/schema/strandis-v1.schema.json`,
and `protocol/golden/*.json` (see `protocol/README.md`).

Conformance keywords **MUST**, **MUST NOT**, **SHOULD**, **SHOULD NOT**, **MAY** are normative.
All multi-byte integers on the wire are big-endian (network byte order). All text is UTF-8.

---

## 1. Scope and roles

Strandis is a personal, non-commercial, direct remote-desktop tool. There is no cloud, relay, TURN
server, or account system.

* **Host**: Windows 10/11 x64 PC running Strandis with hosting manually started by its operator. It
  listens on a configurable TCP port (default `7443`), captures the **primary monitor**, encodes
  JPEG frames, injects input, and serves at most **one active controller at a time**.
* **Controller**: a Windows desktop app or an Android phone app. The phone is controller-only.
  The controller authenticates, displays the video stream, and sends input.
* **Transport**: one TCP connection carrying one TLS 1.2/1.3 session. The protocol is multiplexed
  over that single TLS connection using typed frames.

### v1 feature scope

* Adaptive JPEG video of the host's primary monitor.
* Mouse, keyboard, wheel, and Unicode text input.
* Manual host start; optional password (session password, permanent password, or host-operator
  approval with no password); view-only (`permissions.control=false`) toggle.
* Saved host pins, invite import as copied text, connection history.
* LAN is the primary v1 scenario. Internet reachability (manual forwarding, personal VPN, or host
  networking outside this protocol) does not change the wire protocol.

### Explicitly out of scope for v1

* Files, remote file browser, clipboard sync, chat: reserved for v1.1 (see §13). No v1 JSON
  messages are defined for them.
* Audio, webcam, recording, H.264/4K, relay/TURN, cloud/accounts, multi-controller sessions,
  multi-monitor selection, UAC/lock-screen control, and OS-level invite scheme registration.
* Invite auto-connect. The invite is copied text only and **never** contains a password.

---

## 2. Transport, TLS, pinning, and safety code

### 2.1 TCP and TLS

* TCP port is configurable on the host; default `7443`. v1 uses TCP only (no UDP/QUIC).
* TLS 1.2 and TLS 1.3 are both supported and required. SSLv3, TLS 1.0, and TLS 1.1 MUST NOT be
  negotiated. TLS 1.2 renegotiation, compression, session tickets are not relied upon; **0-RTT /
  early data MUST NOT be used**. Application data starts only after the TLS handshake completes.
* Mandatory interoperable cipher profiles (ECDHE + AEAD with the host's ECDSA P-256 certificate):
  * TLS 1.3: standard TLS 1.3 AEAD suites (AES-128-GCM, AES-256-GCM, ChaCha20-Poly1305).
  * TLS 1.2: `TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256`,
    `TLS_ECDHE_ECDSA_WITH_AES_256_GCM_SHA384`,
    `TLS_ECDHE_ECDSA_WITH_CHACHA20_POLY1305_SHA256`.
  * No CBC, RSA key exchange, anonymous, NULL, EXPORT, or static-RSA suites.
* **ALPN**: the client MUST offer exactly `strandis/1`; the server MUST select `strandis/1`. If the
  handshake completes without the negotiated ALPN being `strandis/1`, the client MUST abort before
  sending any application frame and the server MUST close the connection.
  * *Android platform note*: public `SSLSocket` ALPN getters/setters are API 29+ (Android 10+).
    Controllers supporting API 26–28 MUST use a TLS provider that exposes ALPN (for example
    Conscrypt), or minSdk must be raised. The wire requirement (ALPN `strandis/1`) is unchanged.
* **No SNI reliance**: the server does not require SNI and MUST NOT use SNI to choose identity. The
  client may send any SNI or none. There is no CA-chain or hostname validation.

### 2.2 Host identity and pin

* On first host start, the host generates a persistent self-signed **ECDSA P-256** key pair and a
  DER-encoded leaf certificate, stored under `%LOCALAPPDATA%\Strandis\identity` with a user-only
  ACL. Application settings and connection history live under `%APPDATA%\Strandis`; no
  certificates or private keys may be stored there. The certificate and key persist across host
  restarts and updates; the same identity is used regardless of hostname, network interface, port,
  or SNI.
* `fingerprint = SHA-256(leaf_certificate_DER)` (32 bytes), represented on the wire and in invites
  as exactly **64 lowercase hex** characters.
* `fingerprint` is the pin/identity. There is no CA validation and no hostname validation. DNS/IP
  addresses in invites or manual fields locate the host only; they are not identities.

### 2.3 TLS verification requirements

Both endpoints MUST perform genuine TLS handshake signature verification (TLS 1.2 ServerKeyExchange
and Finished; TLS 1.3 CertificateVerify and Finished) using the presented leaf certificate's public
key. A client MUST NOT "accept any certificate" without verifying handshake signatures, and MUST
NOT skip leaf-pin comparison when a pin is known.

* **Known pin** (saved host pin or `fp` from an invite): the client verifies during the handshake
  that the SHA-256 of the leaf certificate DER equals the expected 32-byte pin. Comparison MUST be
  constant-time over fixed 32-byte values. On mismatch the client performs a **hard abort**: close
  the connection immediately, do not send `auth` or any other application frame, and show a
  pin-mismatch block (see §2.5). Android additionally rechecks after the handshake that
  `peerCertificates[0].encoded` hashes to the pin before any application frame is written.
* **Unknown pin** (manual first trust with no saved pin): the client accepts the presented
  self-signed leaf for that connection only after verifying handshake signatures, captures the
  leaf DER hash, and displays the safety code. It MUST NOT send `auth` (or any password) until the
  user explicitly confirms the full safety code and the pin has been saved. After the handshake,
  the client rechecks that the observed leaf certificate hash is unchanged before sending `auth`.
* Android must use a custom `X509TrustManager` that performs the leaf-certificate check (and
  captures the observed certificate on manual first trust), filters enabled TLS protocols to
  `TLSv1.2`/`TLSv1.3` and the cipher profile in §2.1, disables hostname verification, and rechecks
  the leaf pin after the handshake.
* On pin mismatch the client MUST NOT fall back to approving a different certificate, MUST NOT
  retry with an alternate trust decision, and MUST close any existing application state for that
  connection without authentication.

### 2.4 Safety code

* Safety code = the first **8 bytes** of the SHA-256 fingerprint, rendered as uppercase hex and
  grouped with hyphens as `XXXX-XXXX-XXXX-XXXX` (16 hex digits, 4 groups of 4, 3 hyphens).
  Example vector: fingerprint starting `deadbeefcafebabe...` → `DEAD-BEEF-CAFE-BABE`.
* The safety code is always displayed and compared **in full**; never abbreviate, hide, or truncate
  it. The host UI displays its own safety code (and may also show the full fingerprint). The
  controller derives the safety code from the leaf certificate hash or invite `fp` and shows the
  destination (`host:port`) with the complete safety code.
* The full fingerprint is 64 lowercase hex characters. Safety-code math is exact and case-insensitive
  only for user comparison; display is uppercase as defined above. Reference vectors are in
  `protocol/golden/safety_codes.json`.

### 2.5 Trust UX and saved pins

* **First trust** (manual first connection, or an invite whose destination has no saved pin): after
  TLS and `hello`, and always before sending `auth` or a password, the client shows the full
  destination and the full safety code and requires an explicit user confirmation. The user is
  expected to compare it with the host PC's displayed code. Declining or closing sends no `auth`.
* A saved host entry stores destination (host, port) and fingerprint. On a later connection to that
  saved host, a matching pin skips the safety-code confirmation prompt; the pin is still enforced
  during the TLS handshake. `hello` still arrives; `auth` may follow directly.
* **Mismatch is a hard block.** If a connection to a destination with a saved pin (or an invite
  containing `fp` for that saved destination) presents a different leaf certificate, the client
  aborts before `auth`, shows a mismatch error, and requires an explicit **reset trust** action by
  the user. Reset trust removes the saved pin; it never silently replaces the pin with the new
  certificate. Only after a subsequent explicit first-trust confirmation with the new full safety
  code may the new pin be saved. A new invite containing a different `fp` does not bypass this
  block for an existing saved destination.
* An invite's `fp` is a known pin from the moment it is parsed: TLS verifies it, and a mismatch with
  the presented certificate is a hard abort. Even when a pin is known, first trust still shows the
  full safety code before sending a password.
* Manual entry always remains available: host, port, optional password. Manual first trust follows
  the unknown-pin procedure above.

---

## 3. Invite format and parsing

Canonical invite string (copied text; no password; no auto-connect):

```
strandis://<host>:<port>?fp=<64 lowercase hex>
```

Rules:

* Maximum length: **512 bytes**. Input bytes MUST be printable ASCII `0x21..=0x7E`; spaces,
  controls, CR/LF, and non-ASCII are rejected by the strict parser. A UI MAY trim leading/trailing
  ASCII whitespace from clipboard text before invoking the strict parser.
* Scheme is exactly lowercase `strandis://`. No userinfo (`@`), no path (including a bare `/`), no
  fragment (`#`), no percent-encoding.
* `<host>` is one of:
  * IPv4 literal: four decimal octets `0..=255`, no leading zeros except `0` itself.
  * IPv6 literal enclosed in `[` `]` (e.g. `[2001:db8::1]`); an unbracketed IPv6 literal is
    rejected because it is ambiguous with `:port`. Parsers normalize IPv6 to canonical lowercase
    RFC 5952 form without brackets in the parsed destination.
  * ASCII DNS hostname: total length ≤253, labels 1..63 chars `[A-Za-z0-9-]`, no leading/trailing
    hyphen, no trailing dot. Hostnames are lowercased in the parsed destination. A host made only
    of digits and dots MUST be a valid IPv4 literal (otherwise rejected).
* `<port>` is mandatory: exactly decimal digits, length 1..=5, no leading zero (e.g. `07443`
  rejected), value `1..=65535`. `0` is invalid.
* Query is exactly one parameter `fp=<fp>`, with `<fp>` exactly 64 lowercase hex characters
  `[0-9a-f]{64}`. Additional, missing, empty, duplicate, uppercase-hex, or non-hex values are
  rejected. `fp` is the only accepted parameter; in particular `pw` is rejected and invites never
  contain a password.
* Rejected invites produce a local parser error only; no network connection is attempted. Importing
  an invite MUST NOT auto-connect: the client shows the parsed destination and user initiates the
  connection.
* Parser precedence and fixture reason labels are documented in `protocol/README.md`; valid and
  invalid vectors are in `protocol/golden/invites.json`.

Manual host/port/password fields are always supported independently of invites. A manual host
field accepts IPv4, IPv6 (brackets optional since host and port are separate fields), or DNS
hostname; manual port uses the same `1..=65535` rule; manual password uses the same auth rules
(§6, §7).

---

## 4. Framing and limits

Every application data unit on the TLS stream is a frame:

```
+--------+------------------+--------------------------+
| kind   | length           | payload                  |
| u8     | u32 big-endian   | length bytes             |
+--------+------------------+--------------------------+
  1 byte     4 bytes            length bytes
```

* `length` is the **payload** length and excludes the 5-byte header. `length == 0` is invalid.
* Lengths and all multi-byte integer fields inside payloads are big-endian. JSON numbers are
  decimal text inside the JSON payload.
* Receivers MUST validate `kind` and `length` against the per-kind/state cap **before allocating**
  the payload buffer. Oversize lengths MUST be rejected from the header alone.

| Kind | Name | Direction / phase | Payload rules |
| --- | --- | --- | --- |
| `1` | `JSON` | both; pre-auth and post-auth | One UTF-8 JSON object. Pre-auth cap `1..=4096` bytes. Post-auth cap `1..=65536` bytes. `input` JSON payload cap `1..=4096` bytes. |
| `2` | `VIDEO_CHUNK` | server→client only, post-auth only | Payload `14..=16379` bytes = 13-byte chunk header + JPEG data `1..=16366` bytes. Whole frame `5 + payload <= 16384` bytes. |
| `3` | `FILE_CHUNK` | reserved for v1.1 | v1 MUST reject with `protocolError` and close, even before auth. |
| `4` | `CLIPBOARD_TEXT` | reserved for v1.1 | v1 MUST reject with `protocolError` and close, even before auth. |
| `0`, `5..=255` | unknown | — | MUST reject with `protocolError` and close. |

* **Pre-auth** means before `authOk` has been sent/received. Until and including the `authOk` frame,
  kind `1` payloads are limited to 4096 bytes, only kind `1` is allowed, and only these messages
  are permitted: server `hello`, `approvalPending`, `authErr`, `authOk`; client `auth`. Any other
  kind, JSON type, direction, or pre-auth field violation is `protocolError`.
* **Post-auth** means after `authOk`: kind `1` cap 65536 bytes; kind `2` server→client only.
  A client→server kind `2` is `protocolError`.
* The `input` JSON message additionally has a **4096-byte payload cap** (it is a subset of the
  post-auth JSON cap). `configureStream`, `streamState`, `streamStats`, `ping`, `pong`,
  `permissionUpdate`, `bye`, `error` are small and always fit within 65536; messages over 65536
  bytes are `protocolError`.
* Truncation (EOF in the 5-byte header or mid-payload) is a connection error: close; if the
  connection is still writable the server MAY send the appropriate best-effort error frame first.
* A framing violation is `protocolError`:
  * pre-auth: server sends best-effort `authErr { "code": "protocolError" }` then closes; client
    closes (client has no `authErr` message to send);
  * post-auth: server sends best-effort `error { "code": "protocolError" }` then closes; client
    closes.
* Video chunks and JSON frames may be interleaved on the stream; chunks belonging to one video
  frame MUST appear in offset order, and no chunk of another frame may appear between `FIRST` and
  its completion (see §11). JSON messages are never fragmented across frames.

---

## 5. JSON conventions

* A kind-1 payload is exactly one UTF-8-encoded RFC 8259 JSON **object**, with no BOM and no
  trailing non-whitespace bytes. Non-object top-level values, invalid UTF-8, comments, NaN/Infinity,
  trailing values, and duplicate member names are malformed. Senders MUST emit compact JSON
  (insignificant whitespace permitted by RFC 8259 is accepted by receivers but counts against the
  payload cap).
* Every message object has a string `type` field with a camelCase value. Messages are internally
  tagged: `{"type":"camelCaseValue", ...fields}`. Input events inside `input.events` use the
  discriminator field `event` instead (`{"event":"pointerMove", ...}`).
* Field names are camelCase. All field names not defined for a message are **unknown fields** and
  MUST be ignored. Unknown values for a defined string enum are malformed (out of range) unless
  explicitly stated as ignored (`key.code` not in the keymap; unknown post-auth `type`; unknown
  input `event` tag).
* **No floats on the wire.** Integer fields MUST be JSON integers written as plain decimal digits
  (no fraction, no exponent, no `-0` alternates). `uint32` is `0..=4294967295`; `uint64` is
  `0..=18446744073709551615` and MUST be decoded as unsigned 64-bit integer, never via floating
  point. `u16` normalized coordinates are `0..=65535`.
* Optional fields are omitted by senders when absent. Receivers MUST accept an optional field that
  is either omitted or `null`; senders MUST NOT send `null` for a required field. A non-optional
  field that is `null` or missing is malformed.
* String/array bounds in this spec are normative. Unless stated as bytes, string lengths are
  Unicode scalar value counts. UTF-8 byte bounds are checked on the encoded UTF-8 bytes.
* Unknown **post-auth** message `type` values are ignored (the object is otherwise not validated,
  but it must be a JSON object with a string `type`). Unknown **pre-auth** types are `protocolError`.
  Any known v1 message arriving in the wrong direction, wrong phase, or an invalid state is
  `protocolError`; it is not "unknown".
* Malformed JSON, malformed known messages, out-of-range values, and structurally invalid input
  events are `protocolError` (see §4 for endpoint behavior).

---

## 6. Handshake and connection state machines

### 6.1 Message flow

```
Client                                         Host
  |  TCP connect (port, default 7443)             |
  |---------------------------------------------->|
  |  TLS 1.2/1.3 handshake, ALPN "strandis/1"     |
  |  client verifies leaf pin (known pin)         |
  |<=============================================>|
  |                                               | host sends hello immediately
  |<---------------- hello {protocolVersion:1} ---|
  |  check version; trust confirm if first trust  |
  |  (safety code) BEFORE auth                    |
  |---------------------- auth ------------------>| deadline: 5 s after hello sent
  |                                               | host atomic single-controller claim
  |                     (password mode)           |
  |<----------------- authOk OR authErr ----------|
  |                     (approval mode)           |
  |<----------------- approvalPending ------------| operator Allow / Deny (no idle timeout)
  |<----------------- authOk OR authErr ----------|
  |  Active: video + input + control messages     |
  |<================ VIDEO_CHUNK / JSON =========>|
  |---------------------- bye ------------------->| optional graceful close
```

### 6.2 Host state machine

Host controller-ownership state is independent of unauthenticated TCP connections:

| State | Meaning | Auth frame from a connection |
| --- | --- | --- |
| `Idle` | No controller owns the host. | Atomic `Idle → Authenticating` claim; winner proceeds. |
| `Authenticating` | One contender has claimed auth; credential/limiter work in progress. | `authErr {code:"busy"}`; closes that contender, state unchanged. |
| `ApprovalPending` | `authMode=approval`, waiting for host operator Allow/Deny. | `authErr {code:"busy"}`; closes that contender, state unchanged. |
| `Active(sessionId)` | One controller active. | `authErr {code:"busy"}`; closes that contender, state unchanged. |
| `Closing` | Teardown of the owning connection in progress (bounded ≤1 s). | `authErr {code:"busy"}`; closes that contender, state unchanged. |

```
Idle --(claim win)--> Authenticating
Authenticating --(password ok)--> Active(sessionId)
Authenticating --(authMode=approval)--> ApprovalPending
Authenticating --(any failure)--> Closing --(close, <=1 s)--> Idle
ApprovalPending --(operator Allow)--> Active(sessionId)
ApprovalPending --(operator Deny)--> Closing --(authErr approvalDenied)--> Idle
ApprovalPending --(peer disconnect/cancel)--> Idle
Active --(bye / EOF / TLS error / idle 15 s / write 10 s / host stop)--> Closing --(release, <=1 s)--> Idle
```

* At most one contender may hold `Authenticating` at a time. The transition from `Idle` to
  `Authenticating` is atomic (compare-and-swap); a lost race produces `authErr busy`. Credential
  verification can never result in two `Active` sessions. A second auth contender while
  `Authenticating`, `ApprovalPending`, `Active`, or `Closing` receives `authErr {code:"busy"}` and
  is closed, regardless of its credentials.
* `Active` is released to `Idle` within **≤1 s** after connection close, timeout, or `bye` (after
  cleanup in §12). While `Closing`, new auth contenders still receive `busy`.
* Late messages/events belonging to a closed connection or older session generation MUST be
  dropped (tag internally by connection/session generation; never apply stale input or release a
  newer session's state).
* While `Active`, no other controller is accepted. Unauthenticated connections may still complete
  TLS and receive `hello`; their `auth` receives `busy`.

### 6.3 Client state machine

```
Disconnected -> TCP connecting -> TLS handshake -> AwaitHello -> version check
  -> [pin check was enforced in TLS for known pins]
  -> [first trust: show destination + full safety code, require explicit confirm; save pin]
  -> SendAuth -> AwaitAuthResult (password mode) OR AwaitApproval (approval mode)
  -> Active -> Closing
```

* The client MUST wait for `hello` before sending `auth`; it MUST NOT send any frame before `hello`.
* If `hello.protocolVersion != 1`, or `hello` is malformed, the client aborts without sending
  `auth`. (If the client nonetheless sends `auth.protocolVersion != 1`, the host responds
  `authErr unsupportedVersion`; a v1 client only sends `1`.)
* `auth` is sent once per connection, only after the required trust confirmation. If the client
  sends a second `auth` while waiting for the result, that is `protocolError`.
* If the client receives `approvalPending`, it waits without sending any frame and shows that the
  host operator must approve; the user may cancel (close the connection). A host MUST send
  `approvalPending` in approval mode before waiting for operator input.
* `authErr` is terminal: the client closes immediately and MUST NOT send further frames. `authOk`
  moves the client to `Active`.

### 6.4 Handshake and pre-auth limits

* TLS handshake timeout: **5 s** from TCP accept; on expiry the server closes the connection.
  Client TCP+TLS timeout SHOULD also be 5 s.
* The server sends `hello` promptly after TLS handshake completion.
* Auth deadline: **5 s** from the server sending `hello` until the server receives a complete,
  well-formed kind-1 `auth` frame. On expiry the server sends best-effort
  `authErr {code:"timeout"}` and closes; host state returns to `Idle` (if it had not claimed).
* Server pre-auth connection cap: at most **8** concurrent connections that have not yet produced
  `authOk`, `authErr`, or closed, including connections still in TCP/TLS handshake and
  `ApprovalPending`. Connection number 9 and later are accepted and closed immediately with no
  frames (or refused by the listener). `Active` connections do not count toward this cap.
* On `auth` received and valid: the server sends `approvalPending` (approval mode) or a final
  `authOk`/`authErr` within 5 s for password mode (operator-driven approval decisions are not
  subject to that 5 s response bound). If it cannot, it sends `authErr {code:"timeout"}` and
  closes.

---

## 7. Authentication, passwords, and rate limiting

### 7.1 `hello` and auth mode

`hello` is the first server frame after TLS:

```json
{"type":"hello","protocolVersion":1,"hostName":"Strandis Host","authMode":"password"}
```

* `hostName`: 1..=64 Unicode scalar values; a display label only. It MUST NOT contain the Windows
  username, domain, computer description, OS build, or other OS/account detail.
* `authMode`: `"password"` when a password is configured; `"approval"` when no password is
  configured and the host operator must explicitly Allow or Deny.
* `hello.authMode` is the protocol's only explicit signal of which auth mode applies. Credential
  failures MUST NOT reveal whether a password is configured or whether it is a session or
  permanent password.

### 7.2 `auth` message

```json
{"type":"auth","protocolVersion":1,"password":"7K3M-9QX2-V8RT","clientName":"Android controller"}
```

* `protocolVersion`: must be integer `1`. The server checks it before any password verification.
  An integer other than `1` → `authErr {code:"unsupportedVersion"}`; missing/non-integer →
  `protocolError`.
* `clientName`: 1..=64 Unicode scalar values (required; display label).
* `password`: optional; omitted or `null` when absent; if present and non-null, at most **256 UTF-8
  bytes**. In `approval` mode any password value is ignored (if present it is still schema-checked
  for type/size). In `password` mode an omitted/null/empty password is a credential failure
  (`invalidCredentials`, subject to the limiter).
* Max auth JSON frame payload is 4096 bytes (pre-auth cap).

### 7.3 Server auth processing order

For a client `auth` frame, the server applies this order:

1. Frame/JSON validity and `type=="auth"`: violation → `authErr protocolError` (close; no limiter
   change; host state unchanged).
2. `protocolVersion`: if present and integer `1` continue; if integer other than `1` →
   `authErr unsupportedVersion` (before password checks, no limiter change); if missing or
   non-integer → `authErr protocolError`.
3. Remaining schema validation (`clientName`, `password` type and UTF-8 byte length): violation →
   `authErr protocolError`; no limiter change.
4. Host state must be `Idle`; if not, reply `authErr busy` and close (no limiter change).
   Otherwise atomically claim `Idle → Authenticating`; if the claim loses a race, reply `busy`.
5. If `authMode=="approval"`: send `approvalPending`, enter `ApprovalPending`, and wait for the
   host operator. Password material is ignored. Operator Deny → `authErr approvalDenied` and close;
   Allow → `Active`, send `authOk`, release limiter. Operator approval timeout does not exist; a
   peer close/cancel aborts the pending prompt. No idle timeout applies while `ApprovalPending`.
6. If `authMode=="password"`: check the host-wide limiter **before any credential comparison or
   Argon2**. If locked, reply `authErr {code:"locked", retryAfterMs}` and close; do not hash/compare;
   do not change the failure counter or lock deadline.
7. If not locked, verify exactly one configured credential type (session or permanent; never
   multiple guesses per auth):
   * success → reset limiter (`failures=0`, clear lock), enter `Active(sessionId)`, send `authOk`;
   * failure → increment limiter, record failure time, reply `authErr {code:"invalidCredentials"}`
     and close.
8. State returns to `Idle` after close completes (≤1 s). Any failure path sends `authErr` before
   closing. `authErr` is only valid before `authOk`; it always closes the connection.

### 7.4 Session password

* Format: exactly **12 characters** from Crockford Base32 alphabet
  `0123456789ABCDEFGHJKMNPQRSTVWXYZ` (uppercase; letters I, L, O, U absent). Displayed as
  `XXXX-XXXX-XXXX` (three groups of 4; e.g. `7K3M-9QX2-V8RT`). Host generates it with a CSPRNG.
* Host comparison: from the received `auth.password` string, remove every ASCII space (`0x20`) and
  ASCII hyphen-minus (`0x2D`), uppercase ASCII `a..=z`, and reject any other character. The result
  must be exactly 12 characters, all in the alphabet. Compare against the host credential in
  constant time over the 12 characters. Missing/null/empty, wrong length, or invalid character is
  a credential failure (`invalidCredentials`, counted by the limiter).
* The session password is displayed for the user; it is NEVER placed in an invite string or saved
  in an invite. Example: client input `7k3m 9qx2 v8rt` normalizes to `7K3M9QX2V8RT`, matching
  host display `7K3M-9QX2-V8RT`.
* On session-password mode, the limiter applies before normalization/compare.

### 7.5 Permanent password and Argon2id

* Host permanent passwords are arbitrary UTF-8 strings of **12..=256 bytes**, used exactly as
  supplied (no normalization, trimming, or uppercasing).
* Storage: an **Argon2id v19 (0x13)** PHC string with `m=65536 KiB` (64 MiB), `t=3`, `p=1`,
  **16-byte random salt**, 32-byte output. Verification uses the PHC parameters, in a blocking
  context, **at most one verification at a time** globally; no parallel Argon2 invocations are
  permitted. With the single `Authenticating` host state only one verification can be in progress.
* Input password is compared byte-for-byte after UTF-8 decoding. Missing/null/empty, shorter than
  12 bytes, or a mismatch is a credential failure counted by the limiter. An input longer than 256
  UTF-8 bytes is a protocol/schema violation (`authErr protocolError`), not a credential failure.
* On success, reset the limiter. Do not log passwords, PHC strings, salts, or derived hashes.

### 7.6 Host-wide consecutive-failure limiter

* The limiter is **host-wide** (not per connection/IP) and **persisted across host process restarts**
  in `%APPDATA%\Strandis\auth-limiter.json` (the `%APPDATA%\Strandis` settings directory, file
  `auth-limiter.json`). `failures` counts consecutive credential failures since the last success or
  explicit reset. The file contains no secrets: only `failures` and `lastFailureAt`.
* Persisted state: `failures` (uint32, saturating) and `lastFailureAt` (absolute UTC timestamp in
  milliseconds since the Unix epoch; absent/null when there has been no failure). The absolute UTC
  timestamp lets the remaining lock delay survive restarts; the delay is evaluated against the
  current UTC clock, so wall-clock adjustments may shorten or extend the lock. All limiter arithmetic
  is saturating.
* A missing limiter file at startup means fresh state: `failures=0` and no lock.
* State writes are atomic: write a temporary file in the same directory and replace
  `auth-limiter.json`, so a partially written file is never observed.
* On each credential failure: `failures += 1` (saturating), `lastFailureAt = now`, and persist the
  incremented state. If the persistence write fails, the host MUST still honor the lock in memory
  for the new state and log the persistence failure without secrets; it MUST NOT fail open.
* Required delay after a failure: `delayMs = min(30000, 1000 * 2^(failures-1))`, i.e. failures
  1→1 s, 2→2 s, 3→4 s, 4→8 s, 5→16 s, 6 and above→30 s. Until `lastFailureAt + delayMs`, the host
  is locked.
* While locked, a password-mode `auth` attempt MUST be answered with
  `authErr { "code": "locked", "retryAfterMs": N }` where `N` is the remaining lock time rounded
  up to milliseconds, `1..=30000`. It MUST NOT perform password comparison or Argon2, MUST NOT
  increment `failures`, and MUST NOT move `lastFailureAt`. The connection closes.
* Once the lock expires, exactly one auth attempt is allowed. A wrong credential increments
  `failures` again and sets a new lock from that failure. A successful authentication resets
  `failures=0` and clears `lastFailureAt` (unlocks immediately) and persists that reset.
* If the limiter file is corrupt, unreadable, or invalid at startup, the host fails closed for
  password-mode auth only: every password-mode `auth` attempt is answered with
  `authErr { "code": "locked", "retryAfterMs": N }` where `1..=30000`, without password
  verification or Argon2 and without overwriting the file, until the operator explicitly runs
  **Reset limiter**. Approval mode is unaffected. The host UI surfaces this corrupt state
  (`persistentError`) and offers **Reset limiter**, which atomically rewrites the file to
  `failures=0` with no lock.
* The host UI has an explicit **Reset limiter** action that persistently clears `failures` and
  `lastFailureAt` (no lock) immediately. There is no permanent lock. There is no wire message to
  reset the limiter.
* Approval Deny, `busy`, `unsupportedVersion`, `protocolError`, `timeout`, and `internalError` do
  NOT count as credential failures; they never increment the limiter. `invalidCredentials` is the
  only credential-failure result and is used for every wrong/missing/malformed credential in
  password mode regardless of credential type.

---

## 8. Session and permissions

* `authOk` carries `sessionId` (uint32, host-assigned for this Active session), `permissions`, and
  the initial requested stream settings `{maxWidth,maxFps,quality}` (defaults `1600/15/55`).
* `permissions` currently has one field: `{"control": boolean}`. `control` defaults to `true`.
  There are no clipboard, file, or chat permissions in v1.
* The host is authoritative for permissions. The only permission message is the host→client
  `permissionUpdate {type:"permissionUpdate",permissions:{control}}`. The client has no message to
  alter permissions; toggling is done in the host UI.
* **View-only (`control=false`)**:
  * The host MUST immediately stop applying input and MUST immediately release all keys and mouse
    buttons it is holding (inject key-up/button-up), then send `permissionUpdate`. Video
    continues unaffected.
  * The client, on receiving `permissionUpdate` with `control=false`, MUST immediately stop sending
    input events, discard any unsent queued input, and show view-only state. Input already in
    flight is dropped by the host.
  * Input frames arriving while `control=false` are ignored/dropped; they are NOT `protocolError`
    and MUST NOT close the session. The host MAY send a rate-limited non-fatal
    `error {code:"permissionDenied"}`; clients MUST NOT close on it.
* When control is restored (`true`), input may resume; no keys/buttons are considered held.
  `authOk` reports the permissions in effect at session start.
* Video, `configureStream`, `streamStats`, `ping`, `permissionUpdate`, `error`, and `bye` remain
  valid while view-only.
* If the host stops hosting, or a fatal transport error occurs, the Active session is torn down
  (§12). No reconnection/resume exists in v1.

---

## 9. Message reference

Notation: `uint32` = 0..4294967295; `uint64` = 0..18446744073709551615; code-point counts are
Unicode scalar values; optional fields may be omitted or `null`. All objects ignore unknown fields.

### 9.1 Server → client messages

| Type | Phase | Required fields | Optional fields | Notes |
| --- | --- | --- | --- | --- |
| `hello` | pre-auth | `type`, `protocolVersion=1`, `hostName` (1..64 code points), `authMode` (`"password"`\|`"approval"`) | — | First frame after TLS. |
| `approvalPending` | pre-auth | `type` | — | Approval mode only; followed later by `authOk` or `authErr`. Client sends nothing while waiting. |
| `authErr` | pre-auth (before `authOk` only) | `type`, `code` | `message` (0..256 code points), `retryAfterMs` (integer 1..30000; required and non-null iff `code="locked"`) | Always closes the connection. |
| `authOk` | post-auth | `type`, `protocolVersion=1`, `sessionId` (uint32), `permissions` (`{control:bool}`), `stream` (`{maxWidth,maxFps,quality}`) | — | `stream` uses the `configureStream` ranges; initial defaults `1600/15/55`. |
| `streamState` | post-auth | `type`, `state` (`running`\|`paused`\|`stopped`\|`error`), `requested` (`{maxWidth,maxFps,quality}`), `effective` (`{width,height,fps,quality}`) | `reason` (0..128 code points) | Sent after `authOk` before any video, after every `configureStream`, and on every state/effective change. |
| `permissionUpdate` | post-auth | `type`, `permissions` (`{control:bool}`) | — | Host-authoritative. |
| `pong` | post-auth | `type`, `id` (uint32), `clientTimeMs` (uint64) | — | Echoes the corresponding `ping` `id` and `clientTimeMs` unchanged. |
| `error` | post-auth | `type`, `code` (`protocolError`\|`permissionDenied`\|`internalError`) | `message` (0..256 code points) | `protocolError` and `internalError` are fatal and close; `permissionDenied` is non-fatal. |
| `VIDEO_CHUNK` | post-auth | binary kind `2` | — | See §11. |

`authErr.code` values: `unsupportedVersion`, `busy`, `locked`, `invalidCredentials`,
`approvalDenied`, `protocolError`, `internalError`, `timeout`. Meanings and limiter effects are
in §6, §7, and §12. `message` is optional diagnostic text and must not contain secrets.

### 9.2 Client → server messages

| Type | Phase | Required fields | Optional fields | Notes |
| --- | --- | --- | --- | --- |
| `auth` | pre-auth | `type`, `protocolVersion=1`, `clientName` (1..64 code points) | `password` (0..256 UTF-8 bytes; omitted/null absent) | Sent once, only after `hello` and required trust confirmation. |
| `configureStream` | post-auth | `type`, `maxWidth` (even int 640..2560), `maxFps` (int 5..24), `quality` (int 40..85) | — | Host replies with `streamState`; effective values may be clamped/lower. Defaults `1600/15/55`. |
| `streamStats` | post-auth | `type`, `framesReceived` (uint64), `framesDropped` (uint64), `bytesReceived` (uint64), `decodeMsAvg` (uint32), `rttMs` (uint32) | — | Sent every 500 ms while `Active`. |
| `input` | post-auth | `type`, `events` (array 1..=64 input event objects) | — | Entire JSON payload ≤4096 bytes. See §10. |
| `ping` | post-auth | `type`, `id` (uint32), `clientTimeMs` (uint64) | — | Sent every 5 s while `Active`. |
| `bye` | post-auth | `type` | — | Optional graceful disconnect. |

`streamStats` field semantics (cumulative since `authOk` unless noted):
`framesReceived` = complete video frames received (LAST reached); `framesDropped` = frames
discarded for any client-side reason (incomplete replaced, decode busy, decode error, stream
reset); `bytesReceived` = accepted VIDEO_CHUNK JPEG data bytes (excluding the 13-byte chunk
header); `decodeMsAvg` = integer average decode milliseconds over the last stats interval (0 if
none); `rttMs` = most recent ping RTT in milliseconds (0 if no pong yet).

`configureStream` values outside the stated ranges or odd `maxWidth` are malformed known messages
→ `protocolError` (server sends fatal `error`, closes). `streamState` values outside ranges are
malformed server messages (client closes).

### 9.3 `streamState` details

* `requested`: last accepted client request (`configureStream`), or the `authOk.stream` defaults
  (`1600/15/55`) before any request. Ranges: `maxWidth` even 640..=2560, `maxFps` 5..=24,
  `quality` 40..=85.
* `effective`: host's actual stream settings. Ranges: `width` even 2..=2560, `height` even
  2..=8192, `fps` 5..=24, `quality` 40..=85. Host never upscales beyond the primary monitor's
  native pixels; width is clamped to `min(requested.maxWidth, native width)` rounded down to even,
  and height preserves aspect ratio rounded to even. `effective` retains the last valid settings
  when state is `paused`, `stopped`, or `error` (never zeros).
* `state`:
  * `running`: capture and video chunks are active.
  * `paused`: no video chunks; session, input, and control messages continue.
  * `stopped`: video stream ended; session remains `Active` unless closed separately.
  * `error`: host capture/encoding error; `reason` SHOULD describe the failure; video stops until
    a later `running` state.
* The host MUST send a `streamState` (normally `running`) after `authOk` and **before the first
  VIDEO_CHUNK** of the session, after each `configureStream`, and whenever state or effective
  values change (including adaptive changes). `streamState` is authoritative: clients MUST NOT
  assume fixed resolution/fps/quality, and MUST decode JPEG dimensions from each JPEG rather than
  from `effective`. When state leaves `running`, the client discards any partial video frame.

---

## 10. Input semantics and key map

All input is sent as client→server `input` messages:

```json
{"type":"input","events":[{"event":"pointerButton","x":1000,"y":2000,"button":"left","pressed":true}]}
```

* `events` has 1..=64 event objects. The entire JSON payload is ≤4096 bytes. Events are applied in
  array order after the whole batch is parsed and validated.
* Validation rules: every event must be a JSON object with a string `event`. Known v1 event tags
  (`pointerMove`, `pointerButton`, `wheel`, `key`, `text`) must match the fields/ranges below;
  any malformed known event or out-of-range value makes the whole batch `protocolError` (nothing
  in the batch is applied, server closes). An unknown `event` string is ignored (with its other
  fields); missing/non-string `event` is `protocolError`. Unknown extra fields are ignored.
* Field `x`/`y` are `u16` `0..=65535` normalized within the captured primary-monitor frame
  (`0` = left/top edge, `65535` = right/bottom edge).
* Host pointer mapping: the host maps normalized coordinates to the primary monitor's physical
  pixel rect at event time:
  `px = left + floor((x * (width - 1) + 32767) / 65535)`, same for `y` with `top`/`height`, then
  moves the cursor using absolute virtual-desktop coordinates. `pointerButton` and `wheel` carry
  `x`,`y` and the host positions the cursor there before injecting the button/wheel action.
* Host MUST track pressed keys and mouse buttons and MUST be idempotent on duplicates: ignore a
  `pressed:true` for an already-down button, ignore `pressed:false` for an already-up button;
  same for key down/up per `code`. On disconnect, idle/write timeout, permission revocation,
  session end, host stop, or any teardown, the host MUST release every key and button it still
  holds (key-up/button-up).
* Input is applied only when `permissions.control` is `true`; otherwise it is dropped as described
  in §8. Input is allowed while stream state is `running`, `paused`, `stopped`, or `error` (it is
  mapped to the current primary monitor rect).

### 10.1 Event types

| `event` | Required fields | Semantics |
| --- | --- | --- |
| `pointerMove` | `x`, `y` | Move pointer to normalized position. |
| `pointerButton` | `x`, `y`, `button` (`left`\|`right`\|`middle`), `pressed` (bool) | Move to `x,y`; press (`true`) or release (`false`) button. |
| `wheel` | `x`, `y`, `deltaX`, `deltaY` (int each `-1200..=1200`) | Move to `x,y`; scroll. Units are Windows `WHEEL_DELTA` = 120 per notch. Positive `deltaY` scrolls up/away from the user; positive `deltaX` scrolls right. Senders SHOULD use multiples of 120; receivers accept any integer in range. Zero delta is a no-op. |
| `key` | `code` (string 1..32 ASCII alphanumerics), `action` (`down`\|`up`) | Physical key press/release. Known `code`s are in `protocol/keymap.json`; unknown `code`s are ignored (no key injected, not an error). |
| `text` | `text` (UTF-8 string 1..=1024 bytes) | Inject Unicode text directly (see §10.3). |

Client behavior:

* Coalesce pending `pointerMove` events to at most **60 Hz**, latest position wins. Flush the
  latest pending `pointerMove` before sending a `pointerButton` event. Never coalesce
  `pointerButton`, `wheel`, `key`, or `text`; preserve order.
* Send one `key` `down` and one `up` per physical key press; do not synthesize host auto-repeat
  (the host OS repeats held keys). Do not coalesce keys/buttons.
* `input` events are sent only when `permissions.control` is `true` and must stop immediately on
  `permissionUpdate {control:false}`.
* `text` MUST NOT be used for shortcuts involving modifiers. In particular, clients MUST NOT send
  a `text` event while Control, Alt, or Meta is logically held or when a keyboard shortcut is
  intended; send `key` down/up events instead. Shift-only capitalization is expressed in the
  characters of `text` itself. Host injects `text` as received regardless of pressed modifiers.
* A `text` string may need to be split so that each event is ≤1024 UTF-8 bytes and the encoded
  `input` JSON frame is ≤4096 bytes (JSON escaping can expand text). Split at Unicode scalar/
  grapheme boundaries, never inside a UTF-16 surrogate pair; texts are concatenated in order.

### 10.2 Key map and injection

`protocol/keymap.json` maps every v1 W3C UI Events `code` to a Windows virtual-key code (`vk`,
decimal) and `extended` flag. **No scan codes are in the contract.**

* Host key injection uses the VK (`wVk = vk`) with `KEYEVENTF_EXTENDEDKEY` when `extended=true`
  and `KEYEVENTF_KEYUP` for `action:"up"`. Keymap membership is checked by implementations, not by
  JSON Schema.
* `Pause` (`vk=19`) has `extended=false`: its scan code uses the E1 prefix, which has no
  `SendInput` extended flag. Hosts MUST inject Pause by VK, not by scan code.
* `PrintScreen` (`vk=44`) has `extended=true`.
* Supported v1 codes (87 total): `KeyA`..`KeyZ`; `Digit0`..`Digit9`; `Backquote`, `Minus`,
  `Equal`, `BracketLeft`, `BracketRight`, `Backslash`, `Semicolon`, `Quote`, `Comma`, `Period`,
  `Slash`; `Enter`, `Escape`, `Tab`, `Backspace`, `Delete`, `Insert`, `Home`, `End`, `PageUp`,
  `PageDown`; `ArrowUp`, `ArrowDown`, `ArrowLeft`, `ArrowRight`; `Space`; `ShiftLeft`,
  `ShiftRight`, `ControlLeft`, `ControlRight`, `AltLeft`, `AltRight`, `MetaLeft`, `MetaRight`;
  `F1`..`F12`; `CapsLock`, `NumLock`, `ScrollLock`, `Pause`, `PrintScreen`.

### 10.3 Unicode text injection

Host injects `text` via `KEYEVENTF_UNICODE` (UTF-16 code units of the decoded text; handle
surrogate pairs by sending both UTF-16 code units), never by mapping characters through a keyboard
layout. `text` events do not change the host's tracked `key` pressed set and do not use the key map.

---

## 11. Video chunking and adaptive stream

### 11.1 `VIDEO_CHUNK` (kind `2`)

Payload (13-byte header + JPEG data):

```
offset  size  field
0       4     frameId    u32 big-endian
4       4     offset     u32 big-endian (byte offset in the frame's JPEG data)
8       4     totalLen   u32 big-endian (total JPEG data bytes of the frame)
12      1     flags      u8: bit0 FIRST=0x01, bit1 LAST=0x02; bits 2..7 MUST be 0
13      N     data       JPEG bytes, N = payloadLength - 13, 1..=16366
```

Limits: `payloadLength = 13 + N` is `14..=16379`; whole frame is `5 + payloadLength` and MUST be
`<= 16384`; `totalLen` is `1..=2,097,152`; `N` is `1..=16,366`.

Rules:

* Server→client only, post-auth only. A client→server kind-2 frame is `protocolError`.
* One frame is in flight per direction. Chunks for one frame appear in order and are not
  interleaved with another frame's chunks. JSON frames may appear between video chunks.
* `FIRST` (`0x01`): `offset` MUST be `0`; starts a new frame. If a partial frame exists it is
  discarded and counted as dropped by the client. `frameId` is any u32 (no monotonicity
  requirement); `totalLen` sets the frame size. `N` MUST be ≥1 and ≤`totalLen`. If `LAST` is also
  set (`flags=3`), `N` MUST equal `totalLen` (complete single-chunk frame). If `LAST` is not set,
  `N` MUST be less than `totalLen` (more chunks required).
* Non-`FIRST`: a partial frame MUST exist. Its `frameId` MUST equal the chunk `frameId`, `offset`
  MUST equal the number of bytes already received for that frame, and `totalLen` MUST equal the
  partial frame's `totalLen`. `N` MUST be ≥1 and `offset + N` MUST be ≤`totalLen`. If `LAST` is
  set, `offset + N` MUST equal `totalLen` (frame completes). If `LAST` is not set,
  `offset + N` MUST be less than `totalLen`.
* Valid flag values are `0` (middle continuation), `1` (first, not last), `2` (last, not first),
  `3` (first and last). Any of bits 2..7 set, any `offset`/`totalLen`/`frameId`/contiguity/size
  violation, or any non-`FIRST` chunk with no partial frame is `protocolError`.
* A complete frame is delivered to the decoder on `LAST`. JPEG validity (SOI/EOI, decodability) is
  not a protocol-layer check: a decode failure is a client-local drop counted in `framesDropped`,
  not `protocolError`.
* An incomplete frame at EOF or replaced by a new `FIRST` is dropped, not a protocol error.
  `frameId` is not required to increase and there are no per-frame ACKs; TCP/TLS provides
  reliability. The host never interleaves chunks of two frames.

### 11.2 Adaptation (host-owned; informative to clients)

The host owns stream parameters. Clients observe `streamState`; the following algorithm
requirements are normative only where stated; thresholds and recovery increments are host-owned
and tunable.

* Defaults: `maxWidth=1600`, `maxFps=15`, `quality=55`. `configureStream` replaces `requested`.
  Host clamps `effective` to the primary monitor, even dimensions, no upscaling, within §9.3 ranges.
* Host queue depth is **1**: at most one encoded frame is pending for write; if a new capture is
  ready while one frame is pending, the stale frame is dropped and never queued. The client
  decodes on one background worker; if a frame completes while decode is busy, the new frame is
  dropped (counted in `framesDropped`) and never queued.
* Client sends `streamStats` every 500 ms while `Active` (recommended cadence 500 ms; MUST be often
  enough to keep the host informed; MUST send at least every 5 s to satisfy liveness).
* On sustained client-reported drops/latency or host send backpressure, host reduces in this
  order, one step at a time:
  1. `quality = max(40, quality - 10)`;
  2. once quality is 40: `fps = max(5, floor(fps * 0.7))` (integer);
  3. once fps is 5: `width = max(640, floor(width * 0.8))`, rounded down to an even number;
     recompute `height` preserving aspect ratio, even;
  4. at `quality=40, fps=5, width=640` no further reduction step exists.
  Host sends a new `streamState` after each effective change.
* After at least **2 s** of stable stats, the host MAY recover incrementally toward `requested`
  (host-defined step sizes/timing), still sending `streamState` on each change. Clients MUST NOT
  assume any fixed fps/quality/width or that recovery reaches the requested values.
* `streamState` is authoritative. The host MUST NOT emit VIDEO_CHUNK frames while state is not
  `running`; it discards/does not queue frames across pauses/stops.

---

## 12. Liveness, timeouts, teardown, and errors

### 12.1 Liveness (`Active` only)

* Client sends `ping` every **5 s** (first within 5 s after `authOk`), with a fresh `id` and
  `clientTimeMs` (client-chosen millisecond timestamp, uint64). Server replies `pong` echoing
  `id` and `clientTimeMs` unchanged, subject to writer scheduling (control/input/video priority
  does not starve pong; pong is control).
* **Any valid frame** received refreshes `lastRx` on the receiver: for the server, any valid
  client frame (ping, input, stats, configureStream, bye); for the client, any valid server frame
  (JSON or a valid VIDEO_CHUNK chunk). Partial frames do not refresh `lastRx`.
* **Idle timeout 15 s**: if no valid frame is received for 15 s while `Active`, the endpoint closes
  the connection. A frame must be completely received within 15 s of the last completed frame.
* **Write timeout 10 s**: each frame write (`write_all`) has a 10 s timeout; on expiry abort the
  connection.
* Ping RTT is computed by the client using its own clock from `clientTimeMs`; the server never
  interprets `clientTimeMs`.
* `ApprovalPending` is exempt from idle timeout; the client waits for the operator and may cancel
  at any time by closing the connection. Pre-auth handshake/auth deadlines in §6.4 apply.

### 12.2 Close and release

* Server on any close path: stop capture/queue, release all pressed keys/buttons (best effort
  `SendInput`), stop input application, clear pending file/other state (none in v1), drop buffers,
  send best-effort TLS `close_notify` with ≤1 s timeout, close TCP, and release `Active` to `Idle`
  within **≤1 s** after close/timeout/EOF (cleanup MUST be bounded). Late events from the closed
  session must be dropped.
* Client on close: stop capture/input loop, release local resources, optionally send TLS
  `close_notify` after `bye`/error; on pin mismatch or fatal protocol error close immediately.
* `bye`: client sends `{type:"bye"}` as a graceful disconnect; server stops applying input,
  releases held keys/buttons, transitions to `Closing`/`Idle`, sends TLS `close_notify` (no `bye`
  reply), and closes within ≤1 s. Client closes after sending `bye`; it need not wait.
* Server fatal errors: best-effort `error` frame (if post-auth) or `authErr` (if pre-authOk) then
  graceful `close_notify` and close.
* Host operator stopping hosting while `Active`: treat as fatal teardown: best-effort
  `error {code:"internalError",message:"host stopping"}`, close, release to `Idle` within ≤1 s,
  stop listener. Pin/identity persists.

### 12.3 Error and rejection table

| Condition | App response | Limiter | Connection |
| --- | --- | --- | --- |
| Pre-auth framing/JSON/schema/protocol violation | server `authErr{code:"protocolError"}` best effort | no change | close |
| `auth.protocolVersion` integer ≠1 | `authErr{code:"unsupportedVersion"}` | no change | close |
| Host not `Idle` (or claim loses race) | `authErr{code:"busy"}` | no change | close |
| Limiter locked (password mode) | `authErr{code:"locked",retryAfterMs}` | no change | close |
| Password missing/empty/malformed/wrong (password mode) | `authErr{code:"invalidCredentials"}` | `failures += 1`, set lock | close |
| Approval mode operator Deny | `authErr{code:"approvalDenied"}` | no change | close |
| No valid auth frame within 5 s of hello | `authErr{code:"timeout"}` best effort | no change | close |
| Host internal setup/auth failure | `authErr{code:"internalError"}` best effort | no change | close |
| Post-auth framing/JSON/known-message/input/state violation | server `error{code:"protocolError"}` best effort | n/a | close |
| Post-auth host internal failure preventing session | `error{code:"internalError"}` best effort | n/a | close |
| Input while `control=false` | drop; optional rate-limited `error{code:"permissionDenied"}` | n/a | stays open |
| Idle 15 s / write 10 s / EOF / TLS error | none required | n/a | close, release ≤1 s |
| Client receives malformed/out-of-range server message | none (client may close) | n/a | close |

`authErr` is always terminal and is only valid before `authOk`. Post-auth `error` codes are limited
to the schema enum. `protocolError`/`internalError` post-auth are fatal; `permissionDenied` is
informational and non-fatal.

---

## 13. v1.1 reserved kinds and forward compatibility

* Kind `3` (`FILE_CHUNK`) and kind `4` (`CLIPBOARD_TEXT`) are reserved for v1.1. A v1 receiver
  MUST reject either kind with `protocolError` and close immediately (before or after auth).
  v1 senders MUST NOT send them.
* v1 does not define file, clipboard, or chat JSON messages. Future v1.1 JSON types are unknown
  post-auth message types to a v1 endpoint and are ignored per §5 until v1.1 defines them; if a
  future feature requires a framing kind, it must not reuse kinds `1` or `2` and old endpoints
  will close on the reserved kinds as required above.
* Unknown post-auth JSON message types and unknown `input` event tags are ignored; known v1
  messages in wrong direction/phase/state are `protocolError`.
* Protocol version remains `1` for this contract. Any breaking change to framing, TLS binding,
  JSON field semantics, ranges, or states requires a new protocol version and ALPN value; v1
  endpoints do not negotiate downgrade.

---

## 14. Security invariants (summary)

1. **Pin is identity.** Leaf cert SHA-256 (32 bytes) is the only identity; no CA/hostname trust.
   Known pins are compared in constant time during TLS and again (Android) before app data;
   mismatch is a hard abort with no auth/password sent and requires explicit user reset-trust.
2. **Handshake signatures are always verified.** Custom verifiers/TrustManagers must perform real
   TLS 1.2/1.3 signature checks; "accept all" is not permitted.
3. **Safety code in full.** First 8 bytes of fingerprint, uppercase `XXXX-XXXX-XXXX-XXXX`; always
   shown/compared in full on first trust before any password/auth; never truncated.
4. **No password in invites.** Invites are copied text, ≤512 bytes, strict parser, no userinfo, no
   unknown params, no auto-connect; manual fields always available; invite `fp` is a pin.
5. **Auth oracle minimal.** `hello.authMode` is the only auth-mode signal; credential failures
   always return generic `invalidCredentials` and never distinguish type/presence. No secrets in
   logs; `message`/`reason` fields never contain passwords/certs/keys.
6. **Limiter before work.** Host-wide limiter is checked before any credential comparison/Argon2;
   locked attempts do not hash or increment; no permanent lock; explicit host Reset limiter only.
   Argon2id v19 m=64 MiB,t=3,p=1, 16-byte salt, at most one verification at a time.
7. **Single controller atomically.** Host ownership is an atomic state machine; no credential
   check can produce two `Active` sessions; busy contenders close; release within ≤1 s; stale
   generation messages dropped.
8. **Host-authoritative permissions.** Only the host changes permissions; revocation immediately
   releases all held input; clients stop input; input under view-only is dropped, not executed.
9. **Bounded resource use.** Validate kind/length caps before allocation; reject unknown/reserved
   kinds; bound JSON, strings, arrays, input events/batches, text/password bytes; queue depth 1
   for video; single writer scheduling prevents unbounded queues; read/write/idle timeouts.
10. **No input leakage or stuck input.** Host tracks pressed keys/buttons and releases all on
    disconnect/revoke/teardown; input events are validated as a whole batch; unknown inputs are
    dropped/ignored; text/shortcuts separation prevents modifier shortcuts via `text`.
11. **No hidden fallback.** No relay/cloud/TURN, no auto-connect, no silent pin replacement, no
    downgrade protocol/TLS; ALPN `strandis/1` required; TLS 1.2/1.3 with ECDHE+AEAD only.
12. **Synthetic fixtures.** `protocol/golden/*` contain no real secrets or production certificates;
    Rust and Kotlin tests consume the same files.
