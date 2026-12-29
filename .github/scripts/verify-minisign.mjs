#!/usr/bin/env node
// Verify Tauri updater artifacts against the minisign public key embedded in
// desktop/src-tauri/tauri.conf.json. Uses only Node.js built-in modules.
//
// Defense in depth: the embedded minisign public key must also match a pinned
// fingerprint and key id below. Changing both the signing key and the embedded
// public key in tauri.conf.json therefore fails verification until this pin is
// updated deliberately. EXPECTED_MINISIGN_PUBKEY_SHA256 is optional and may
// only repeat the pinned value; it cannot override it.

import { createHash, createPublicKey, timingSafeEqual, verify } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';

const ED25519_SPKI_PREFIX = Buffer.from('302a300506032b6570032100', 'hex');
const MINISIGN_PUBKEY_ALG = 'Ed';
const MINISIGN_SIG_ALGS = new Set(['Ed', 'ED']);
const UNTRUSTED_PREFIX = 'untrusted comment: ';
const TRUSTED_PREFIX = 'trusted comment: ';
const INSTALLER_NAME_PATTERN = /^(0|[1-9][0-9]{0,3})\.(0|[1-9][0-9]{0,2})\.(0|[1-9][0-9]{0,2})$/;

// SHA-256 of the 42-byte decoded minisign public key blob.
const PINNED_PUBKEY_SHA256 = 'c3137dd365acfd3ff9c752e208be995aebe914c1da7e93fcc6b79da8755a63e9';
// Minisign key id as shown in the public key comment (big-endian hex).
const PINNED_KEY_ID_HEX = '118e9ecee1b9dfe0';

function parseArgs(argv) {
  const options = {};
  for (let index = 0; index < argv.length; index++) {
    const flag = argv[index];
    if (flag === '--help' || flag === '-h') {
      options.help = true;
      continue;
    }
    if (flag === '--check-pubkey') {
      options['check-pubkey'] = true;
      continue;
    }
    if (!['--version', '--stage-dir', '--config'].includes(flag)) {
      throw new Error(`Unknown argument: ${flag}`);
    }
    const value = argv[index + 1];
    if (value === undefined || value.startsWith('--')) {
      throw new Error(`Missing value for ${flag}`);
    }
    options[flag.slice(2)] = value;
    index++;
  }
  return options;
}

function decodeBase64Strict(value, label) {
  const compact = String(value).trim();
  if (compact.length === 0 || compact.length % 4 !== 0 || !/^[A-Za-z0-9+/]+={0,2}$/.test(compact)) {
    throw new Error(`${label}: value is not valid base64`);
  }
  const buffer = Buffer.from(compact, 'base64');
  if (buffer.toString('base64') !== compact) {
    throw new Error(`${label}: value is not canonical base64`);
  }
  return buffer;
}

function loadPublicKey(pubkeyField) {
  if (typeof pubkeyField !== 'string' || pubkeyField.trim() === '') {
    throw new Error('tauri.conf.json: plugins.updater.pubkey is missing or empty');
  }
  const outer = decodeBase64Strict(pubkeyField, 'plugins.updater.pubkey');
  let blob;
  if (outer.length === 42) {
    blob = outer;
  } else {
    const text = outer.toString('utf8').replace(/\r\n/g, '\n').trimEnd();
    const lines = text.split('\n');
    if (lines.length !== 2 || !lines[0].startsWith(UNTRUSTED_PREFIX)) {
      throw new Error('plugins.updater.pubkey: malformed minisign public key text');
    }
    blob = decodeBase64Strict(lines[1], 'plugins.updater.pubkey key line');
  }
  if (blob.length !== 42) {
    throw new Error(`plugins.updater.pubkey: expected 42-byte minisign key, got ${blob.length} bytes`);
  }
  const alg = blob.subarray(0, 2).toString('latin1');
  if (alg !== MINISIGN_PUBKEY_ALG) {
    throw new Error(`plugins.updater.pubkey: unexpected algorithm '${alg}'`);
  }
  const keyId = blob.subarray(2, 10);
  const rawPublicKey = blob.subarray(10, 42);
  const spki = Buffer.concat([ED25519_SPKI_PREFIX, rawPublicKey]);
  const publicKey = createPublicKey({ key: spki, format: 'der', type: 'spki' });
  return {
    keyId,
    keyIdHex: keyId.toString('hex'),
    keyIdDisplayHex: Buffer.from(keyId).reverse().toString('hex'),
    pubkeySha256: createHash('sha256').update(blob).digest('hex'),
    publicKey,
  };
}

