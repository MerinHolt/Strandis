// Pure formatting and validation helpers (no UI strings except returned technical values).

import type { SavedHost } from './api';
import { isFingerprint } from './invite';

const FINGERPRINT_PATTERN = /^[0-9a-f]{64}$/;
const IPV4_PATTERN = /^(?:\d{1,3}\.){3}\d{1,3}$/;

/** First 8 bytes (16 hex chars) of the SHA-256 fingerprint, uppercase, 4x4 groups. */
export function safetyCodeFromPin(pin: string | null | undefined): string | null {
  if (typeof pin !== 'string' || !FINGERPRINT_PATTERN.test(pin)) return null;
  const hex = pin.slice(0, 16).toUpperCase();
  return `${hex.slice(0, 4)}-${hex.slice(4, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}`;
}

export function formatSafetyCode(code: string | null | undefined): string {
  if (typeof code !== 'string' || code.length === 0) return '—';
  const upper = code.toUpperCase();
  if (/^[0-9A-F]{16}$/.test(upper)) {
    return `${upper.slice(0, 4)}-${upper.slice(4, 8)}-${upper.slice(8, 12)}-${upper.slice(12, 16)}`;
  }
  return upper;
}

export function formatHostForUrl(host: string): string {
  if (host.includes(':') && !(host.startsWith('[') && host.endsWith(']'))) {
    return `[${host}]`;
  }
  return host;
}

export function formatHostPort(host: string | null | undefined, port: number | null | undefined): string {
  if (!host) return '—';
  if (port === null || port === undefined) return host;
  return `${formatHostForUrl(host)}:${port}`;
}

export function buildInvite(host: string, port: number, pin: string): string | null {
  if (!FINGERPRINT_PATTERN.test(pin)) return null;
  if (!Number.isInteger(port) || port < 1 || port > 65535) return null;
  const normalizedHost = host.trim();
  if (normalizedHost.length === 0) return null;
  return `strandis://${formatHostForUrl(normalizedHost)}:${port}?fp=${pin}`;
}

/** Prefer the first non-loopback, non-link-local IPv4, then any non-loopback, then the first one. */
export function pickPrimaryAddress(addresses: readonly string[]): string | null {
  const usable = addresses.map((address) => address.trim()).filter((address) => address.length > 0);
  if (usable.length === 0) return null;
  const lanIpv4 = usable.find(
    (address) =>
      IPV4_PATTERN.test(address) && !address.startsWith('127.') && !address.startsWith('169.254.'),
  );
  if (lanIpv4 !== undefined) return lanIpv4;
  const nonLoopback = usable.find((address) => address !== '::1' && !address.startsWith('127.'));
  return nonLoopback ?? usable[0] ?? null;
}

export function isTrustedSavedHost(host: SavedHost): boolean {
  return isFingerprint(host.pin) && safetyCodeFromPin(host.pin) !== null;
}

export function savedHostSafetyCode(host: SavedHost): string | null {
  return safetyCodeFromPin(host.pin) ?? (host.safetyCode.length > 0 ? formatSafetyCode(host.safetyCode) : null);
}

export function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value));
}

export function clamp16(value: number): number {
  return clamp(Math.round(value), 0, 65535);
}

export function isValidPort(value: number): boolean {
  return Number.isInteger(value) && value >= 1 && value <= 65535;
}

/** Host display name: 1..64 Unicode scalar values, no control characters. */
export function isValidHostName(value: string): boolean {
  const scalars = [...value];
  if (scalars.length < 1 || scalars.length > 64) return false;
  return scalars.every((symbol) => {
    const code = symbol.codePointAt(0) ?? 0;
    return code > 0x1f && code !== 0x7f;
  });
}

export function retrySeconds(retryAfterMs: number | null | undefined): number {
  if (typeof retryAfterMs !== 'number' || !Number.isFinite(retryAfterMs) || retryAfterMs <= 0) return 0;
  return Math.ceil(retryAfterMs / 1000);
}

const DATE_TIME_FORMAT = new Intl.DateTimeFormat('ru-RU', {
  day: '2-digit',
  month: '2-digit',
  year: 'numeric',
  hour: '2-digit',
  minute: '2-digit',
});

export function formatTimestamp(value: string | null | undefined): string {
  if (!value) return '—';
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return value;
  return DATE_TIME_FORMAT.format(date);
}
