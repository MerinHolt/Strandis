<script setup lang="ts">
import { computed, onBeforeUnmount, ref } from 'vue';
import Icon from './Icon.vue';
import CopyField from './CopyField.vue';
import ToggleSwitch from './ToggleSwitch.vue';
import ConfirmDialog from './ConfirmDialog.vue';
import { approveHostRequest, setHostControl, stopHost } from '@/actions';
import { copyToClipboard } from '@/clipboard';
import { buildInvite, formatHostPort, pickPrimaryAddress } from '@/format';
import { authModeLabel } from '@/labels';
import { pushToast, state } from '@/store';

const host = computed(() => state.host);
const controllerActive = computed(() => state.host?.controllerName != null);
const pending = computed(() => state.host?.pendingApproval ?? null);
const paused = computed(() => state.host?.paused === true);
const primaryAddress = computed(() => (host.value ? pickPrimaryAddress(host.value.addresses) : null));
const endpoint = computed(() => {
  const current = host.value;
  if (!current) return null;
  const address = primaryAddress.value ?? current.hostName ?? state.settings?.hostName ?? null;
  return formatHostPort(address, current.port);
});
const invite = computed(() => {
  const current = host.value;
  if (!current || !current.running) return null;
  if (primaryAddress.value && current.pin) {
    const built = buildInvite(primaryAddress.value, current.port, current.pin);
    if (built) return built;
  }
  return current.invite;
});
const authLabel = computed(() => (host.value ? authModeLabel(host.value.authMode, state.settings?.passwordMode) : '—'));
const passwordMode = computed(() => state.settings?.passwordMode ?? null);
const sessionPassword = computed(() => host.value?.sessionPassword ?? null);
const showPassword = computed(
  () => passwordMode.value === 'session' && sessionPassword.value !== null && sessionPassword.value.length > 0,
);
const waitingHint = computed(() => {
  if (passwordMode.value === 'approval' || host.value?.authMode === 'approval') {
    return 'Отправьте приглашение клиенту — пароль не требуется. Когда он подключится, здесь появится запрос подтверждения.';
  }
  if (showPassword.value) {
    return 'Отправьте приглашение и сессионный пароль клиенту. Когда он подключится, здесь появится активный сеанс.';
  }
  return 'Отправьте приглашение клиенту; он введёт постоянный пароль из настроек. Когда он подключится, здесь появится активный сеанс.';
});

const controlBusy = ref(false);
const stopBusy = ref(false);
const approveBusy = ref(false);
const confirmStopOpen = ref(false);
const copied = ref(false);
let copyTimer: number | null = null;

async function onControl(control: boolean): Promise<void> {
  if (controlBusy.value) return;
  controlBusy.value = true;
  const result = await setHostControl(control);
  controlBusy.value = false;
  if (result.ok) {
    pushToast(
      'success',
      control ? 'Управление для клиента разрешено.' : 'Клиент переведён в режим только просмотра.',
    );
  } else {
    pushToast('error', `Не удалось изменить разрешение: ${result.error.message}`);
  }
}

async function copyPassword(value: string): Promise<void> {
  const ok = await copyToClipboard(value);
  if (!ok) {
    pushToast('error', 'Не удалось скопировать пароль в буфер обмена.');
    return;
  }
  copied.value = true;
  if (copyTimer !== null) window.clearTimeout(copyTimer);
  copyTimer = window.setTimeout(() => {
    copied.value = false;
    copyTimer = null;
  }, 1600);
}

function requestStop(): void {
  if (stopBusy.value) return;
  if (controllerActive.value) {
    confirmStopOpen.value = true;
    return;
  }
  void stop();
}

async function confirmStop(): Promise<void> {
  confirmStopOpen.value = false;
  await stop();
}

async function stop(): Promise<void> {
  if (stopBusy.value) return;
  stopBusy.value = true;
  const result = await stopHost();
  stopBusy.value = false;
  if (result.ok) {
    pushToast('success', 'Хост остановлен. Активные сеансы завершены.');
  } else {
    pushToast('error', `Не удалось остановить хост: ${result.error.message}`);
  }
}