function assertPinnedPublicKey(publicKeyInfo) {
  const override = (process.env.EXPECTED_MINISIGN_PUBKEY_SHA256 ?? '').trim().toLowerCase();
  if (override !== '' && override !== PINNED_PUBKEY_SHA256) {
    throw new Error(
      `EXPECTED_MINISIGN_PUBKEY_SHA256 '${override}' does not match pinned minisign public key sha256:${PINNED_PUBKEY_SHA256}`,
    );
  }
  if (publicKeyInfo.pubkeySha256 !== PINNED_PUBKEY_SHA256) {
    throw new Error(
      `unexpected minisign public key: sha256:${publicKeyInfo.pubkeySha256} (key id ${publicKeyInfo.keyIdDisplayHex}) does not match pinned sha256:${PINNED_PUBKEY_SHA256} (key id ${PINNED_KEY_ID_HEX})`,
    );
  }
  if (publicKeyInfo.keyIdDisplayHex !== PINNED_KEY_ID_HEX) {
    throw new Error(
      `unexpected minisign key id ${publicKeyInfo.keyIdDisplayHex}; expected pinned key id ${PINNED_KEY_ID_HEX}`,
    );
  }
}

function canonicalizeSignature(value, label) {
  if (typeof value !== 'string' || value.trim() === '') {
    throw new Error(`${label}: signature is missing or empty`);
  }
  const trimmed = value.trim();
  if (trimmed.startsWith(UNTRUSTED_PREFIX)) {
    return trimmed.replace(/\r\n/g, '\n');
  }
  // Tauri v2 stores the .sig file and latest.json signature as base64 of the
  // full minisign signature text; raw minisign text is accepted as well.
  const decoded = decodeBase64Strict(trimmed, label);
  const text = decoded.toString('utf8').replace(/\r\n/g, '\n').trimEnd();
  if (!text.startsWith(UNTRUSTED_PREFIX)) {
    throw new Error(`${label}: not a minisign signature`);
  }
  return text;
}

function parseSignature(text, label) {
  const lines = text.split('\n');
  if (lines.length !== 4) {
    throw new Error(`${label}: expected 4 minisign lines, got ${lines.length}`);
  }
  if (!lines[0].startsWith(UNTRUSTED_PREFIX)) {
    throw new Error(`${label}: missing untrusted comment line`);
  }
  const blob = decodeBase64Strict(lines[1], `${label} signature line`);
  if (blob.length !== 74) {
    throw new Error(`${label}: signature blob must be 74 bytes, got ${blob.length}`);
  }
  const alg = blob.subarray(0, 2).toString('latin1');
  if (!MINISIGN_SIG_ALGS.has(alg)) {
    throw new Error(`${label}: unsupported signature algorithm '${alg}'`);
  }
  if (!lines[2].startsWith(TRUSTED_PREFIX)) {
    throw new Error(`${label}: missing trusted comment line`);
  }
  const trustedComment = lines[2].slice(TRUSTED_PREFIX.length);
  const globalSignature = decodeBase64Strict(lines[3], `${label} global signature line`);
  if (globalSignature.length !== 64) {
    throw new Error(`${label}: global signature must be 64 bytes, got ${globalSignature.length}`);
  }
  return {
    alg,
    keyId: blob.subarray(2, 10),
    signature: blob.subarray(10, 74),
    trustedComment,
    globalSignature,
  };
}

