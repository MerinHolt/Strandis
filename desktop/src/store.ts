// Application state, bootstrap refresh, single event listener and toast queue.

import { reactive } from 'vue';
import {
  clientGetStatus,
  extractError,
  historyList,
  hostGetStatus,
  hostsList,
  networkDiagnostics,
  settingsGet,
  subscribeStrandisEvents,
  type ClientStatus,
  type HistoryEntry,
  type HostStatus,
  type NetworkDiagnostics,
  type SavedHost,
  type Settings,
  type StrandisError,
  type StrandisEvent,
} from './api';

export { updateState } from './updateStore';
export type { UpdateErrorContext, UpdatePhase, UpdateState } from './updateStore';

export type TabId = 'connect' | 'thisPc' | 'session' | 'settings';
export type ToastLevel = 'info' | 'success' | 'warn' | 'error';

export interface ToastItem {
  id: number;
  level: ToastLevel;
  message: string;
}

export interface ConnectAttempt {
  host: string;
  port: number;
  pin: string | null;
  savedHostId: string | null;
  label: string | null;
}

export interface AppState {
  activeTab: TabId;
  bootstrapped: boolean;
  bootstrapping: boolean;
  coreError: string | null;
  eventBridgeError: string | null;
  eventBridgeActive: boolean;
  host: HostStatus | null;
  client: ClientStatus | null;
  clientErrorAt: number | null;
  settings: Settings | null;
  savedHosts: SavedHost[];
  history: HistoryEntry[];
  network: NetworkDiagnostics | null;
  toasts: ToastItem[];
  lastEventSeq: number;
  connectAttempt: ConnectAttempt | null;
}

export const state = reactive<AppState>({
  activeTab: 'connect',
  bootstrapped: false,
  bootstrapping: false,
  coreError: null,
  eventBridgeError: null,
  eventBridgeActive: false,
  host: null,
  client: null,
  clientErrorAt: null,
  settings: null,
  savedHosts: [],
  history: [],
  network: null,
  toasts: [],
  lastEventSeq: 0,
  connectAttempt: null,
});

export const HISTORY_LIMIT = 200;
const MAX_TOASTS = 5;
const TOAST_DURATION_MS: Record<ToastLevel, number> = {
  info: 5000,
  success: 5000,
  warn: 7000,
  error: 9000,
};

let toastSequence = 0;
const toastTimers = new Map<number, number>();

function clearToastTimer(id: number): void {
  const timer = toastTimers.get(id);
  if (timer !== undefined) {
    window.clearTimeout(timer);
    toastTimers.delete(id);
  }
}

export function pushToast(level: ToastLevel, message: string): void {
  const item: ToastItem = { id: (toastSequence += 1), level, message };
  state.toasts.push(item);
  while (state.toasts.length > MAX_TOASTS) {
    const removed = state.toasts.shift();
    if (removed) clearToastTimer(removed.id);
  }
  const timer = window.setTimeout(() => dismissToast(item.id), TOAST_DURATION_MS[level]);
  toastTimers.set(item.id, timer);
}

export function dismissToast(id: number): void {
  clearToastTimer(id);
  const index = state.toasts.findIndex((toast) => toast.id === id);
  if (index !== -1) state.toasts.splice(index, 1);
}

// ---------------------------------------------------------------------------
// Core link status helpers.
// ---------------------------------------------------------------------------

export function isCoreUnavailable(error: StrandisError): boolean {
  return /__TAURI_INTERNALS__|Cannot read properties of undefined|reading 'invoke'|IPC|Failed to fetch|core unavailable/i.test(
    error.message,
  );
}

export function markCoreOnline(): void {
  state.coreError = null;
}

export function markCoreFailure(error: StrandisError): void {
  if (isCoreUnavailable(error)) state.coreError = error.message;
}

// ---------------------------------------------------------------------------
// Client status reducer shared with actions.
// ---------------------------------------------------------------------------

export function setClientStatus(status: ClientStatus, at = Date.now()): void {
  state.client = status;
  state.clientErrorAt = status.phase === 'error' && status.error ? at : null;
  if (status.phase === 'disconnected') {
    state.connectAttempt = null;
    return;
  }
  const attempt = state.connectAttempt;
  if (!attempt) return;
  state.connectAttempt = {
    host: status.host ?? attempt.host,
    port: status.port ?? attempt.port,
    pin: status.pin ?? attempt.pin,
    savedHostId: status.savedHostId ?? attempt.savedHostId,
    label: status.label ?? attempt.label,
  };
}

// ---------------------------------------------------------------------------
// Runtime type guards for event payloads.
// ---------------------------------------------------------------------------

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null;
}

function isHistoryEntry(value: unknown): value is HistoryEntry {
  if (!isRecord(value)) return false;
  const resultOk =
    value.result === 'connected' ||
    value.result === 'authFailed' ||
    value.result === 'disconnected' ||
    value.result === 'error';
  return (
    typeof value.id === 'string' &&
    typeof value.timestamp === 'string' &&
    typeof value.host === 'string' &&
    typeof value.port === 'number' &&
    typeof value.peer === 'string' &&
    resultOk
  );
}

function capHistory(entries: HistoryEntry[]): HistoryEntry[] {
  return entries.slice(0, HISTORY_LIMIT);
}

function applyPermissionUpdate(payload: unknown): void {
  let control: boolean | null = null;
  if (typeof payload === 'boolean') {
    control = payload;
  } else if (isRecord(payload) && typeof payload.control === 'boolean') {
    control = payload.control;
  }
  if (control !== null && state.client) {
    state.client.permissions = { control };
  }
}

