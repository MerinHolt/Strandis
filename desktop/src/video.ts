// Raw video frame decoding helpers for the Tauri channel payloads.

import type { VideoRaw } from './api';

export interface StreamStats {
  rxFps: number;
  dropped: number;
  received: number;
  hasFrame: boolean;
  width: number;
  height: number;
}

export interface VideoFrameSlice {
  timestamp: number;
  jpeg: Uint8Array;
}

function rawToBytes(raw: VideoRaw): Uint8Array | null {
  if (raw instanceof ArrayBuffer) return new Uint8Array(raw);
  if (ArrayBuffer.isView(raw)) return new Uint8Array(raw.buffer, raw.byteOffset, raw.byteLength);
  if (Array.isArray(raw)) {
    const out = new Uint8Array(raw.length);
    for (let index = 0; index < raw.length; index += 1) {
      const value = raw[index];
      if (typeof value !== 'number' || !Number.isFinite(value)) return null;
      out[index] = value & 0xff;
    }
    return out;
  }
  return null;
}

/**
 * Strip the 8-byte little-endian u64 send timestamp (microseconds) and return
 * the JPEG payload. Returns null for non-binary or truncated messages.
 */
export function parseVideoFrame(raw: VideoRaw): VideoFrameSlice | null {
  const bytes = rawToBytes(raw);
  if (!bytes || bytes.byteLength <= 8) return null;
  const view = new DataView(bytes.buffer, bytes.byteOffset, 8);
  const low = view.getUint32(0, true);
  const high = view.getUint32(4, true);
  const timestamp = high * 4294967296 + low;
  return { timestamp, jpeg: bytes.subarray(8) };
}

/** Aspect-fit the decoded frame inside the stage without upscaling past 100% CSS pixels. */
export function fitCanvasSize(
  stageWidth: number,
  stageHeight: number,
  frameWidth: number,
  frameHeight: number,
): { width: number; height: number } {
  if (stageWidth <= 0 || stageHeight <= 0 || frameWidth <= 0 || frameHeight <= 0) {
    return { width: 0, height: 0 };
  }
  const scale = Math.min(stageWidth / frameWidth, stageHeight / frameHeight);
  return {
    width: Math.max(1, Math.floor(frameWidth * scale)),
    height: Math.max(1, Math.floor(frameHeight * scale)),
  };
}
