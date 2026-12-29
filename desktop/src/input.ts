// Pure helpers for translating DOM input into protocol v1 input events.

import type { InputEvent, StrandisError } from './api';
import { clamp, clamp16 } from './format';
import { splitUtf8Text } from './keymap';
import { sendInputEvents } from './actions';

export type PointerButtonName = 'left' | 'right' | 'middle';

export function mapPointerButton(button: number): PointerButtonName | null {
  switch (button) {
    case 0:
      return 'left';
    case 1:
      return 'middle';
    case 2:
      return 'right';
    default:
      return null;
  }
}

/** Convert a 0..1 fraction of the frame to the protocol's u16 coordinate space. */
export function pointerCoord(fraction: number): number {
  if (!Number.isFinite(fraction)) return 0;
  return clamp16(Math.round(clamp(fraction, 0, 1) * 65535));
}

/** Wheel notches: sign(delta) * 120, clamped to +-1200. */
export function wheelDelta(delta: number): number {
  if (!Number.isFinite(delta) || delta === 0) return 0;
  return clamp(Math.sign(delta) * 120, -1200, 1200);
}

/** Split arbitrary text into protocol `text` events of at most 1024 UTF-8 bytes each. */
export function textEvents(text: string): InputEvent[] {
  return splitUtf8Text(text).map((chunk) => ({ event: 'text', text: chunk }));
}

export async function sendText(text: string): Promise<StrandisError | null> {
  const events = textEvents(text);
  for (const event of events) {
    const error = await sendInputEvents([event]);
    if (error) return error;
  }
  return null;
}
