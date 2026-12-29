import { Channel, invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

// ---------------------------------------------------------------------------
// IPC contract shared with the Tauri shell (serde camelCase on the wire).
// ---------------------------------------------------------------------------

export type AuthMode = 'password' | 'approval';
export type PasswordMode = 'session' | 'permanent' | 'approval';

export interface HostStatus {
  running: boolean;
  port: number;
  hostName: string;
  authMode: AuthMode;
  addresses: string[];
  invite: string | null;
  pin: string | null;
  safetyCode: string | null;
  sessionPassword: string | null;
  control: boolean;
  paused: boolean;
  controllerName: string | null;
  sessionId: number | null;
  pendingApproval: { requestId: string; clientName: string; remoteAddress: string } | null;
  limiter: { failures: number; locked: boolean; retryAfterMs: number; persistentError: string | null };
  error: string | null;
}

export interface NetworkAdapter {
  name: string;
  description: string;
  ipv4: string[];
  gateways: string[];
  isUp: boolean;
  isTunLike: boolean;
}

export interface NetworkDiagnostics {
  adapters: NetworkAdapter[];
  defaultRouteIsTun: boolean;
  warning: string | null;
}

export interface Settings {
  hostName: string;
  port: number;
  passwordMode: PasswordMode;
  permanentPasswordConfigured: boolean;
}

export interface SavedHost {
  id: string;
  label: string;
  host: string;
  port: number;
  pin: string;
  safetyCode: string;
  lastConnectedAt: string | null;
}

export interface HistoryEntry {
  id: string;
  timestamp: string;
  direction: 'hosted' | 'controlled';
  peer: string;
  host: string;
  port: number;
  result: 'connected' | 'authFailed' | 'disconnected' | 'error';
  detail: string | null;
}

export type ClientPhase =
  | 'disconnected'
  | 'connecting'
  | 'awaitingTrust'
  | 'awaitingPassword'
  | 'authenticating'
  | 'awaitingApproval'
  | 'active'
  | 'error';

export interface ClientStatus {
  phase: ClientPhase;
  host: string | null;
  port: number | null;
  label: string | null;
  savedHostId: string | null;
  authMode: AuthMode | null;
  pin: string | null;
  safetyCode: string | null;
  destination: string | null;
  trustedPin: boolean;
  permissions: { control: boolean } | null;
  sessionId: number | null;
  stream: { maxWidth: number; maxFps: number; quality: number } | null;
  effective: { width: number; height: number; fps: number; quality: number } | null;
  streamState: 'running' | 'paused' | 'stopped' | 'error' | null;
  streamReason: string | null;
  error: { code: string; message: string; retryAfterMs?: number | null } | null;
  approvalPending: boolean;
}

export type InputEvent =
  | { event: 'pointerMove'; x: number; y: number }
  | {
      event: 'pointerButton';
      x: number;
      y: number;
      button: 'left' | 'right' | 'middle';
      pressed: boolean;
    }
  | { event: 'wheel'; x: number; y: number; deltaX: number; deltaY: number }
  | { event: 'key'; code: string; action: 'down' | 'up' }
  | { event: 'text'; text: string };

export interface StrandisEvent<T = unknown> {
  v: 1;
  seq: number;
  ts: number;
  sessionId: string;
  type: 'hostStatus' | 'clientStatus' | 'permissionUpdate' | 'notification' | 'history';
  payload: T;
}

export interface NotificationPayload {
  level: 'info' | 'warn' | 'error';
  message: string;
}

/** Binary video payloads arrive as ArrayBuffer, ArrayBufferView or number arrays. */
export type VideoRaw = ArrayBuffer | ArrayBufferView | number[];

export interface StrandisError {
  code: string;
  message: string;
  retryAfterMs?: number | null;
}

export interface ClientConnectArgs {
  host: string;
  port: number;
  pin?: string | null;
  savedHostId?: string | null;
  label?: string | null;
}

export interface ClientConfirmTrustArgs {
  accept: boolean;
  savePin: boolean;
  label?: string | null;
  password?: string | null;
}

export interface StreamConfig {
  maxWidth: number;
  maxFps: number;
  quality: number;
}

// ---------------------------------------------------------------------------
// Error normalization: Tauri commands may reject with an object or a string.
// ---------------------------------------------------------------------------

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null;
}

function parseJsonObject(raw: string): unknown {
  const trimmed = raw.trim();
  if (trimmed.startsWith('{') && trimmed.endsWith('}')) {
    try {
      return JSON.parse(trimmed) as unknown;
    } catch {
      return raw;
    }
  }
  return raw;
}

export function extractError(error: unknown): StrandisError {
  let value: unknown = error;
  if (typeof value === 'string') {
    value = parseJsonObject(value);
  }
  if (isRecord(value)) {
    const codeSource = value.code;
    const messageSource = value.message;
    const retrySource = value.retryAfterMs ?? value.retry_after_ms;
    const code = typeof codeSource === 'string' && codeSource.length > 0 ? codeSource : 'unknown';
    let message = 'Local core request failed.';
    if (typeof messageSource === 'string' && messageSource.length > 0) {
      message = messageSource;
    } else if (typeof value.error === 'string' && value.error.length > 0) {
      message = value.error;
    }
    const retryAfterMs =
      typeof retrySource === 'number' && Number.isFinite(retrySource) && retrySource >= 0
        ? Math.ceil(retrySource)
        : null;
    return retryAfterMs === null ? { code, message } : { code, message, retryAfterMs };
  }
  if (error instanceof Error && error.message.length > 0) {
    return { code: 'unknown', message: error.message };
  }
  return { code: 'unknown', message: 'Local core request failed.' };
}

