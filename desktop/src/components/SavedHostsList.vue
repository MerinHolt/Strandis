<script setup lang="ts">
import { computed, ref } from 'vue';
import Icon from './Icon.vue';
import EmptyState from './EmptyState.vue';
import SafetyCode from './SafetyCode.vue';
import ConfirmDialog from './ConfirmDialog.vue';
import { connectClient, removeSavedHost, resetSavedHostTrust } from '@/actions';
import { formatHostPort, formatTimestamp, isTrustedSavedHost, savedHostSafetyCode } from '@/format';
import { pushToast, state } from '@/store';
import type { SavedHost } from '@/api';

const props = withDefaults(
  defineProps<{
    highlightId?: string | null;
  }>(),
  { highlightId: null },
);

const busyId = ref<string | null>(null);
const deleteTarget = ref<SavedHost | null>(null);
const hosts = computed(() => state.savedHosts);

function titleFor(host: SavedHost): string {
  return host.label.trim().length > 0 ? host.label : formatHostPort(host.host, host.port);
}

const deleteMessage = computed(() => {
  const target = deleteTarget.value;
  if (!target) return '';
  return `Запись «${titleFor(target)}» (${formatHostPort(target.host, target.port)}) и сохранённый отпечаток будут удалены. При следующем подключении потребуется подтвердить код безопасности заново.`;
});

async function connect(host: SavedHost): Promise<void> {
  if (busyId.value !== null) return;
  busyId.value = host.id;
  const trusted = isTrustedSavedHost(host);
  await connectClient({
    host: host.host,
    port: host.port,
    pin: trusted ? host.pin : null,
    savedHostId: host.id,
    label: host.label.trim().length > 0 ? host.label : null,
  });
  busyId.value = null;
}

function askDelete(host: SavedHost): void {
  if (busyId.value !== null) return;
  deleteTarget.value = host;
}

async function confirmDelete(): Promise<void> {
  const target = deleteTarget.value;
  if (!target || busyId.value !== null) return;
  deleteTarget.value = null;
  busyId.value = target.id;
  const result = await removeSavedHost(target.id);
  busyId.value = null;
  if (result.ok) {
    pushToast('success', `Сохранённый хост «${titleFor(target)}» удалён.`);
  } else {
    pushToast('error', `Не удалось удалить хост: ${result.error.message}`);
  }
}

async function resetTrust(host: SavedHost): Promise<void> {
  if (busyId.value !== null) return;
  busyId.value = host.id;
  const result = await resetSavedHostTrust(host.id);
  busyId.value = null;
  if (result.ok) {
    pushToast('success', 'Доверие сброшено. При следующем подключении потребуется подтвердить код безопасности.');
  } else {
    pushToast('error', `Не удалось сбросить доверие: ${result.error.message}`);
  }
}
</script>

