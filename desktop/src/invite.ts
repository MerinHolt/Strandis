// Strict invite parser mirroring protocol v1:
// strandis://<host>:<port>?fp=<64 lowercase hex>, UTF-8 length <= 512 bytes.

export type InviteRejectReason =
  | 'tooLong'
  | 'invalidCharacter'
  | 'wrongScheme'
  | 'fragment'
  | 'invalidPath'
  | 'userInfo'
  | 'invalidHost'
  | 'missingPort'
  | 'invalidPort'
  | 'missingFingerprint'
  | 'malformedQuery'
  | 'unknownParameter'
  | 'duplicateParameter'
  | 'invalidFingerprint';

export interface ParsedInvite {
  host: string;
  port: number;
  fp: string;
}

export type InviteParseResult =
  | { ok: true; value: ParsedInvite }
  | { ok: false; reason: InviteRejectReason };

const SCHEME = 'strandis://';
const MAX_INVITE_BYTES = 512;
const UTF8 = new TextEncoder();
const FINGERPRINT_PATTERN = /^[0-9a-f]{64}$/;
const HOST_LABEL_PATTERN = /^[A-Za-z0-9](?:[A-Za-z0-9-]{0,61}[A-Za-z0-9])?$/;

function fail(reason: InviteRejectReason): InviteParseResult {
  return { ok: false, reason };
}

export function isFingerprint(value: string): boolean {
  return FINGERPRINT_PATTERN.test(value);
}

function normalizeIpv4(raw: string): string | null {
  const parts = raw.split('.');
  if (parts.length !== 4) return null;
  const octets: number[] = [];
  for (const part of parts) {
    if (!/^(0|[1-9][0-9]{0,2})$/.test(part)) return null;
    const octet = Number(part);
    if (octet > 255) return null;
    octets.push(octet);
  }
  return octets.join('.');
}

function normalizeHostname(raw: string): string | null {
  if (raw.length === 0 || raw.length > 253) return null;
  const labels = raw.split('.');
  for (const label of labels) {
    if (!HOST_LABEL_PATTERN.test(label)) return null;
  }
  return labels.map((label) => label.toLowerCase()).join('.');
}

function formatIpv6Groups(groups: number[]): string {
  let bestStart = -1;
  let bestLength = 0;
  let runStart = -1;
  for (let index = 0; index <= groups.length; index += 1) {
    const isZero = index < groups.length && groups[index] === 0;
    if (isZero && runStart === -1) runStart = index;
    if (!isZero && runStart !== -1) {
      const length = index - runStart;
      if (length > bestLength) {
        bestStart = runStart;
        bestLength = length;
      }
      runStart = -1;
    }
  }
  const hex = groups.map((group) => group.toString(16));
  if (bestLength < 2) return hex.join(':');
  const left = hex.slice(0, bestStart).join(':');
  const right = hex.slice(bestStart + bestLength).join(':');
  return `${left}::${right}`;
}

function canonicalizeIpv6(raw: string): string | null {
  if (raw.length < 2) return null;
  let text = raw;
  if (text.includes('.')) {
    const lastColon = text.lastIndexOf(':');
    if (lastColon < 0) return null;
    const ipv4 = normalizeIpv4(text.slice(lastColon + 1));
    if (ipv4 === null) return null;
    const octets = ipv4.split('.').map(Number);
    const high = ((octets[0] ?? 0) << 8) | (octets[1] ?? 0);
    const low = ((octets[2] ?? 0) << 8) | (octets[3] ?? 0);
    text = `${text.slice(0, lastColon + 1)}${high.toString(16)}:${low.toString(16)}`;
  }
  if (!/^[0-9A-Fa-f:]+$/.test(text)) return null;
  const firstDouble = text.indexOf('::');
  if (firstDouble !== -1 && text.indexOf('::', firstDouble + 1) !== -1) return null;
  const hasDouble = firstDouble !== -1;
  const pieces = hasDouble ? text.split('::') : [text, ''];
  const leftRaw = pieces[0] ?? '';
  const rightRaw = pieces[1] ?? '';
  const left = leftRaw.length > 0 ? leftRaw.split(':') : [];
  const right = hasDouble && rightRaw.length > 0 ? rightRaw.split(':') : [];
  const parseGroups = (items: string[]): number[] | null => {
    const result: number[] = [];
    for (const item of items) {
      if (!/^[0-9A-Fa-f]{1,4}$/.test(item)) return null;
      result.push(Number.parseInt(item, 16));
    }
    return result;
  };
  const leftGroups = parseGroups(left);
  const rightGroups = parseGroups(right);
  if (leftGroups === null || rightGroups === null) return null;
  if (hasDouble) {
    const missing = 8 - leftGroups.length - rightGroups.length;
    if (missing < 1) return null;
    const groups = [...leftGroups, ...new Array<number>(missing).fill(0), ...rightGroups];
    return formatIpv6Groups(groups);
  }
  if (leftGroups.length !== 8) return null;
  return formatIpv6Groups(leftGroups);
}

/**
 * Normalize a host typed manually. Accepts IPv4, DNS hostname, and IPv6
 * (with or without surrounding brackets). Returns null when invalid.
 */
export function normalizeHostInput(raw: string): string | null {
  const value = raw.trim();
  if (value.length === 0) return null;
  if (value.startsWith('[') || value.endsWith(']')) {
    if (!value.startsWith('[') || !value.endsWith(']')) return null;
    return canonicalizeIpv6(value.slice(1, -1));
  }
  if (/^[0-9.]+$/.test(value)) return normalizeIpv4(value);
  if (value.includes(':')) return canonicalizeIpv6(value);
  return normalizeHostname(value);
}