onBeforeUnmount(() => {
  if (copyTimer !== null) window.clearTimeout(copyTimer);
});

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
</script>

<template>
  <div class="host-panel">
    <div class="host-panel__head">
      <div class="host-panel__identity">
        <span class="host-panel__icon" aria-hidden="true"><Icon name="computer" :size="20" /></span>
        <div class="grow">
          <p class="eyebrow">Хост запущен</p>
          <h2 class="host-panel__title">{{ controllerActive ? `Подключён: ${host?.controllerName}` : 'Ожидание подключения клиента…' }}</h2>
          <p class="host-panel__sub">
            {{ host?.hostName || state.settings?.hostName || 'Этот компьютер' }}
            <span v-if="endpoint" class="mono">· {{ endpoint }}</span>
            · {{ authLabel }}
          </p>
        </div>
      </div>
      <div class="host-panel__pills">
        <span v-if="controllerActive" class="badge badge--accent">
          <span class="mono">Сессия {{ host?.sessionId ?? '—' }}</span>
        </span>
        <span v-if="controllerActive" class="badge" :class="paused ? 'badge--warn' : 'badge--success'">
          {{ paused ? 'Поток приостановлен' : 'Поток активен' }}
        </span>
        <button type="button" class="btn btn--danger btn--sm" :disabled="stopBusy" @click="requestStop">
          <span v-if="stopBusy" class="spin" aria-hidden="true"></span>
          <Icon v-else name="stop" :size="14" />
          Остановить хост
        </button>
      </div>
    </div>

    <div v-if="pending" class="host-panel__pending" role="alert">
      <div class="grow">
        <p class="eyebrow">Запрос на подключение</p>
        <p class="host-panel__pending-name">{{ pending.clientName || 'Неизвестный клиент' }}</p>
        <p class="mono host-panel__pending-addr">{{ pending.remoteAddress }}</p>
      </div>
      <div class="host-panel__pending-actions">
        <button type="button" class="btn btn--primary" :disabled="approveBusy" @click="decide(pending.requestId, true)">
          <span v-if="approveBusy" class="spin" aria-hidden="true"></span>
          <Icon v-else name="check" :size="16" />
          Разрешить
        </button>
        <button type="button" class="btn btn--danger" :disabled="approveBusy" @click="decide(pending.requestId, false)">
          <Icon name="close" :size="16" />
          Запретить
        </button>
      </div>
    </div>

    <div v-if="controllerActive" class="host-panel__control">
      <ToggleSwitch :model-value="host?.control === true" :disabled="controlBusy" label="Разрешить управление" description="Если выключено, клиент видит экран, но не может управлять клавиатурой и мышью." @update:model-value="onControl" />
    </div>

    <div v-if="!controllerActive" class="note note--accent">
      <Icon class="note__icon" name="info" :size="16" />
      <span>{{ waitingHint }}</span>
    </div>

    <div class="host-panel__grid">
      <div class="host-panel__block">
        <h3 class="host-panel__block-title">Приглашение</h3>
        <CopyField v-if="invite" :value="invite" copy-label="Копировать приглашение" />
        <p v-else class="note note--warn">
          <Icon class="note__icon" name="alert" :size="16" />
          <span>Приглашение недоступно: {{ primaryAddress ? 'отпечаток хоста ещё не готов.' : 'не найден сетевой адрес.' }}</span>
        </p>
        <div class="host-panel__addr-list">
          <span class="faint small">Адреса хоста</span>
          <div class="host-panel__chips">
            <span v-for="address in host?.addresses ?? []" :key="address" class="mono host-chip">{{ address }}</span>
            <span v-if="(host?.addresses ?? []).length === 0" class="faint small">адреса не найдены</span>
          </div>
        </div>
      </div>

      <div class="host-panel__block">
        <h3 class="host-panel__block-title">{{ showPassword ? 'Сессионный пароль' : 'Режим входа' }}</h3>
        <template v-if="showPassword && sessionPassword">
          <div class="host-panel__password">
            <span class="mono host-panel__password-value">{{ sessionPassword }}</span>
            <button type="button" class="btn btn--ghost btn--icon" :aria-label="copied ? 'Пароль скопирован' : 'Скопировать сессионный пароль'" @click="copyPassword(sessionPassword)">
              <Icon :name="copied ? 'check' : 'copy'" :size="16" />
            </button>
          </div>
          <p class="field__hint">Пароль действует до остановки хоста или обновления в разделе «Этот компьютер».</p>
        </template>
        <p v-else-if="passwordMode === 'approval' || host?.authMode === 'approval'" class="field__hint">
          Каждое подключение подтверждается вручную на этом компьютере. Пароль не требуется.
        </p>
        <p v-else class="field__hint">
          Используется постоянный пароль из настроек. Клиент вводит его после подтверждения кода безопасности.
        </p>
      </div>
    </div>

    <ConfirmDialog
      :open="confirmStopOpen"
      title="Остановить хост с активным сеансом?"
      :message="`Клиент «${host?.controllerName ?? 'подключённый клиент'}» будет отключён, текущий сеанс завершится и порт хоста закроется.`"
      confirm-label="Остановить хост"
      :danger="true"
      @confirm="confirmStop"
      @cancel="confirmStopOpen = false"
    />
  </div>