function applyHistoryPayload(payload: unknown): void {
  if (Array.isArray(payload) && payload.every(isHistoryEntry)) {
    state.history = capHistory(payload);
    return;
  }
  if (isRecord(payload) && Array.isArray(payload.entries) && payload.entries.every(isHistoryEntry)) {
    state.history = capHistory(payload.entries);
    return;
  }
  if (isHistoryEntry(payload)) {
    state.history = capHistory([payload, ...state.history.filter((entry) => entry.id !== payload.id)]);
  }
}

function applyEvent(event: StrandisEvent, receivedAt: number): void {
  if (!isRecord(event)) return;
  if (event.v !== 1 || typeof event.seq !== 'number' || !Number.isFinite(event.seq)) return;
  if (event.seq <= state.lastEventSeq) return;
  state.lastEventSeq = event.seq;
  switch (event.type) {
    case 'hostStatus':
      if (isRecord(event.payload) && typeof event.payload.running === 'boolean') {
        state.host = event.payload as unknown as HostStatus;
      }
      break;
    case 'clientStatus':
      if (isRecord(event.payload) && typeof event.payload.phase === 'string') {
        setClientStatus(event.payload as unknown as ClientStatus, receivedAt);
      }
      break;
    case 'permissionUpdate':
      applyPermissionUpdate(event.payload);
      break;
    case 'notification':
      if (isRecord(event.payload) && typeof event.payload.message === 'string') {
        const level = event.payload.level === 'warn' || event.payload.level === 'error' ? event.payload.level : 'info';
        pushToast(level, event.payload.message);
      }
      break;
    case 'history':
      applyHistoryPayload(event.payload);
      break;
    default:
      break;
  }
}

// ---------------------------------------------------------------------------
// Event bridge: registered once, buffers events until the initial snapshot
// commands have completed, then enforces monotonic sequence numbers.
// ---------------------------------------------------------------------------

interface BufferedEvent {
  event: StrandisEvent;
  receivedAt: number;
}

let pendingEvents: BufferedEvent[] = [];
let bridgeStart: Promise<void> | null = null;
let unlistenFn: (() => void) | null = null;

export async function startEventBridge(): Promise<void> {
  if (state.eventBridgeActive) return;
  if (bridgeStart) {
    await bridgeStart;
    return;
  }
  bridgeStart = (async () => {
    try {
      const unlisten = await subscribeStrandisEvents((event) => {
        if (!state.bootstrapped) {
          pendingEvents.push({ event, receivedAt: Date.now() });
          return;
        }
        applyEvent(event, Date.now());
      });
      unlistenFn = unlisten;
      state.eventBridgeActive = true;
      state.eventBridgeError = null;
      state.lastEventSeq = 0;
    } catch (error) {
      state.eventBridgeActive = false;
      state.eventBridgeError = extractError(error).message;
    }
  })();
  try {
    await bridgeStart;
  } finally {
    bridgeStart = null;
  }
}

export function flushPendingEvents(): void {
  if (pendingEvents.length === 0) return;
  const queued = [...pendingEvents].sort((left, right) => left.event.seq - right.event.seq);
  pendingEvents = [];
  for (const item of queued) applyEvent(item.event, item.receivedAt);
}

export function stopEventBridge(): void {
  if (unlistenFn) {
    unlistenFn();
    unlistenFn = null;
  }
  state.eventBridgeActive = false;
  pendingEvents = [];
}

// ---------------------------------------------------------------------------
// Initial snapshot refresh (all six commands in parallel).
// ---------------------------------------------------------------------------

let bootstrapRun: Promise<void> | null = null;

export async function bootstrap(): Promise<void> {
  if (bootstrapRun) {
    await bootstrapRun;
    return;
  }
  state.bootstrapping = true;
  bootstrapRun = (async () => {
    const results = await Promise.allSettled([
      hostGetStatus(),
      clientGetStatus(),
      settingsGet(),
      hostsList(),
      historyList(),
      networkDiagnostics(),
    ]);
    const [hostResult, clientResult, settingsResult, hostsResult, historyResult, networkResult] = results;
    let failures = 0;
    let firstError = 'Local core is unavailable.';
    const noteFailure = (reason: unknown, first: boolean): void => {
      failures += 1;
      if (first) firstError = extractError(reason).message;
    };
    if (hostResult.status === 'fulfilled') state.host = hostResult.value;
    else noteFailure(hostResult.reason, failures === 0);
    if (clientResult.status === 'fulfilled') setClientStatus(clientResult.value);
    else noteFailure(clientResult.reason, failures === 0);
    if (settingsResult.status === 'fulfilled') state.settings = settingsResult.value;
    else noteFailure(settingsResult.reason, failures === 0);
    if (hostsResult.status === 'fulfilled') state.savedHosts = hostsResult.value;
    else noteFailure(hostsResult.reason, failures === 0);
    if (historyResult.status === 'fulfilled') state.history = capHistory(historyResult.value);
    else noteFailure(historyResult.reason, failures === 0);
    if (networkResult.status === 'fulfilled') state.network = networkResult.value;
    else noteFailure(networkResult.reason, failures === 0);
    state.coreError = failures === results.length ? firstError : null;
    state.bootstrapped = true;
    state.bootstrapping = false;
  })();
  try {
    await bootstrapRun;
  } finally {
    bootstrapRun = null;
  }
}