// ---------------------------------------------------------------------------
// Event stream (single listener for the whole application).
// ---------------------------------------------------------------------------

export function subscribeStrandisEvents(handler: (event: StrandisEvent) => void): Promise<() => void> {
  return listen<StrandisEvent>('strandis://event', (event) => {
    handler(event.payload);
  });
}

// ---------------------------------------------------------------------------
// GitHub auto-update commands.
// ---------------------------------------------------------------------------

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

// ---------------------------------------------------------------------------
// Host commands.
// ---------------------------------------------------------------------------

export function hostGetStatus(): Promise<HostStatus> {
  return invoke<HostStatus>('host_get_status');
}

export function hostStart(): Promise<HostStatus> {
  return invoke<HostStatus>('host_start');
}

export function hostStop(): Promise<HostStatus> {
  return invoke<HostStatus>('host_stop');
}

export function hostSetControl(control: boolean): Promise<HostStatus> {
  return invoke<HostStatus>('host_set_control', { control });
}

export function hostResetLimiter(): Promise<HostStatus> {
  return invoke<HostStatus>('host_reset_limiter');
}

export function hostApprove(requestId: string, allow: boolean): Promise<HostStatus> {
  return invoke<HostStatus>('host_approve', { requestId, allow });
}

export function hostRotatePassword(): Promise<HostStatus> {
  return invoke<HostStatus>('host_rotate_password');
}

export function networkDiagnostics(): Promise<NetworkDiagnostics> {
  return invoke<NetworkDiagnostics>('network_diagnostics');
}

// ---------------------------------------------------------------------------
// Settings commands.
// ---------------------------------------------------------------------------

export function settingsGet(): Promise<Settings> {
  return invoke<Settings>('settings_get');
}

export function settingsSave(settings: Settings): Promise<Settings> {
  return invoke<Settings>('settings_save', { settings });
}

export function settingsSetPermanentPassword(password: string): Promise<Settings> {
  return invoke<Settings>('settings_set_permanent_password', { password });
}

export function settingsClearPermanentPassword(): Promise<Settings> {
  return invoke<Settings>('settings_clear_permanent_password');
}

// ---------------------------------------------------------------------------
// Saved hosts and history.
// ---------------------------------------------------------------------------

export function hostsList(): Promise<SavedHost[]> {
  return invoke<SavedHost[]>('hosts_list');
}

export function hostsSave(host: SavedHost): Promise<SavedHost[]> {
  return invoke<SavedHost[]>('hosts_save', { host });
}

export function hostsRemove(id: string): Promise<SavedHost[]> {
  return invoke<SavedHost[]>('hosts_remove', { id });
}

export function hostsResetTrust(id: string): Promise<SavedHost[]> {
  return invoke<SavedHost[]>('hosts_reset_trust', { id });
}

export function historyList(): Promise<HistoryEntry[]> {
  return invoke<HistoryEntry[]>('history_list');
}

export function historyClear(): Promise<HistoryEntry[]> {
  return invoke<HistoryEntry[]>('history_clear');
}

// ---------------------------------------------------------------------------
// Client commands.
// ---------------------------------------------------------------------------

export function clientGetStatus(): Promise<ClientStatus> {
  return invoke<ClientStatus>('client_get_status');
}

export function clientConnect(args: ClientConnectArgs): Promise<ClientStatus> {
  return invoke<ClientStatus>('client_connect', {
    host: args.host,
    port: args.port,
    pin: args.pin ?? null,
    savedHostId: args.savedHostId ?? null,
    label: args.label ?? null,
  });
}

export function clientConfirmTrust(args: ClientConfirmTrustArgs): Promise<ClientStatus> {
  return invoke<ClientStatus>('client_confirm_trust', {
    accept: args.accept,
    savePin: args.savePin,
    label: args.label ?? null,
    password: args.password ?? null,
  });
}

export function clientSubmitAuth(password: string): Promise<ClientStatus> {
  return invoke<ClientStatus>('client_submit_auth', { password });
}

export function clientCancelConnect(): Promise<ClientStatus> {
  return invoke<ClientStatus>('client_cancel_connect');
}

export function clientDisconnect(): Promise<ClientStatus> {
  return invoke<ClientStatus>('client_disconnect');
}

export function clientSendInput(events: InputEvent[]): Promise<void> {
  return invoke<void>('client_send_input', { events });
}

export function clientConfigureStream(config: StreamConfig): Promise<void> {
  return invoke<void>('client_configure_stream', {
    maxWidth: config.maxWidth,
    maxFps: config.maxFps,
    quality: config.quality,
  });
}

/**
 * Subscribe to raw video frames on the current connection.
 * Each binary message is [8-byte little-endian u64 sendUnixMicros][JPEG bytes].
 * The channel lives for the current connection/session; resubscribe after reconnect.
 */
export function clientSubscribeVideo(channel: Channel<VideoRaw>): Promise<void> {
  return invoke<void>('client_subscribe_video', { channel });
}
