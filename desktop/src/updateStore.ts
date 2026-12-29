// Reactive state for desktop auto-updates (separate from store.ts to keep it small).

import { reactive } from 'vue';
import type { StrandisError, UpdateProgress } from './api';

export type UpdatePhase = 'idle' | 'checking' | 'upToDate' | 'available' | 'installing' | 'error';
export type UpdateErrorContext = 'check' | 'install';

export interface UpdateState {
  phase: UpdatePhase;
  available: boolean;
  currentVersion: string | null;
  latestVersion: string | null;
  notes: string | null;
  publishedAt: string | null;
  repository: string | null;
  progress: UpdateProgress | null;
  error: StrandisError | null;
  errorContext: UpdateErrorContext | null;
  lastCheckedAt: number | null;
  dismissedVersion: string | null;
}

export const updateState = reactive<UpdateState>({
  phase: 'idle',
  available: false,
  currentVersion: null,
  latestVersion: null,
  notes: null,
  publishedAt: null,
  repository: null,
  progress: null,
  error: null,
  errorContext: null,
  lastCheckedAt: null,
  dismissedVersion: null,
});

/** Banner is visible while an update is available (unless dismissed for that version) or installing. */
export function isUpdateBannerVisible(value: UpdateState): boolean {
  if (value.phase === 'installing') return true;
  if (!value.available || value.latestVersion === null) return false;
  if (value.phase === 'upToDate' || value.phase === 'idle') return false;
  return value.dismissedVersion !== value.latestVersion;
}

/** Returns a 0..100 percentage when total size is known, otherwise null (indeterminate). */
export function updateProgressPercent(progress: UpdateProgress | null | undefined): number | null {
  if (!progress || progress.totalBytes === null) return null;
  if (!Number.isFinite(progress.totalBytes) || progress.totalBytes <= 0) return null;
  if (!Number.isFinite(progress.downloadedBytes)) return null;
  const percent = Math.round((progress.downloadedBytes / progress.totalBytes) * 100);
  return Math.max(0, Math.min(100, percent));
}
