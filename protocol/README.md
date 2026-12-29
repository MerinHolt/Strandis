# Strandis protocol fixtures and schema (v1)

This directory is the frozen, shared, machine-readable v1 contract supplement to
[`docs/PROTOCOL.md`](../docs/PROTOCOL.md). Rust and Kotlin/Android test suites MUST consume these
exact files; do not fork, re-order, or hand-copy them into language-specific test data. Tests should
read them from the repository (or copy them byte-for-byte into test resources at build time) and
assert both valid and invalid cases against the same expectations.

All data here is synthetic. No real certificates, passwords, fingerprints, host names, or user data
are present. Changing any fixture or the key map requires a protocol version/fixture version change
and coordinated updates in both test suites.

## Files

| File | Contents |
| --- | --- |
| `keymap.json` | Versioned W3C `code` → Windows virtual-key (`vk`, decimal) and `extended` flag map. |
| `schema/strandis-v1.schema.json` | JSON Schema draft 2020-12 for known v1 JSON messages and input events. |
| `golden/messages.json` | Valid v1 JSON message objects with `direction` and `phase` metadata. |
| `golden/frames.json` | Exact framed wire bytes as lowercase hex for selected JSON and VIDEO_CHUNK messages, plus invalid frames. |
| `golden/video_chunks.json` | Valid VIDEO_CHUNK sequences, header boundary vectors, and invalid chunk cases. |
| `golden/safety_codes.json` | Synthetic SHA-256 fingerprints → expected safety codes. |
| `golden/invites.json` | Valid and invalid invite strings with parsed expectations or rejection reasons. |

## Common envelope

Every fixture file has `fixtureVersion` (currently `1`) and `protocolVersion` (currently `1`),
except `keymap.json` (which has top-level `version` and `protocolVersion`) and the JSON Schema
(which uses draft 2020-12 `$schema`/`$defs`). All files are UTF-8 JSON without BOM. Hex strings are
lowercase unless explicitly stated; fingerprint hex is always lowercase, safety codes uppercase.

## `keymap.json`

Top-level object: `version`, `protocolVersion`, `description`, `notes`, `count`, `keys`.
`keys` is an array of `{ "code": string, "vk": integer, "extended": boolean }` with unique `code`
values. `vk` is a decimal Windows virtual-key code (`1..=255`). `extended=true` means keyboard
injection sets `KEYEVENTF_EXTENDEDKEY`. There are **87** entries.

* Scan codes are not part of the contract. Hosts inject with the VK and the extended flag (plus
  `KEYEVENTF_KEYUP` on release), not with a scan code.
* `Pause` (`vk=19`) has `extended=false`: the Pause key uses the E1 scan-code prefix, which has no
  `SendInput` extended flag; hosts must inject Pause by VK, not by scan code.
* `PrintScreen` (`vk=44`) has `extended=true`.
* A key `code` absent from this table is ignored by a v1 host (no key injected, no error).

## `schema/strandis-v1.schema.json`

Draft 2020-12 schema. Root `oneOf` accepts any known v1 message in either direction; `$defs`
contains `clientMessage`, `serverMessage`, and every message/event definition.

* Every object sets `additionalProperties: true` (unknown fields are ignored).
* The schema covers **known v1 messages and known input event tags only**. Per the protocol,
  unknown post-auth message types and unknown input `event` tags are ignored and are not schema
  errors in implementations; schema validators will not match them.
* Optional fields may be omitted or `null`; senders omit absent fields. `authErr.retryAfterMs` is
  required and non-null when `code` is `locked` (and must be omitted or `null` for every other
  `code`).
* JSON Schema `maxLength` counts Unicode code points. `password` (256 UTF-8 bytes) and `text`
  (1024 UTF-8 bytes) carry `x-maxUtf8Bytes` annotations; implementations MUST enforce the UTF-8
  byte limits. `input` carries `x-maxFramePayloadBytes: 4096` because whole-frame byte length is a
  framing limit, not expressible in JSON Schema.
* `uint64` fields are declared up to `18446744073709551615`; tests and implementations MUST decode
  them as unsigned 64-bit integers, never via floating point.

## `golden/messages.json`

`messages` is an array of **44** valid entries:
`{ "name": string, "direction": "client->server" | "server->client", "phase": "pre-auth" | "post-auth", "message": object }`.
`phase` is `pre-auth` until `authOk` has been sent/received (so `hello`, `auth`, `approvalPending`,
`authErr` are `pre-auth`; `authOk` and all later messages are `post-auth`). Tests must:

1. Validate every `message` against the schema (direction is metadata for endpoint dispatch tests).
2. Round-trip every `message` through their serializer/deserializer without losing required fields.
3. Drive synthetic host/client state machines with the handshake and message examples, including all
   `authErr` codes and all `streamState` states.

`frames.json` carries exact wire bytes for selected message names; those JSON payloads are the
compact UTF-8 serialization of the corresponding `message` in this file. For general serialization
tests compare parsed JSON semantically, not key order or whitespace. `frames.json` bytes are exact.

## `golden/frames.json`