<template>
  <div class="saved">
    <EmptyState
      v-if="hosts.length === 0"
      icon="connect"
      title="Сохранённых хостов нет"
      text="Подключитесь к хосту по приглашению или вручную и сохраните пин при первом подтверждении."
      compact
    />
    <ul v-else class="saved__list">
      <li
        v-for="host in hosts"
        :key="host.id"
        class="saved__item"
        :class="{ 'saved__item--attention': highlightId === host.id }"
      >
        <div class="saved__top">
          <div class="saved__main">
            <div class="saved__name-row">
              <span class="saved__name">{{ titleFor(host) }}</span>
              <span v-if="!isTrustedSavedHost(host)" class="badge badge--warn">Не доверен</span>
              <span v-else-if="highlightId === host.id" class="badge badge--danger">Пин не совпал</span>
            </div>
            <span class="mono saved__addr">{{ formatHostPort(host.host, host.port) }}</span>
          </div>
          <SafetyCode
            v-if="isTrustedSavedHost(host)"
            :code="savedHostSafetyCode(host)"
            size="sm"
            label="Код безопасности"
          />
          <span v-else class="saved__untrusted">Пин не сохранён</span>
        </div>

        <p v-if="!isTrustedSavedHost(host)" class="saved__hint">
          Прямое подключение отключено. Нажмите «Подтвердить заново» и сравните код безопасности с экраном хоста.
        </p>
        <p v-else-if="highlightId === host.id" class="saved__hint saved__hint--danger">
          Сохранённый отпечаток не совпал с сертификатом хоста. Сбросьте доверие и подтвердите новый код вручную.
        </p>

        <div class="saved__foot">
          <span class="saved__meta">
            {{ host.lastConnectedAt ? `Было подключение: ${formatTimestamp(host.lastConnectedAt)}` : 'Ещё не подключались' }}
          </span>
          <div class="saved__actions">
            <button
              type="button"
              class="btn btn--primary btn--sm"
              :disabled="busyId !== null"
              @click="connect(host)"
            >
              <span v-if="busyId === host.id" class="spin" aria-hidden="true"></span>
              <Icon v-else :name="isTrustedSavedHost(host) ? 'play' : 'shield'" :size="14" />
              {{ isTrustedSavedHost(host) ? 'Подключить' : 'Подтвердить заново' }}
            </button>
            <button
              v-if="isTrustedSavedHost(host)"
              type="button"
              class="btn btn--sm"
              :disabled="busyId !== null"
              @click="resetTrust(host)"
            >
              <span v-if="busyId === host.id" class="spin" aria-hidden="true"></span>
              <Icon v-else name="shield" :size="14" />
              Сбросить доверие
            </button>
            <button
              type="button"
              class="btn btn--ghost btn--sm saved__remove"
              :disabled="busyId !== null"
              :aria-label="`Удалить сохранённый хост ${titleFor(host)}`"
              @click="askDelete(host)"
            >
              <Icon name="trash" :size="14" />
              Удалить
            </button>
          </div>
        </div>
      </li>
    </ul>

    <ConfirmDialog
      :open="deleteTarget !== null"
      title="Удалить сохранённый хост?"
      :message="deleteMessage"
      confirm-label="Удалить"
      :danger="true"
      @confirm="confirmDelete"
      @cancel="deleteTarget = null"
    />
  </div>
</template>

<style scoped lang="scss">
.saved {
  min-width: 0;
}

.saved__list {
  display: flex;
  flex-direction: column;
  gap: 9px;
  margin: 0;
  padding: 0;
  list-style: none;
}

.saved__item {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 12px 13px;
  border: 1px solid var(--border);
  border-radius: 11px;
  background: var(--bg-elevated);
}

.saved__item--attention {
  border-color: var(--danger-line);
  background: rgba(60, 20, 26, 0.45);
}

.saved__top {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 10px 14px;
  flex-wrap: wrap;
}

.saved__main {
  display: flex;
  flex-direction: column;
  gap: 3px;
  min-width: 0;
}

.saved__name-row {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
}

.saved__name {
  color: var(--text);
  font-size: 13.5px;
  font-weight: 650;
  overflow-wrap: anywhere;
}

.saved__addr {
  color: var(--text-muted);
  font-size: 12px;
  overflow-wrap: anywhere;
}

.saved__untrusted {
  color: var(--warning);
  font-size: 11.5px;
  font-weight: 600;
  white-space: nowrap;
}

.saved__hint {
  color: var(--text-muted);
  font-size: 12px;
  line-height: 1.45;
}

.saved__hint--danger {
  color: #ffc4c6;
}

.saved__foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: 8px 12px;
}

.saved__meta {
  color: var(--text-faint);
  font-size: 11.5px;
}

.saved__actions {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}

.saved__remove {
  color: var(--text-muted);
}

.saved__remove:hover:not(:disabled) {
  color: var(--danger);
  background: var(--danger-soft);
  border-color: var(--danger-line);
}
</style>
