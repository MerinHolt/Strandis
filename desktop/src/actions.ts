// Store actions wrapping IPC commands. Errors are returned as values and
// localized by the calling components.

import * as api from './api';
import type {
  ClientConnectArgs,
  ClientConfirmTrustArgs,
  ClientStatus,
  HistoryEntry,
  HostStatus,
  InputEvent,
  NetworkDiagnostics,
  SavedHost,
  Settings,
  StrandisError,
  StreamConfig,
} from './api';
import { safetyCodeFromPin } from './format';
import {
  HISTORY_LIMIT,
  markCoreFailure,
  markCoreOnline,
  setClientStatus,
  state,
  type ConnectAttempt,
} from './store';

export type Result<T> = { ok: true; value: T } | { ok: false; error: StrandisError };

function ok<T>(value: T): Result<T> {
  return { ok: true, value };
}

function fail<T>(error: unknown): Result<T> {
  const normalized = api.extractError(error);
  markCoreFailure(normalized);
  return { ok: false, error: normalized };
}

// ---------------------------------------------------------------------------
// Host actions.
// ---------------------------------------------------------------------------

async function runHost(task: () => Promise<HostStatus>): Promise<Result<HostStatus>> {
  try {
    const value = await task();
    markCoreOnline();
    state.host = value;
    return ok(value);
  } catch (error) {
    return fail<HostStatus>(error);
  }
}

let startHostInFlight: Promise<Result<HostStatus>> | null = null;

export function startHost(): Promise<Result<HostStatus>> {
  // Share one in-flight request so auto-start and a manual button press never
  // race; the core start is idempotent as well.
  if (startHostInFlight === null) {
    startHostInFlight = runHost(() => api.hostStart()).finally(() => {
      startHostInFlight = null;
    });
  }
  return startHostInFlight;
}

export function stopHost(): Promise<Result<HostStatus>> {
  return runHost(() => api.hostStop());
}

export function setHostControl(control: boolean): Promise<Result<HostStatus>> {
  return runHost(() => api.hostSetControl(control));
}

export function resetHostLimiter(): Promise<Result<HostStatus>> {
  return runHost(() => api.hostResetLimiter());
}

export function approveHostRequest(requestId: string, allow: boolean): Promise<Result<HostStatus>> {
  return runHost(() => api.hostApprove(requestId, allow));
}

export function rotateHostPassword(): Promise<Result<HostStatus>> {
  return runHost(() => api.hostRotatePassword());
}

export async function refreshNetworkDiagnostics(): Promise<Result<NetworkDiagnostics>> {
  try {
    const value = await api.networkDiagnostics();
    markCoreOnline();
    state.network = value;
    return ok(value);
  } catch (error) {
    return fail<NetworkDiagnostics>(error);
  }
}

// ---------------------------------------------------------------------------
// Settings actions.
// ---------------------------------------------------------------------------

async function runSettings(task: () => Promise<Settings>): Promise<Result<Settings>> {
  try {
    const value = await task();
    markCoreOnline();
    state.settings = value;
    return ok(value);
  } catch (error) {
    return fail<Settings>(error);
  }
}

let settingsSaveQueue: Promise<void> = Promise.resolve();

export function updateSettings(patch: Partial<Settings>): Promise<Result<Settings>> {
  const run = async (): Promise<Result<Settings>> => {
    const current = state.settings;
    if (current === null) {
      return {
        ok: false,
        error: {
          code: 'settingsUnavailable',
          message: 'Settings are not available: local core is disconnected.',
        },
      };
    }
    return runSettings(() => api.settingsSave({ ...current, ...patch }));
  };
  const result = settingsSaveQueue.then(run, run);
  settingsSaveQueue = result.then(
    () => undefined,
    () => undefined,
  );
  return result;
}

export function setPermanentPassword(password: string): Promise<Result<Settings>> {
  return runSettings(() => api.settingsSetPermanentPassword(password));
}

export function clearPermanentPassword(): Promise<Result<Settings>> {
  return runSettings(() => api.settingsClearPermanentPassword());
}

// ---------------------------------------------------------------------------
// Windows integration actions.
// ---------------------------------------------------------------------------

async function runAutostart(task: () => Promise<boolean>): Promise<Result<boolean>> {
  try {
    const value = await task();
    markCoreOnline();
    return ok(value);
  } catch (error) {
    return fail<boolean>(error);
  }
}

export function getAutostart(): Promise<Result<boolean>> {
  return runAutostart(() => api.autostartGet());
}

export function setAutostart(enabled: boolean): Promise<Result<boolean>> {
  return runAutostart(() => api.autostartSet(enabled));
}

// ---------------------------------------------------------------------------
// Saved hosts and history.
// ---------------------------------------------------------------------------

