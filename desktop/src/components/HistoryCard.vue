<script setup lang="ts">
import { computed, ref } from 'vue';
import Icon from './Icon.vue';
import HistoryList from './HistoryList.vue';
import ConfirmDialog from './ConfirmDialog.vue';
import { clearHistoryEntries, refreshHistoryEntries } from '@/actions';
import { HISTORY_LIMIT, pushToast, state } from '@/store';

const busy = ref<'refresh' | 'clear' | null>(null);
const confirmOpen = ref(false);

const entries = computed(() => state.history);

async function refresh(): Promise<void> {
  if (busy.value !== null) return;
  busy.value = 'refresh';
  const result = await refreshHistoryEntries();
  busy.value = null;
  if (!result.ok) pushToast('error', `Не удалось обновить историю: ${result.error.message}`);
}

async function clear(): Promise<void> {
  if (busy.value !== null) return;
  confirmOpen.value = false;
  busy.value = 'clear';
  const result = await clearHistoryEntries();
  busy.value = null;
  if (result.ok) {
    pushToast('success', 'История подключений очищена.');
  } else {
    pushToast('error', `Не удалось очистить историю: ${result.error.message}`);
  }
}
</script>

<template>
  <section class="card history-card" aria-labelledby="history-card-title">
    <div class="card__head">
      <div>
        <p class="eyebrow eyebrow--muted">Журнал</p>
        <h2 id="history-card-title" class="card__title">История подключений</h2>
        <p class="card__sub">
          Хранятся последние {{ HISTORY_LIMIT }} событий — входящие и исходящие сеансы без содержимого экрана и паролей.
        </p>
      </div>
      <div class="history-card__actions">
        <span class="badge mono">{{ entries.length }} / {{ HISTORY_LIMIT }}</span>
        <button type="button" class="btn btn--sm" :disabled="busy !== null" @click="refresh">
          <span v-if="busy === 'refresh'" class="spin" aria-hidden="true"></span>
          <Icon v-else name="refresh" :size="14" />
          Обновить
        </button>
        <button
          type="button"
          class="btn btn--danger btn--sm"
          :disabled="busy !== null || entries.length === 0"
          @click="confirmOpen = true"
        >
          <Icon name="trash" :size="14" />
          Очистить
        </button>
      </div>
    </div>

    <HistoryList :entries="entries" scrollable />

    <ConfirmDialog
      :open="confirmOpen"
      title="Очистить историю подключений?"
      message="Все записи журнала будут удалены без возможности восстановления. Активные сеансы это не затронет."
      confirm-label="Очистить"
      :danger="true"
      @confirm="clear"
      @cancel="confirmOpen = false"
    />
  </section>
</template>

<style scoped lang="scss">
.history-card {
  display: flex;
  flex-direction: column;
  gap: 14px;
}

.history-card .card__head {
  margin-bottom: 0;
}

.history-card__actions {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
}

@media (max-width: 680px) {
  .history-card__actions {
    width: 100%;
  }
}
</style>