function parsePort(raw: string): number | null {
  if (!/^[1-9][0-9]{0,4}$/.test(raw)) return null;
  const port = Number(raw);
  return port >= 1 && port <= 65535 ? port : null;
}

function parseAuthority(
  authority: string,
): { ok: true; host: string; port: number } | { ok: false; reason: InviteRejectReason } {
  let hostRaw: string;
  let portRaw: string;
  if (authority.startsWith('[')) {
    const close = authority.indexOf(']');
    if (close === -1) return { ok: false, reason: 'invalidHost' };
    hostRaw = authority.slice(1, close);
    const tail = authority.slice(close + 1);
    if (tail.length === 0) return { ok: false, reason: 'missingPort' };
    if (!tail.startsWith(':')) return { ok: false, reason: 'invalidHost' };
    portRaw = tail.slice(1);
    const host = canonicalizeIpv6(hostRaw);
    if (host === null) return { ok: false, reason: 'invalidHost' };
    const port = parsePort(portRaw);
    if (port === null) return { ok: false, reason: 'invalidPort' };
    return { ok: true, host, port };
  }
  const colon = authority.lastIndexOf(':');
  if (colon === -1) return { ok: false, reason: 'missingPort' };
  hostRaw = authority.slice(0, colon);
  portRaw = authority.slice(colon + 1);
  if (hostRaw.length === 0 || hostRaw.includes(':')) return { ok: false, reason: 'invalidHost' };
  const host = /^[0-9.]+$/.test(hostRaw) ? normalizeIpv4(hostRaw) : normalizeHostname(hostRaw);
  if (host === null) return { ok: false, reason: 'invalidHost' };
  const port = parsePort(portRaw);
  if (port === null) return { ok: false, reason: 'invalidPort' };
  return { ok: true, host, port };
}

function parseQuery(query: string): { ok: true; fp: string } | { ok: false; reason: InviteRejectReason } {
  const segments = query.split('&');
  if (segments.some((segment) => segment.length === 0 || !segment.includes('='))) {
    return { ok: false, reason: 'malformedQuery' };
  }
  const pairs = segments.map((segment) => {
    const equals = segment.indexOf('=');
    return { key: segment.slice(0, equals), value: segment.slice(equals + 1) };
  });
  const fpPairs = pairs.filter((pair) => pair.key === 'fp');
  const hasUnknown = pairs.some((pair) => pair.key !== 'fp');
  if (fpPairs.length === 0) return { ok: false, reason: 'missingFingerprint' };
  if (fpPairs.length > 1 && !hasUnknown) return { ok: false, reason: 'duplicateParameter' };
  if (hasUnknown && fpPairs.length === 1) return { ok: false, reason: 'unknownParameter' };
  if (fpPairs.length > 1) return { ok: false, reason: 'duplicateParameter' };
  const fp = fpPairs[0]?.value ?? '';
  if (!isFingerprint(fp)) return { ok: false, reason: 'invalidFingerprint' };
  return { ok: true, fp };
}

export function parseInvite(raw: string): InviteParseResult {
  if (UTF8.encode(raw).length > MAX_INVITE_BYTES) return fail('tooLong');
  for (let index = 0; index < raw.length; index += 1) {
    const code = raw.charCodeAt(index);
    if (code < 0x21 || code > 0x7e) return fail('invalidCharacter');
  }
  if (!raw.startsWith(SCHEME)) return fail('wrongScheme');
  if (raw.includes('#')) return fail('fragment');
  const rest = raw.slice(SCHEME.length);
  const queryIndex = rest.indexOf('?');
  const authority = queryIndex === -1 ? rest : rest.slice(0, queryIndex);
  const query = queryIndex === -1 ? null : rest.slice(queryIndex + 1);
  if (authority.includes('/')) return fail('invalidPath');
  if (authority.includes('@')) return fail('userInfo');
  const parsedAuthority = parseAuthority(authority);
  if (!parsedAuthority.ok) return fail(parsedAuthority.reason);
  if (query === null || query.length === 0) return fail('missingFingerprint');
  const parsedQuery = parseQuery(query);
  if (!parsedQuery.ok) return fail(parsedQuery.reason);
  return {
    ok: true,
    value: { host: parsedAuthority.host, port: parsedAuthority.port, fp: parsedQuery.fp },
  };
}

const REASON_HINTS: Record<InviteRejectReason, string> = {
  tooLong: 'Приглашение слишком длинное (максимум 512 байт).',
  invalidCharacter: 'Приглашение содержит недопустимые символы: пробелы или переводы строк.',
  wrongScheme: 'Ссылка должна начинаться с strandis:// строчными буквами.',
  fragment: 'Фрагмент (#…) в приглашении не допускается.',
  invalidPath: 'Путь в приглашении не допускается — только хост, порт и параметр fp.',
  userInfo: 'Имя пользователя или пароль в ссылке не допускаются.',
  invalidHost: 'Некорректный адрес хоста.',
  missingPort: 'Не указан порт хоста.',
  invalidPort: 'Порт должен быть числом от 1 до 65535 без ведущих нулей.',
  missingFingerprint: 'В приглашении отсутствует отпечаток fp.',
  malformedQuery: 'Некорректные параметры приглашения.',
  unknownParameter: 'Допустим только параметр fp — пароли и другие параметры не передаются.',
  duplicateParameter: 'Параметр fp указан несколько раз.',
  invalidFingerprint: 'Отпечаток fp должен состоять из 64 шестнадцатеричных символов в нижнем регистре.',
};

export function inviteHint(reason: InviteRejectReason): string {
  return REASON_HINTS[reason];
}