function verifyMinisign(parsed, data, publicKeyInfo, label) {
  if (!timingSafeEqual(parsed.keyId, publicKeyInfo.keyId)) {
    const keyIdHex = parsed.keyId.toString('hex');
    throw new Error(
      `${label}: signature key id ${keyIdHex} does not match configured key id ${publicKeyInfo.keyIdHex}`,
    );
  }
  // Minisign "ED" signatures sign the BLAKE2b-512 digest (Tauri default);
  // legacy "Ed" signatures sign the raw file bytes.
  const payload = parsed.alg === 'ED'
    ? createHash('blake2b512').update(data).digest()
    : data;
  if (!verify(null, payload, publicKeyInfo.publicKey, parsed.signature)) {
    throw new Error(`${label}: Ed25519 signature does not match installer bytes`);
  }
  const globalMessage = Buffer.concat([
    parsed.signature,
    Buffer.from(parsed.trustedComment, 'utf8'),
  ]);
  if (!verify(null, globalMessage, publicKeyInfo.publicKey, parsed.globalSignature)) {
    throw new Error(`${label}: global signature over trusted comment is invalid`);
  }
}

function main() {
  const args = parseArgs(process.argv.slice(2));
  if (args.help) {
    console.log(
      'Usage: node .github/scripts/verify-minisign.mjs [--version X.Y.Z] [--stage-dir DIR] [--config FILE] [--check-pubkey]',
    );
    return;
  }
  const configPath = (
    args.config ?? process.env.TAURI_CONFIG ?? 'desktop/src-tauri/tauri.conf.json'
  ).trim();
  const config = JSON.parse(readFileSync(configPath, 'utf8'));
  const publicKeyInfo = loadPublicKey(config?.plugins?.updater?.pubkey);
  assertPinnedPublicKey(publicKeyInfo);
  if (args['check-pubkey']) {
    console.log(
      `PASS: ${configPath} updater minisign public key matches pinned sha256:${publicKeyInfo.pubkeySha256} (key id ${publicKeyInfo.keyIdDisplayHex})`,
    );
    return;
  }
  const version = (args.version ?? process.env.VERSION ?? '').trim();
  if (version === '') {
    throw new Error('version is required (--version or VERSION env)');
  }
  if (!INSTALLER_NAME_PATTERN.test(version)) {
    throw new Error(`invalid version '${version}'`);
  }
  const stageDir = (args['stage-dir'] ?? process.env.STAGE_DIR ?? 'desktop-release').trim();

  const installerName = `Strandis_${version}_x64-setup.exe`;
  const installerPath = join(stageDir, installerName);
  const sigPath = `${installerPath}.sig`;
  const latestPath = join(stageDir, 'latest.json');

  const installer = readFileSync(installerPath);
  if (installer.length === 0) {
    throw new Error(`${installerPath}: installer is empty`);
  }

  const sigText = canonicalizeSignature(readFileSync(sigPath, 'utf8'), sigPath);
  const sigParsed = parseSignature(sigText, sigPath);
  verifyMinisign(sigParsed, installer, publicKeyInfo, sigPath);

  const latest = JSON.parse(readFileSync(latestPath, 'utf8'));
  if (latest.version !== version) {
    throw new Error(`${latestPath}: version '${latest.version}' does not match '${version}'`);
  }
  const platform = latest?.platforms?.['windows-x86_64'];
  if (!platform || typeof platform.signature !== 'string') {
    throw new Error(`${latestPath}: platforms.windows-x86_64.signature is missing`);
  }
  const latestLabel = `${latestPath} platforms.windows-x86_64.signature`;
  const latestText = canonicalizeSignature(platform.signature, latestLabel);
  const latestParsed = parseSignature(latestText, latestLabel);
  verifyMinisign(latestParsed, installer, publicKeyInfo, latestLabel);

  if (
    !sigParsed.signature.equals(latestParsed.signature) ||
    !sigParsed.globalSignature.equals(latestParsed.globalSignature) ||
    sigParsed.trustedComment !== latestParsed.trustedComment
  ) {
    throw new Error(`${latestPath}: signature does not match ${installerName}.sig`);
  }

  console.log(
    `PASS: ${installerName} (${installer.length} bytes) matches minisign key ${publicKeyInfo.keyIdDisplayHex}`,
  );
  console.log(
    `PASS: ${installerName}.sig and latest.json signature verified (alg=${sigParsed.alg})`,
  );
}

try {
  main();
} catch (error) {
  console.error(`FAIL: ${error instanceof Error ? error.message : String(error)}`);
  process.exit(1);
}
