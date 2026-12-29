// Update check/install actions, progress listener and periodic auto-check scheduler.

import {
  extractError,
  subscribeUpdateProgress,
  updateCheck,
  updateInstall,
  type StrandisError,
  type UpdateInfo,
} from './api';
import type { Result } from './actions';
import { pushToast } from './store';
import { updateErrorText } from './updateErrors';
import { updateState } from './updateStore';

const INVALID_RESPONSE_MESSAGE = 'Update service returned an unexpected response.';
const AUTO_CHECK_DELAY_MS = 2000;
const AUTO_CHECK_INTERVAL_MS = 6 * 60 * 60 * 1000;

const MAX_NOTES_LENGTH = 4000;

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null;
}

/** Cap long release notes while avoiding a split surrogate pair at the cut point. */
function capNotes(value: string): string {
  if (value.length <= MAX_NOTES_LENGTH) return value;
  let cut = MAX_NOTES_LENGTH - 1;
  const lastCode = value.charCodeAt(cut - 1);
  if (lastCode >= 0xd800 && lastCode <= 0xdbff) cut -= 1;
  return `${value.slice(0, cut)}…`;
}

function invalidResponse(): never {
  throw { code: 'invalidUpdateResponse', message: INVALID_RESPONSE_MESSAGE } satisfies StrandisError;
}

function busyError(): StrandisError {
  return { code: 'updateBusy', message: 'Another update operation is already running.' };
}

/** Validate the shell response before it reaches the reactive state. */
function parseUpdateInfo(value: unknown): UpdateInfo {
  if (!isRecord(value)) invalidResponse();
  const { currentVersion, latestVersion, available, notes, publishedAt, repository } = value;
  if (typeof currentVersion !== 'string' || currentVersion.trim().length === 0) invalidResponse();
  if (typeof available !== 'boolean') invalidResponse();
  if (latestVersion !== null && typeof latestVersion !== 'string') invalidResponse();
  if (notes !== null && typeof notes !== 'string') invalidResponse();
  if (publishedAt !== null && typeof publishedAt !== 'string') invalidResponse();
  if (typeof repository !== 'string') invalidResponse();
  const normalizedLatest =
    typeof latestVersion === 'string' && latestVersion.trim().length > 0 ? latestVersion.trim() : null;
  if (available && normalizedLatest === null) invalidResponse();
  const normalizedNotes = notes !== null && notes.trim().length > 0 ? capNotes(notes) : null;
  const normalizedPublished =
    publishedAt !== null && publishedAt.trim().length > 0 ? publishedAt.trim() : null;
  const normalizedRepository = repository.trim().length > 0 ? repository.trim() : null;
  return {
    currentVersion: currentVersion.trim(),
    latestVersion: normalizedLatest,
    available,
    notes: normalizedNotes,
    publishedAt: normalizedPublished,
    repository: normalizedRepository ?? '',
  };
}

function applyUpdateInfo(info: UpdateInfo): void {
  updateState.currentVersion = info.currentVersion;
  updateState.latestVersion = info.latestVersion;
  updateState.notes = info.notes;
  updateState.publishedAt = info.publishedAt;
  updateState.repository = info.repository.length > 0 ? info.repository : null;
  updateState.available = info.available;
  updateState.phase = info.available ? 'available' : 'upToDate';
  updateState.progress = null;
  updateState.error = null;
  updateState.errorContext = null;
  updateState.lastCheckedAt = Date.now();
  // Dismissal is keyed to the exact version, so a newer release re-enables the banner.
}

function applyProgressPayload(payload: unknown): void {
  if (!isRecord(payload)) return;
  const { downloadedBytes, totalBytes } = payload;
  if (typeof downloadedBytes !== 'number' || !Number.isFinite(downloadedBytes) || downloadedBytes < 0) return;
  let normalizedTotal: number | null = null;
  if (typeof totalBytes === 'number' && Number.isFinite(totalBytes) && totalBytes > 0) {
    normalizedTotal = totalBytes;
  }
  updateState.progress = {
    downloadedBytes: Math.floor(downloadedBytes),
    totalBytes: normalizedTotal,
  };
}

function failCheck(error: unknown, manual: boolean): Result<UpdateInfo> {
  const normalized = extractError(error);
  updateState.phase = 'error';
  updateState.error = normalized;
  updateState.errorContext = 'check';
  updateState.progress = null;
  if (manual) pushToast('error', updateErrorText(normalized, 'check'));
  return { ok: false, error: normalized };
}

