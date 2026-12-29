<script setup lang="ts">
import { computed, ref } from 'vue';
import Icon from './Icon.vue';
import EmptyState from './EmptyState.vue';
import SafetyCode from './SafetyCode.vue';
import ConfirmDialog from './ConfirmDialog.vue';
import { removeSavedHost, resetSavedHostTrust } from '@/actions';
import { formatHostPort, formatTimestamp, isTrustedSavedHost, savedHostSafetyCode } from '@/format';
import { pushToast, state } from '@/store';
import type { SavedHost } from '@/api';

const busyId = ref<string | null>(null);
const deleteTarget = ref<SavedHost | null>(null);

const hosts = computed(() => state.savedHosts);

function titleFor(host: SavedHost): string {
  return host.label.trim().length > 0 ? host.label : formatHostPort(host.host, host.port);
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

const deleteMessage = computed(() => {
  const target = deleteTarget.value;
  if (!target) return '';
  return `Запись «${titleFor(target)}» (${formatHostPort(target.host, target.port)}) и сохранённый отпечаток будут удалены. При следующем подключении потребуется подтвердить код безопасности заново.`;
});
</script>

<template>
  <section class="card saved-manager" aria-labelledby="saved-manager-title">
    <div class="card__head">
      <div>
        <p class="eyebrow eyebrow--muted">Доверие</p>
        <h2 id="saved-manager-title" class="card__title">Сохранённые хосты</h2>
        <p class="card__sub">Адреса и закреплённые отпечатки хостов, к которым вы уже подключались.</p>
      </div>
      <span class="badge">{{ hosts.length }}</span>
    </div>

    <EmptyState
      v-if="hosts.length === 0"
      icon="connect"
      title="Сохранённых хостов нет"
      text="При первом подключении к хосту отметьте «Сохранить пин и добавить в сохранённые» — запись появится здесь."
      compact
    />

    <ul v-else class="saved-manager__list">
      <li v-for="host in hosts" :key="host.id" class="saved-manager__item">
        <div class="saved-manager__top">
          <div class="saved-manager__main">
            <div class="saved-manager__name-row">
              <span class="saved-manager__name">{{ titleFor(host) }}</span>
              <span v-if="!isTrustedSavedHost(host)" class="badge badge--warn">Не доверен</span>
            </div>
            <span class="mono saved-manager__addr">{{ formatHostPort(host.host, host.port) }}</span>
          </div>
          <SafetyCode
            v-if="isTrustedSavedHost(host)"
            :code="savedHostSafetyCode(host)"
            size="sm"
            label="Код безопасности"
          />
          <span v-else class="saved-manager__untrusted">Пин не сохранён</span>
        </div>

        <p v-if="!isTrustedSavedHost(host)" class="field__hint">
          Прямое подключение по сохранённому пину отключено. Подключитесь заново и подтвердите код безопасности
          вручную, чтобы снова закрепить отпечаток.
        </p>

        <div class="saved-manager__foot">
          <span class="saved-manager__meta">
            {{
              host.lastConnectedAt
                ? `Последнее подключение: ${formatTimestamp(host.lastConnectedAt)}`
                : 'Подключений ещё не было'
            }}
          </span>
          <div class="saved-manager__actions">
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
              class="btn btn--danger btn--sm"
              :disabled="busyId !== null"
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
  </section>
</template>

<style scoped lang="scss">
.saved-manager {
  display: flex;
  flex-direction: column;
  gap: 14px;
}

.saved-manager .card__head {
  margin-bottom: 0;
}

.saved-manager__list {
  display: flex;
  flex-direction: column;
  gap: 9px;
  margin: 0;
  padding: 0;
  list-style: none;
}

.saved-manager__item {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 12px 13px;
  border: 1px solid var(--border);
  border-radius: 11px;
  background: var(--bg-elevated);
}

.saved-manager__top {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: 10px 14px;
}

.saved-manager__main {
  display: flex;
  flex-direction: column;
  gap: 3px;
  min-width: 0;
}

.saved-manager__name-row {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
}

.saved-manager__name {
  color: var(--text);
  font-size: 13.5px;
  font-weight: 650;
  overflow-wrap: anywhere;
}

.saved-manager__addr {
  color: var(--text-muted);
  font-size: 12px;
  overflow-wrap: anywhere;
}

.saved-manager__untrusted {
  color: var(--warning);
  font-size: 11.5px;
  font-weight: 600;
  white-space: nowrap;
}

.saved-manager__foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: 8px 12px;
}

.saved-manager__meta {
  color: var(--text-faint);
  font-size: 11.5px;
}

.saved-manager__actions {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}
</style>
