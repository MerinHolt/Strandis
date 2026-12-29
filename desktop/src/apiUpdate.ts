// GitHub auto-update IPC commands shared with the Tauri shell.

import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

export interface UpdateInfo {
  currentVersion: string;
  latestVersion: string | null;
  available: boolean;
  notes: string | null;
  publishedAt: string | null;
  repository: string;
}

export interface UpdateProgress {
  downloadedBytes: number;
  totalBytes: number | null;
}

export function updateCheck(): Promise<UpdateInfo> {
  return invoke<UpdateInfo>('update_check');
}

export function updateInstall(): Promise<void> {
  return invoke<void>('update_install');
}

export function subscribeUpdateProgress(handler: (progress: UpdateProgress) => void): Promise<() => void> {
  return listen<UpdateProgress>('strandis://update-progress', (event) => {
    handler(event.payload);
  });
}
