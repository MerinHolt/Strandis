<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref } from 'vue';
import Icon from './Icon.vue';
import CopyField from './CopyField.vue';
import HostAuthBlock from './HostAuthBlock.vue';
import InviteQr from './InviteQr.vue';
import ConfirmDialog from './ConfirmDialog.vue';
import { startHost, stopHost } from '@/actions';
import { copyToClipboard } from '@/clipboard';
import { buildInvite, pickPrimaryAddress } from '@/format';
import { authModeLabel } from '@/labels';
import { pushToast, state } from '@/store';

const host = computed(() => state.host);
const settings = computed(() => state.settings);
const running = computed(() => state.host?.running === true);
const controllerActive = computed(() => state.host?.controllerName != null);
const busy = ref(false);
const confirmStopOpen = ref(false);
const copiedKey = ref<string | null>(null);
const copyAnnouncement = ref('');
let copyTimer: number | null = null;

const displayName = computed(() => host.value?.hostName || settings.value?.hostName || '—');
const displayPort = computed(() => host.value?.port ?? settings.value?.port ?? '—');
const authLabel = computed(() => {
  if (!host.value) return '—';
  return authModeLabel(host.value.authMode, settings.value?.passwordMode);
});

// Exclude tunnel, loopback and link-local addresses when a physical LAN address is available.
const tunAddresses = computed(() => {
  const set = new Set<string>();
  for (const adapter of state.network?.adapters ?? []) {
    if (!adapter.isTunLike) continue;
    for (const address of adapter.ipv4) set.add(address);
  }
  return set;
});
const addressState = computed(() => {
  const raw = host.value?.addresses ?? [];
  const tun = tunAddresses.value;
  const uniqueRaw = raw.filter((address, index) => raw.indexOf(address) === index);
  const usable = uniqueRaw.filter(
    (address) =>
      !tun.has(address) &&
      address !== '::1' &&
      !address.startsWith('127.') &&
      !address.startsWith('169.254.'),
  );
  return {
    hasLanAddress: usable.length > 0,
    addresses: usable.length > 0 ? usable : uniqueRaw,
  };
});
const addresses = computed(() => addressState.value.addresses);
const hasLanAddress = computed(() => addressState.value.hasLanAddress);
const primaryAddress = computed(() => pickPrimaryAddress(addresses.value));
const orderedAddresses = computed(() => {
  const list = addresses.value;
  const primary = primaryAddress.value;
  if (!primary) return list;
  return [primary, ...list.filter((address) => address !== primary)];
});
const vpnDetected = computed(
  () => state.network?.adapters.some((adapter) => adapter.isUp && adapter.isTunLike && adapter.ipv4.length > 0) === true,
);
const vpnNote = computed(() => {
  if (!vpnDetected.value) return null;
  if (hasLanAddress.value) return 'Обнаружен VPN/TUN. Для подключения используется адрес локальной сети.';
  return 'LAN-адрес не найден. Используется адрес VPN/TUN — подключение с других устройств может быть недоступно.';
});
const invite = computed(() => {
  const current = host.value;
  if (!current || !current.running) return null;
  if (current.invite) return current.invite;
  if (primaryAddress.value && current.pin) {
    return buildInvite(primaryAddress.value, current.port, current.pin);
  }
  return null;
});
const noInviteHint = computed(() => {
  if (!host.value) return 'локальное ядро недоступно.';
  if (!primaryAddress.value && host.value.addresses.length === 0) {
    return 'не найден сетевой адрес. Проверьте подключение к локальной сети.';
  }
  if (!host.value.pin) return 'идентификатор безопасности ещё не сформирован.';
  return 'не удалось построить приглашение для доступных адресов.';
});

function requestToggle(): void {
  if (busy.value) return;
  if (running.value && controllerActive.value) {
    confirmStopOpen.value = true;
    return;
  }
  void toggleHost();
}

async function confirmStop(): Promise<void> {
  confirmStopOpen.value = false;
  if (!running.value) return;
  await toggleHost();
}

async function toggleHost(): Promise<void> {
  if (busy.value) return;
  const wasRunning = running.value;
  busy.value = true;
  const result = wasRunning ? await stopHost() : await startHost();
  busy.value = false;
  if (result.ok) {
    pushToast('success', wasRunning ? 'Хост остановлен.' : 'Хост запущен и принимает подключения.');
  } else {
    pushToast('error', `Не удалось ${wasRunning ? 'остановить' : 'запустить'} хост: ${result.error.message}`);
  }
}

async function announceCopy(message: string): Promise<void> {
  copyAnnouncement.value = '';
  await nextTick();
  copyAnnouncement.value = message;
}

async function copyValue(text: string, key: string, what: string): Promise<void> {
  const ok = await copyToClipboard(text);
  if (!ok) {
    void announceCopy(`Не удалось скопировать ${what}.`);
    pushToast('error', `Не удалось скопировать ${what} в буфер обмена.`);
    return;
  }
  copiedKey.value = key;
  if (copyTimer !== null) window.clearTimeout(copyTimer);
  copyTimer = window.setTimeout(() => {
    copiedKey.value = null;
    copyAnnouncement.value = '';
    copyTimer = null;
  }, 1600);
  const label = what === 'адрес' ? 'Адрес' : what;
  await announceCopy(`${label} скопирован.`);
}

onBeforeUnmount(() => {
  if (copyTimer !== null) window.clearTimeout(copyTimer);
});
</script>

