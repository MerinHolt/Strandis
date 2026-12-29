// Shared pending-approval state, busy guard and toasts for host approval UI.

import { computed, ref } from 'vue';
import { approveHostRequest } from './actions';
import { pushToast, state } from './store';

// One guard for the whole app: the banner and the session card can both be
// mounted (ThisPcScreen uses v-show), so a single in-flight decision is shared.
const approveBusy = ref(false);
const pending = computed(() => state.host?.pendingApproval ?? null);

async function decide(requestId: string, allow: boolean): Promise<void> {
  if (approveBusy.value) return;
  approveBusy.value = true;
  const result = await approveHostRequest(requestId, allow);
  approveBusy.value = false;
  if (result.ok) {
    pushToast('success', allow ? 'Подключение разрешено.' : 'Подключение отклонено.');
  } else {
    pushToast('error', `Не удалось обработать запрос: ${result.error.message}`);
  }
}

export function useHostApproval() {
  return { pending, approveBusy, decide };
}
