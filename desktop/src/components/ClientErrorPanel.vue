<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import Icon from './Icon.vue';
import SafetyCode from './SafetyCode.vue';
import { cancelConnect, connectClient, resetSavedHostTrust } from '@/actions';
import { presentClientError } from '@/clientErrors';
import { formatHostPort, retrySeconds } from '@/format';
import { pushToast, state } from '@/store';
import type { ClientStatus, StrandisError } from '@/api';

const props = defineProps<{
  client: ClientStatus;
}>();

const busy = ref(false);
const now = ref(Date.now());
const rootRef = ref<HTMLElement | null>(null);
let ticker: number | null = null;
let visibilityObserver: IntersectionObserver | null = null;
let panelVisible = false;

function stopTicker(): void {
  if (ticker === null) return;
  window.clearInterval(ticker);
  ticker = null;
}

function syncTicker(): void {
  if (!presentation.value.isLocked || !panelVisible || document.visibilityState === 'hidden') {
    stopTicker();
    return;
  }
  if (ticker !== null) return;
  now.value = Date.now();
  ticker = window.setInterval(() => {
    now.value = Date.now();
  }, 500);
}

onMounted(() => {
  if (rootRef.value && typeof IntersectionObserver !== 'undefined') {
    visibilityObserver = new IntersectionObserver((entries) => {
      panelVisible = entries.some((entry) => entry.isIntersecting);
      syncTicker();
    });
    visibilityObserver.observe(rootRef.value);
  } else {
    panelVisible = true;
  }
  document.addEventListener('visibilitychange', syncTicker);
  syncTicker();
});

onBeforeUnmount(() => {
  stopTicker();
  visibilityObserver?.disconnect();
  visibilityObserver = null;
  document.removeEventListener('visibilitychange', syncTicker);
});

const errorInfo = computed<StrandisError>(
  () => props.client.error ?? { code: 'unknown', message: 'Local core returned no error details.' },
);
const presentation = computed(() => presentClientError(errorInfo.value));
watch(() => presentation.value.isLocked, syncTicker);
const destination = computed(() =>
  formatHostPort(
    props.client.host ?? state.connectAttempt?.host,
    props.client.port ?? state.connectAttempt?.port,
  ),
);
const mismatchHostId = computed(() => props.client.savedHostId ?? state.connectAttempt?.savedHostId ?? null);
const mismatchHost = computed(() => {
  const id = mismatchHostId.value;
  if (!id) return null;
  return state.savedHosts.find((host) => host.id === id) ?? null;
});
const remainingSeconds = computed(() => {
  if (!presentation.value.isLocked) return 0;
  const total = retrySeconds(errorInfo.value.retryAfterMs);
  if (total <= 0) return 0;
  const startedAt = state.clientErrorAt ?? now.value;
  const elapsed = Math.floor((now.value - startedAt) / 1000);
  return Math.max(0, total - elapsed);
});
const hintText = computed(() => {
  if (presentation.value.isLocked) {
    return remainingSeconds.value > 0
      ? `Повторите попытку через ${remainingSeconds.value} с.`
      : 'Пауза закончилась — можно повторить попытку.';
  }
  return presentation.value.hint;
});
const hintTone = computed(() => {
  if (presentation.value.isPinMismatch) return 'note note--danger';
  if (presentation.value.isLocked) return 'note note--warn';
  return 'note';
});
const errorCode = computed(() => (errorInfo.value.code.length > 0 ? errorInfo.value.code : 'unknown'));
const canRetry = computed(
  () => presentation.value.canRetry && state.connectAttempt !== null && remainingSeconds.value === 0,
);

// Announce lock expiry exactly once, when the visible countdown reaches zero.
const lockAnnouncement = ref('');
let hadLockCountdown = false;
watch([() => presentation.value.isLocked, remainingSeconds], ([locked, remaining]) => {
  if (!locked) {
    hadLockCountdown = false;
    return;
  }
  if (remaining > 0) {
    if (!hadLockCountdown) lockAnnouncement.value = '';
    hadLockCountdown = true;
    return;
  }
  if (hadLockCountdown) {
    hadLockCountdown = false;
    lockAnnouncement.value = 'Блокировка снята. Можно повторить попытку.';
  }
});

async function retry(): Promise<void> {
  if (busy.value || !canRetry.value) return;
  const attempt = state.connectAttempt;
  if (!attempt) return;
  busy.value = true;
  await connectClient({
    host: attempt.host,
    port: attempt.port,
    pin: attempt.pin,
    savedHostId: attempt.savedHostId,
    label: attempt.label,
  });
  busy.value = false;
}

async function edit(): Promise<void> {
  if (busy.value) return;
  busy.value = true;
  const result = await cancelConnect();
  busy.value = false;
  if (!result.ok) {
    pushToast('error', `Не удалось вернуться к форме подключения: ${result.error.message}`);
  }
}

async function resetAndRetry(): Promise<void> {
  const target = mismatchHost.value;
  if (busy.value || !target) return;
  busy.value = true;
  const reset = await resetSavedHostTrust(target.id);
  if (!reset.ok) {
    pushToast('error', `Не удалось сбросить доверие: ${reset.error.message}`);
    busy.value = false;
    return;
  }
  pushToast('success', 'Доверие к сохранённому хосту сброшено. Подтвердите новый код безопасности вручную.');
  await connectClient({
    host: target.host,
    port: target.port,
    pin: null,
    savedHostId: target.id,
    label: state.connectAttempt?.label ?? target.label,
  });
  busy.value = false;
}
</script>