<template>
  <section class="card host" aria-labelledby="host-title">
    <span class="sr-only" role="status" aria-atomic="true">{{ copyAnnouncement }}</span>
    <div class="host__top">
      <div class="host__identity">
        <span class="host__icon" :class="{ 'host__icon--on': running }" aria-hidden="true">
          <Icon name="power" :size="22" />
        </span>
        <div class="grow">
          <h2 id="host-title" class="host__title">{{ running ? 'Хост запущен' : 'Хост остановлен' }}</h2>
          <p class="card__sub">
            {{
              running
                ? 'Принимает подключения в локальной сети.'
                : 'Запустите, чтобы разрешить входящие подключения.'
            }}
          </p>
          <p class="host__meta">
            <span>Имя: {{ displayName }}</span>
            <span aria-hidden="true">·</span>
            <span>Порт: <span class="mono">{{ displayPort }}</span></span>
            <span aria-hidden="true">·</span>
            <span>Вход: {{ authLabel }}</span>
          </p>
        </div>
      </div>
      <button
        type="button"
        class="btn btn--lg host__toggle"
        :class="running ? 'btn--danger' : 'btn--primary'"
        :disabled="busy"
        @click="requestToggle"
      >
        <span v-if="busy" class="spin" aria-hidden="true"></span>
        <Icon v-else :name="running ? 'stop' : 'play'" :size="17" />
        {{ running ? 'Остановить хост' : 'Запустить хост' }}
      </button>
    </div>

    <div v-if="host?.error" class="note note--danger" role="alert">
      <Icon class="note__icon" name="alert" :size="16" />
      <span>Ошибка хоста: {{ host.error }}</span>
    </div>

    <div v-if="running" class="host__block">
      <h3 class="host__block-title">Приглашение</h3>
      <div v-if="invite" class="host__invite">
        <CopyField class="host__invite-main" :value="invite" copy-label="Копировать приглашение" />
        <InviteQr :value="invite" />
      </div>
      <div v-else class="note note--warn" role="status">
        <Icon class="note__icon" name="alert" :size="16" />
        <span>Приглашение недоступно: {{ noInviteHint }}</span>
      </div>
      <p class="field__hint">
        Содержит адрес, порт и отпечаток. Пароль не передаётся.
        <template v-if="primaryAddress">
          Адрес подключения: <span class="mono">{{ primaryAddress }}</span>.
        </template>
      </p>
    </div>

    <HostAuthBlock />

    <div v-if="running" class="host__block">
      <h3 class="host__block-title">Сетевые адреса</h3>
      <ul v-if="orderedAddresses.length > 0" class="addresses">
        <li v-for="address in orderedAddresses" :key="address" class="addresses__item">
          <span class="mono addresses__value">{{ address }}</span>
          <span v-if="address === primaryAddress" class="badge badge--accent">Основной</span>
          <button
            type="button"
            class="btn btn--ghost btn--icon btn--sm"
            :aria-label="copiedKey === `addr-${address}` ? 'Адрес скопирован' : `Скопировать адрес ${address}`"
            @click="copyValue(address, `addr-${address}`, 'адрес')"
          >
            <Icon :name="copiedKey === `addr-${address}` ? 'check' : 'copy'" :size="14" />
          </button>
        </li>
      </ul>
      <p v-else class="field__hint">Сетевые адреса не найдены. Проверьте подключение к локальной сети.</p>
      <div v-if="vpnNote && orderedAddresses.length > 0" class="note note--warn host__vpn" role="status">
        <Icon class="note__icon" name="info" :size="15" />
        <span>{{ vpnNote }}</span>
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
  </section>
</template>

<style scoped lang="scss">
.host {
  display: flex;
  flex-direction: column;
  gap: 16px;
}

.host__top {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: 14px 20px;
}

.host__identity {
  display: flex;
  align-items: flex-start;
  gap: 12px;
  flex: 1 1 360px;
  min-width: 0;
}

.host__icon {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex: none;
  width: 46px;
  height: 46px;
  border: 1px solid var(--border-strong);
  border-radius: 13px;
  background: var(--surface-2);
  color: var(--text-muted);
}

.host__icon--on {
  border-color: var(--accent-line);
  background: var(--accent-soft);
  color: var(--accent-strong);
}

.host__title {
  margin-top: 2px;
  font-size: 22px;
  font-weight: 650;
  line-height: 1.2;
}

.host__meta {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 4px 8px;
  margin-top: 6px;
  color: var(--text-faint);
  font-size: 12px;
}

.host__toggle {
  flex: none;
  min-width: 196px;
}

.host__block {
  display: flex;
  flex-direction: column;
  gap: 9px;
  padding-top: 16px;
  border-top: 1px solid var(--border);
}

.host__block-title {
  font-size: 13.5px;
  font-weight: 650;
  color: var(--text);
}

.host__invite {
  display: flex;
  align-items: flex-start;
  flex-wrap: wrap;
  gap: 14px 18px;
}

.host__invite-main {
  flex: 1 1 260px;
  min-width: 0;
}

.addresses {
  display: flex;
  flex-direction: column;
  gap: 6px;
  margin: 0;
  padding: 0;
  list-style: none;
}

.addresses__item {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 4px 5px 4px 12px;
  border: 1px solid var(--border);
  border-radius: 9px;
  background: var(--surface-inset);
}

.addresses__value {
  flex: 1 1 auto;
  min-width: 0;
  color: var(--text);
  font-size: 13px;
  overflow-wrap: anywhere;
}

.host__vpn {
  padding: 8px 11px;
  font-size: 12px;
}

@media (max-width: 720px) {
  .host__toggle {
    width: 100%;
  }

  .host__invite {
    justify-content: center;
  }

  .host__invite-main {
    flex-basis: 100%;
  }
}
</style>