async function runHosts(task: () => Promise<SavedHost[]>): Promise<Result<SavedHost[]>> {
  try {
    const value = await task();
    markCoreOnline();
    state.savedHosts = value;
    return ok(value);
  } catch (error) {
    return fail<SavedHost[]>(error);
  }
}

export function refreshSavedHosts(): Promise<Result<SavedHost[]>> {
  return runHosts(() => api.hostsList());
}

export function saveSavedHost(host: SavedHost): Promise<Result<SavedHost[]>> {
  return runHosts(() => api.hostsSave(host));
}

export function removeSavedHost(id: string): Promise<Result<SavedHost[]>> {
  return runHosts(() => api.hostsRemove(id));
}

export function resetSavedHostTrust(id: string): Promise<Result<SavedHost[]>> {
  return runHosts(() => api.hostsResetTrust(id));
}

async function runHistory(task: () => Promise<HistoryEntry[]>): Promise<Result<HistoryEntry[]>> {
  try {
    const value = await task();
    markCoreOnline();
    state.history = value.slice(0, HISTORY_LIMIT);
    return ok(state.history);
  } catch (error) {
    return fail<HistoryEntry[]>(error);
  }
}

export function refreshHistoryEntries(): Promise<Result<HistoryEntry[]>> {
  return runHistory(() => api.historyList());
}

export function clearHistoryEntries(): Promise<Result<HistoryEntry[]>> {
  return runHistory(() => api.historyClear());
}

// ---------------------------------------------------------------------------
// Client actions.
// ---------------------------------------------------------------------------

function makeErrorClientStatus(attempt: ConnectAttempt | null, error: StrandisError): ClientStatus {
  const pin = attempt?.pin ?? null;
  return {
    phase: 'error',
    host: attempt?.host ?? null,
    port: attempt?.port ?? null,
    label: attempt?.label ?? null,
    savedHostId: attempt?.savedHostId ?? null,
    authMode: null,
    pin,
    safetyCode: safetyCodeFromPin(pin),
    destination: null,
    trustedPin: false,
    permissions: null,
    sessionId: null,
    stream: null,
    effective: null,
    streamState: null,
    streamReason: null,
    error: { code: error.code, message: error.message, retryAfterMs: error.retryAfterMs ?? null },
    approvalPending: false,
  };
}

async function runClientAction(task: () => Promise<ClientStatus>): Promise<Result<ClientStatus>> {
  try {
    const value = await task();
    markCoreOnline();
    setClientStatus(value);
    return ok(value);
  } catch (error) {
    const normalized = api.extractError(error);
    markCoreFailure(normalized);
    setClientStatus(makeErrorClientStatus(state.connectAttempt, normalized));
    return { ok: false, error: normalized };
  }
}

export function connectClient(args: ClientConnectArgs): Promise<Result<ClientStatus>> {
  state.connectAttempt = {
    host: args.host,
    port: args.port,
    pin: args.pin ?? null,
    savedHostId: args.savedHostId ?? null,
    label: args.label ?? null,
  };
  return runClientAction(() => api.clientConnect(args));
}

export function confirmTrust(args: ClientConfirmTrustArgs): Promise<Result<ClientStatus>> {
  return runClientAction(() => api.clientConfirmTrust(args));
}

export function submitAuth(password: string): Promise<Result<ClientStatus>> {
  return runClientAction(() => api.clientSubmitAuth(password));
}

export function cancelConnect(): Promise<Result<ClientStatus>> {
  return runClientAction(() => api.clientCancelConnect());
}

export function disconnectClient(): Promise<Result<ClientStatus>> {
  return runClientAction(() => api.clientDisconnect());
}

export async function configureStream(config: StreamConfig): Promise<Result<void>> {
  const wasActive = state.client?.phase === 'active';
  const capturedSessionId = wasActive ? (state.client?.sessionId ?? null) : null;
  try {
    await api.clientConfigureStream(config);
    markCoreOnline();
    // Reflect the applied request immediately, but only for the same active
    // session; a disconnect/reconnect during IPC must not be mutated.
    if (
      capturedSessionId !== null &&
      state.client?.phase === 'active' &&
      state.client.sessionId === capturedSessionId
    ) {
      state.client.stream = {
        maxWidth: config.maxWidth,
        maxFps: config.maxFps,
        quality: config.quality,
      };
    }
    return ok(undefined);
  } catch (error) {
    return fail<void>(error);
  }
}

/**
 * Gate every input batch on the live client state: active session AND control permission.
 * Returns null on success or when input is intentionally suppressed.
 */
export async function sendInputEvents(events: InputEvent[]): Promise<StrandisError | null> {
  if (events.length === 0) return null;
  const client = state.client;
  if (!client || client.phase !== 'active' || client.permissions?.control !== true) return null;
  try {
    await api.clientSendInput(events);
    return null;
  } catch (error) {
    const normalized = api.extractError(error);
    markCoreFailure(normalized);
    return normalized;
  }
}