`frames` is an array of **14** valid framed messages:
`{ "name", "direction", "kind", "payloadLength", "frameHex", "payloadHex" }` (JSON entries also have
`messageName`; VIDEO_CHUNK entries have `chunk`). `invalidFrames` has **8** entries with `frameHex`
and `reason`. The frame header is always 5 bytes: `kind:u8 || payloadLength:u32 big-endian`;
`payloadLength` excludes the header. Tests should decode `frameHex` byte-for-byte, check the
big-endian length (including the >255-byte `input_batch_64_pointerMoves` example), and verify the
reassembled payload matches `payloadHex` (and for JSON, the linked `messages.json` entry).

`invalidFrames` are rejected with `protocolError` and no application response beyond the optional
pre-close error frame (`authErr` pre-auth, `error` post-auth). `json_payload_too_large_pre_auth_header_only`
is both over the pre-auth limit and truncated; it must be rejected before allocating the declared
payload. `video_client_to_server_kind_2` is a valid server frame deliberately sent in the wrong
direction. `reserved_kind_3_*` and `reserved_kind_4_*` are reserved for v1.1 and MUST be rejected by
v1.

## `golden/video_chunks.json`

* `valid`: **4** chunk sequences. Each has `chunks` with `frameId`, `offset`, `totalLen`, `flags`,
  `dataHex`, `dataLength`; `expected` lists `completedFrameIds`, `completedHex` (concatenated JPEG
  data of completed frames), and `droppedFrameIds`. `first_resets_incomplete_frame` verifies that a
  new `FIRST` discards the partial frame.
* `headerVectors`: **4** standalone 13-byte header encodings with `headerHex`, `dataLength`,
  `payloadLength`, `frameLength`. They verify big-endian field encoding and exact boundary sizes
  (minimum payload 14, maximum payload 16379, maximum total frame 16384).
* `invalid`: **16** chunk sequences expected to produce `protocolError`, each with `reason`.
* `dataHex: null` means the chunk data is `dataLength` synthetic `0x00` bytes (used only for
  length-boundary cases); when `dataHex` is a string, `dataLength` equals its byte count.

`flags`: `FIRST=0x01`, `LAST=0x02`; valid values are `0`, `1`, `2`, `3` only. A single-chunk frame
uses `3`. `totalLen` is 1..=2,097,152; data length per chunk is 1..=16,366; payload length is
14..=16,379; whole frame is 5+payload and must be ≤16,384 bytes. An incomplete frame at EOF or
replaced by a new `FIRST` is dropped, not a protocol error; the listed invalid cases are protocol
errors.

## `golden/safety_codes.json`

`vectors` has **4** entries `{ "name", "fingerprint", "safetyCode" }`. `fingerprint` is a synthetic
64-character lowercase hex SHA-256 value (32 bytes). `safetyCode` is derived from the first 8 bytes
(16 hex characters): uppercase, grouped `XXXX-XXXX-XXXX-XXXX` (three literal hyphens). Tests must
derive the safety code from the fingerprint; they must not treat the fingerprint as a real
certificate hash. Vectors cover leading zeros, all-zero bytes, uppercase grouping, and all hex
digits.

## `golden/invites.json`

* `valid`: **9** entries `{ "name", "invite", "expected": { "host", "port", "fp" } }`. `expected.host`
  is normalized: IPv4 dotted decimal, IPv6 canonical lowercase RFC 5952 without brackets, or DNS
  hostname lowercased. `port` is an integer 1..=65535; `fp` is the 64-character lowercase
  fingerprint. Valid vectors cover IPv4, hostname normalization, single-label hostname, IPv6
  (loopback, documentation prefix, uppercase input normalization), minimum/maximum port, and
  loopback IPv4.
* `invalid`: **39** entries `{ "name", "invite", "reason" }`. Reasons are informative labels for the
  first failing rule in this precedence order:
  1. `tooLong`: UTF-8/byte length >512.
  2. `invalidCharacter`: any byte outside printable ASCII `0x21..=0x7E` (spaces, controls, newlines;
     callers may trim clipboard whitespace before invoking the strict parser).
  3. `wrongScheme`: string does not start with exact lowercase `strandis://`.
  4. `fragment`: `#` anywhere.
  5. `invalidPath`: `/` before `?` or non-empty path (including trailing `/`).
  6. `invalidHost` / `userInfo` / `missingPort` / `invalidPort`: authority parsing (`@` is
     `userInfo`; host syntax; port rules).
  7. `missingFingerprint` / `malformedQuery` / `unknownParameter` / `duplicateParameter` /
     `invalidFingerprint`: query must be exactly one `fp=<64 lowercase hex>` parameter.
  Implementations need only produce a rejection; the `reason` string is not sent on the wire.

## Test consumption rules (Rust and Kotlin)

* Both test suites load every JSON file and assert all `valid`/`messages`/`frames`/`vectors` cases
  and all invalid cases. Invalid cases are part of the contract.
* Framing tests parse `frames.json` hex directly, never by re-encoding from objects.
* Schema tests validate all `messages.json` entries against `strandis-v1.schema.json`; additionally
  enforce byte limits and `uint64` decoding in language-level tests.
* Handshake/auth/limiter/state-machine tests use the fixture names as test identifiers so failures
  are traceable across Rust and Kotlin.
* The key map is data: Rust and Kotlin implementations load/copy `keymap.json` (or generated code
  asserted byte-for-byte equivalent to it) and test all 87 entries, including extended flags and
  Pause/PrintScreen notes.
* Fixtures are frozen for v1. Do not regenerate or reformat while adding implementation code.
* See `docs/PROTOCOL.md` for the normative rules; this README describes fixture structure only.
