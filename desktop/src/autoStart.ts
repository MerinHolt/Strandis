// One-shot automatic host start after the desktop core becomes reachable.

import { startHost } from './actions';
import { state } from './store';

interface AutoStartScope {
  __strandisHostAutoStartAttempted?: boolean;
}

const scope = globalThis as AutoStartScope;

/**
 * Starts the local host once per renderer lifetime, right after the initial
 * bootstrap snapshot. Silent: state.host and state.coreError are updated by the
 * regular action/event paths. Failures are left to the existing core/host error
 * UI and never retried in a loop.
 */
export async function autoStartHostOnce(): Promise<void> {
  if (scope.__strandisHostAutoStartAttempted === true) return;
  scope.__strandisHostAutoStartAttempted = true;
  // Core unreachable (for example plain browser dev mode): the offline banner
  // already covers this state, and there is nothing to start.
  if (state.coreError !== null) return;
  // Already hosting (hot reload, second mount, or backend state): nothing to do.
  if (state.host?.running === true) return;
  try {
    await startHost();
  } catch {
    // startHost returns errors as values; this only guards against unexpected
    // rejections so the app never crashes during startup.
  }
}
