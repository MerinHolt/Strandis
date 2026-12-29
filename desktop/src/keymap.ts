// W3C UI Events `code` names accepted by protocol v1 (87 entries from
// protocol/keymap.json). Unknown codes are ignored by v1 hosts.

export const KEY_CODES = [
  'KeyA', 'KeyB', 'KeyC', 'KeyD', 'KeyE', 'KeyF', 'KeyG', 'KeyH',
  'KeyI', 'KeyJ', 'KeyK', 'KeyL', 'KeyM', 'KeyN', 'KeyO', 'KeyP',
  'KeyQ', 'KeyR', 'KeyS', 'KeyT', 'KeyU', 'KeyV', 'KeyW', 'KeyX',
  'KeyY', 'KeyZ', 'Digit0', 'Digit1', 'Digit2', 'Digit3', 'Digit4', 'Digit5',
  'Digit6', 'Digit7', 'Digit8', 'Digit9', 'Backquote', 'Minus', 'Equal', 'BracketLeft',
  'BracketRight', 'Backslash', 'Semicolon', 'Quote', 'Comma', 'Period', 'Slash', 'Enter',
  'Escape', 'Tab', 'Backspace', 'Delete', 'Insert', 'Home', 'End', 'PageUp',
  'PageDown', 'ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight', 'Space', 'ShiftLeft', 'ShiftRight',
  'ControlLeft', 'ControlRight', 'AltLeft', 'AltRight', 'MetaLeft', 'MetaRight', 'F1', 'F2',
  'F3', 'F4', 'F5', 'F6', 'F7', 'F8', 'F9', 'F10',
  'F11', 'F12', 'CapsLock', 'NumLock', 'ScrollLock', 'Pause', 'PrintScreen',
] as const;

export type SupportedKeyCode = (typeof KEY_CODES)[number];

const SUPPORTED = new Set<string>(KEY_CODES);

export function isSupportedKeyCode(code: string): code is SupportedKeyCode {
  return SUPPORTED.has(code);
}

const UTF8 = new TextEncoder();
const MAX_TEXT_EVENT_BYTES = 1024;

/**
 * Split arbitrary Unicode text into chunks of at most 1024 UTF-8 bytes
 * without breaking code points or surrogate pairs.
 */
export function splitUtf8Text(text: string, maxBytes = MAX_TEXT_EVENT_BYTES): string[] {
  if (text.length === 0) return [];
  const chunks: string[] = [];
  let current = '';
  let currentBytes = 0;
  for (const symbol of text) {
    const size = UTF8.encode(symbol).length;
    if (currentBytes + size > maxBytes && current.length > 0) {
      chunks.push(current);
      current = '';
      currentBytes = 0;
    }
    if (size > maxBytes) continue;
    current += symbol;
    currentBytes += size;
  }
  if (current.length > 0) chunks.push(current);
  return chunks;
}

export function utf8ByteLength(text: string): number {
  return UTF8.encode(text).length;
}