let checkInFlight: Promise<Result<UpdateInfo>> | null = null;
let installInFlight: Promise<Result<void>> | null = null;

export function checkForUpdates(options: { manual?: boolean } = {}): Promise<Result<UpdateInfo>> {
  const manual = options.manual === true;
  if (installInFlight || updateState.phase === 'installing') {
    return Promise.resolve({ ok: false, error: busyError() });
  }
  if (checkInFlight) return checkInFlight;
  // Background re-checks keep a known available offer intact and avoid banner flicker.
  const preserveAvailable =
    !manual &&
    updateState.available &&
    updateState.latestVersion !== null &&
    updateState.phase === 'available';
  if (!preserveAvailable) updateState.phase = 'checking';
  updateState.error = null;
  updateState.errorContext = null;
  updateState.progress = null;
  checkInFlight = (async (): Promise<Result<UpdateInfo>> => {
    try {
      const info = parseUpdateInfo(await updateCheck());
      applyUpdateInfo(info);
      return { ok: true, value: info };
    } catch (error) {
      if (preserveAvailable) {
        // A failed background re-check must not clobber the known update offer.
        updateState.phase = 'available';
        updateState.error = null;
        updateState.errorContext = null;
        updateState.progress = null;
        return { ok: false, error: extractError(error) };
      }
      return failCheck(error, manual);
    } finally {
      checkInFlight = null;
    }
  })();
  return checkInFlight;
}

export function installUpdate(): Promise<Result<void>> {
  if (installInFlight) return installInFlight;
  if (checkInFlight || updateState.phase === 'checking') {
    return Promise.resolve({ ok: false, error: busyError() });
  }
  if (!updateState.available || updateState.latestVersion === null) {
    return Promise.resolve({
      ok: false,
      error: { code: 'updateNotAvailable', message: 'No update is available to install.' },
    });
  }
  updateState.phase = 'installing';
  updateState.progress = { downloadedBytes: 0, totalBytes: null };
  updateState.error = null;
  updateState.errorContext = null;
  installInFlight = (async (): Promise<Result<void>> => {
    let unlisten: (() => void) | null = null;
    try {
      try {
        unlisten = await subscribeUpdateProgress((payload) => applyProgressPayload(payload));
      } catch {
        // Progress events are optional; the install itself can still proceed.
        unlisten = null;
      }
      await updateInstall();
      updateState.phase = 'idle';
      updateState.available = false;
      updateState.progress = null;
      updateState.error = null;
      updateState.errorContext = null;
      pushToast('info', 'Обновление установлено. Перезапуск…');
      return { ok: true, value: undefined };
    } catch (error) {
      const normalized = extractError(error);
      updateState.phase = 'error';
      updateState.error = normalized;
      updateState.errorContext = 'install';
      updateState.progress = null;
      pushToast('error', updateErrorText(normalized, 'install'));
      return { ok: false, error: normalized };
    } finally {
      if (unlisten !== null) {
        try {
          unlisten();
        } catch {
          // The listener may already be removed when the window is closing.
        }
      }
      installInFlight = null;
    }
  })();
  return installInFlight;
}

export function dismissUpdateBanner(): void {
  const version = updateState.latestVersion;
  if (version !== null) updateState.dismissedVersion = version;
}

let autoCheckDelay: number | null = null;
let autoCheckInterval: number | null = null;

/** Schedule one silent check shortly after startup, then repeat every six hours. */
export function startUpdateAutoCheck(): void {
  if (autoCheckDelay !== null || autoCheckInterval !== null) return;
  autoCheckDelay = window.setTimeout(() => {
    autoCheckDelay = null;
    void checkForUpdates();
    autoCheckInterval = window.setInterval(() => {
      void checkForUpdates();
    }, AUTO_CHECK_INTERVAL_MS);
  }, AUTO_CHECK_DELAY_MS);
}

export function stopUpdateAutoCheck(): void {
  if (autoCheckDelay !== null) {
    window.clearTimeout(autoCheckDelay);
    autoCheckDelay = null;
  }
  if (autoCheckInterval !== null) {
    window.clearInterval(autoCheckInterval);
    autoCheckInterval = null;
  }
}