</template>

<style scoped lang="scss">
.host-panel {
  display: flex;
  flex-direction: column;
  gap: 16px;
}

.host-panel__head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: 12px 18px;
}

.host-panel__identity {
  display: flex;
  align-items: flex-start;
  gap: 12px;
  flex: 1 1 340px;
  min-width: 0;
}

.host-panel__icon {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex: none;
  width: 42px;
  height: 42px;
  border: 1px solid var(--accent-line);
  border-radius: 12px;
  background: var(--accent-soft);
  color: var(--accent-strong);
}

.host-panel__title {
  margin-top: 2px;
  font-size: 18px;
  font-weight: 650;
  line-height: 1.3;
  overflow-wrap: anywhere;
}

.host-panel__sub {
  margin-top: 4px;
  color: var(--text-muted);
  font-size: 12.5px;
  overflow-wrap: anywhere;
}

.host-panel__pills {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
}

.host-panel__pending {
  display: flex;
  align-items: center;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: 12px 16px;
  padding: 13px 14px;
  border: 1px solid var(--warning-line);
  border-radius: 12px;
  background: var(--warning-soft);
}

.host-panel__pending-name {
  margin-top: 3px;
  color: var(--text);
  font-size: 14.5px;
  font-weight: 650;
  overflow-wrap: anywhere;
}

.host-panel__pending-addr {
  margin-top: 2px;
  color: var(--text-muted);
  font-size: 12px;
}

.host-panel__pending-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}

.host-panel__control {
  padding: 12px 14px;
  border: 1px solid var(--border);
  border-radius: 11px;
  background: var(--bg-elevated);
}

.host-panel__grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 18px;
}

.host-panel__block {
  display: flex;
  flex-direction: column;
  gap: 9px;
  min-width: 0;
}

.host-panel__block-title {
  font-size: 13px;
  font-weight: 650;
  color: var(--text);
}

.host-panel__addr-list {
  display: flex;
  flex-direction: column;
  gap: 5px;
  margin-top: 2px;
}

.host-panel__chips {
  display: flex;
  flex-wrap: wrap;
  gap: 5px;
}

.host-chip {
  padding: 2px 7px;
  border: 1px solid var(--border);
  border-radius: 6px;
  background: var(--surface-2);
  color: var(--text-soft);
  font-size: 11.5px;
  overflow-wrap: anywhere;
}

.host-panel__password {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 10px 10px 10px 16px;
  border: 1px solid var(--accent-line);
  border-radius: 12px;
  background: var(--surface-inset);
}

.host-panel__password-value {
  color: var(--accent-strong);
  font-size: clamp(22px, 2.8vw, 30px);
  font-weight: 700;
  letter-spacing: 0.1em;
  line-height: 1.25;
  overflow-wrap: anywhere;
}

@media (max-width: 900px) {
  .host-panel__grid {
    grid-template-columns: 1fr;
  }
}
</style>