<template>
  <section
    ref="rootRef"
    class="card err"
    :class="{ 'err--blocked': presentation.isPinMismatch }"
    aria-labelledby="client-error-title"
  >
    <div class="err__alert" role="alert">
      <div class="err__head">
        <span class="err__icon" aria-hidden="true">
          <Icon name="alert" :size="22" />
        </span>
        <div class="grow">
          <p class="eyebrow" :class="{ 'eyebrow--danger': presentation.isPinMismatch }">
            {{ presentation.isPinMismatch ? 'Защита от подмены хоста' : 'Подключение не выполнено' }}
          </p>
          <h2 id="client-error-title" class="err__title" tabindex="-1" data-phase-heading>
            {{ presentation.title }}
          </h2>
          <p class="err__dest muted small">Хост: <span class="mono">{{ destination }}</span></p>
        </div>
      </div>

      <p class="err__desc">{{ presentation.description }}</p>
    </div>

    <div v-if="presentation.isLocked" class="err__timer-row">
      <span class="badge badge--warn err__timer">
        {{ remainingSeconds > 0 ? `Осталось ${remainingSeconds} с` : 'Можно повторить' }}
      </span>
    </div>

    <div v-if="hintText" :class="hintTone">
      <Icon class="note__icon" :name="presentation.isPinMismatch ? 'shield' : 'info'" :size="16" />
      <span>{{ hintText }}</span>
    </div>

    <div v-if="presentation.isPinMismatch && mismatchHost" class="err__host card card--inset card--tight">
      <div class="grow">
        <p class="err__host-name">{{ mismatchHost.label || formatHostPort(mismatchHost.host, mismatchHost.port) }}</p>
        <p class="mono err__host-addr">{{ formatHostPort(mismatchHost.host, mismatchHost.port) }}</p>
      </div>
      <SafetyCode :code="mismatchHost.pin" size="sm" label="Сохранённый код" />
    </div>

    <div class="err__meta">
      <span class="badge">Код ошибки: <span class="mono">{{ errorCode }}</span></span>
    </div>

    <p v-if="presentation.showDetail" class="err__detail">
      Технические подробности: <code class="mono">{{ errorInfo.message }}</code>
    </p>

    <div class="err__actions">
      <template v-if="presentation.isPinMismatch">
        <button v-if="mismatchHost" type="button" class="btn btn--primary btn--lg" :disabled="busy" @click="resetAndRetry">
          <span v-if="busy" class="spin" aria-hidden="true"></span>
          <Icon v-else name="shield" :size="17" />
          Сбросить доверие и подтвердить заново
        </button>
        <button type="button" class="btn btn--lg" :disabled="busy" @click="edit">
          <Icon name="arrowLeft" :size="16" />
          Изменить данные
        </button>
      </template>
      <template v-else>
        <button type="button" class="btn btn--primary btn--lg" :disabled="busy || !canRetry" @click="retry">
          <span v-if="busy" class="spin" aria-hidden="true"></span>
          <Icon v-else name="refresh" :size="17" />
          Повторить
        </button>
        <button type="button" class="btn btn--lg" :disabled="busy" @click="edit">
          <Icon name="arrowLeft" :size="16" />
          Изменить данные
        </button>
      </template>
    </div>

    <p v-if="presentation.isPinMismatch && !mismatchHost" class="field__hint">
      Сохранённый хост не найден в списке. Откройте «Настройки» → «Сохранённые хосты» и удалите запись с
      несовпадающим отпечатком, затем подключитесь заново и подтвердите код безопасности вручную.
    </p>

    <span class="sr-only" role="status">{{ lockAnnouncement }}</span>
  </section>
</template>

<style scoped lang="scss">
.err {
  display: flex;
  flex-direction: column;
  gap: 14px;
  border-color: var(--danger-line);
}

.err--blocked {
  border-color: rgba(242, 123, 128, 0.55);
}

.err__alert {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.err__head {
  display: flex;
  align-items: flex-start;
  gap: 12px;
}

.err__timer-row {
  display: flex;
  align-items: center;
  gap: 8px;
}

.err__icon {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex: none;
  width: 44px;
  height: 44px;
  border: 1px solid var(--danger-line);
  border-radius: 12px;
  background: var(--danger-soft);
  color: var(--danger);
}

.eyebrow--danger {
  color: var(--danger);
}

.err__title {
  margin-top: 2px;
  font-size: 20px;
  font-weight: 650;
  line-height: 1.25;
}

.err__dest {
  margin-top: 4px;
  overflow-wrap: anywhere;
}

.err__timer {
  flex: none;
}

.err__desc {
  color: var(--text-soft);
  font-size: 13.5px;
  line-height: 1.55;
}

.err__host {
  display: flex;
  align-items: center;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: 10px 18px;
}

.err__host-name {
  color: var(--text);
  font-size: 13.5px;
  font-weight: 650;
  overflow-wrap: anywhere;
}

.err__host-addr {
  margin-top: 2px;
  color: var(--text-muted);
  font-size: 12px;
  overflow-wrap: anywhere;
}

.err__meta {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}

.err__detail {
  color: var(--text-muted);
  font-size: 12px;
  line-height: 1.5;
  overflow-wrap: anywhere;
}

.err__detail code {
  color: var(--text-soft);
}

.err__actions {
  display: flex;
  flex-wrap: wrap;
  gap: 10px;
  margin-top: 2px;
}

.err__actions .btn {
  max-width: 100%;
  white-space: normal;
  text-align: center;
  line-height: 1.25;
}
</style>
