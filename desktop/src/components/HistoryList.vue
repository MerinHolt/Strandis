<script setup lang="ts">
import { computed } from 'vue';
import EmptyState from './EmptyState.vue';
import { formatHostPort, formatTimestamp } from '@/format';
import { historyDirectionLabel, historyResultLabel } from '@/labels';
import type { HistoryEntry } from '@/api';

const props = withDefaults(
  defineProps<{
    entries: readonly HistoryEntry[];
    limit?: number;
    scrollable?: boolean;
  }>(),
  { limit: 0, scrollable: false },
);

const visible = computed(() => (props.limit > 0 ? props.entries.slice(0, props.limit) : props.entries));

function toneFor(result: HistoryEntry['result']): string {
  switch (result) {
    case 'connected':
      return 'badge--success';
    case 'authFailed':
      return 'badge--danger';
    case 'error':
      return 'badge--danger';
    case 'disconnected':
      return '';
  }
}
</script>

<template>
  <div class="history">
    <EmptyState
      v-if="visible.length === 0"
      icon="list"
      title="История подключений пуста"
      text="Здесь появятся последние входящие и исходящие сеансы."
      compact
    />
    <div v-else class="history__scroll" :class="{ 'history__scroll--limited': scrollable }">
      <div class="history__head" aria-hidden="true">
        <span>Время</span>
        <span>Событие</span>
        <span class="history__head-right">Итог</span>
      </div>
      <ul class="history__list">
        <li v-for="entry in visible" :key="entry.id" class="history__row">
          <time class="history__time mono" :datetime="entry.timestamp">{{ formatTimestamp(entry.timestamp) }}</time>
          <div class="history__main">
            <div class="history__line">
              <span class="history__peer">{{ entry.peer || 'Без имени' }}</span>
              <span class="badge history__dir">{{ historyDirectionLabel(entry.direction) }}</span>
            </div>
            <div class="history__sub">
              <span class="mono">{{ formatHostPort(entry.host, entry.port) }}</span>
              <span v-if="entry.detail"> — {{ entry.detail }}</span>
            </div>
          </div>
          <span class="badge history__result" :class="toneFor(entry.result)">
            {{ historyResultLabel(entry.result) }}
          </span>
        </li>
      </ul>
    </div>
  </div>
</template>

<style scoped lang="scss">
.history {
  min-width: 0;
}

.history__scroll--limited {
  max-height: 440px;
  overflow-y: auto;
  padding-right: 4px;
}

.history__head,
.history__row {
  display: grid;
  grid-template-columns: 126px minmax(0, 1fr) auto;
  align-items: start;
  gap: 12px;
}

.history__head {
  padding: 0 4px 7px;
  color: var(--text-faint);
  font-size: 10.5px;
  font-weight: 650;
  letter-spacing: 0.1em;
  text-transform: uppercase;
}

.history__head-right {
  text-align: right;
}

.history__list {
  margin: 0;
  padding: 0;
  list-style: none;
  border-top: 1px solid var(--border);
}

.history__row {
  padding: 10px 4px;
  border-bottom: 1px solid var(--border);
}

.history__row:last-child {
  border-bottom: 0;
  padding-bottom: 2px;
}

.history__time {
  color: var(--text-muted);
  font-size: 11.5px;
  line-height: 1.65;
  white-space: nowrap;
}

.history__main {
  min-width: 0;
}

.history__line {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
}

.history__peer {
  color: var(--text);
  font-size: 13px;
  font-weight: 600;
  overflow-wrap: anywhere;
}

.history__dir {
  padding: 1px 6px;
  font-size: 10.5px;
}

.history__sub {
  margin-top: 2px;
  color: var(--text-faint);
  font-size: 11.5px;
  line-height: 1.45;
  overflow-wrap: anywhere;
}

.history__result {
  justify-self: end;
  margin-top: 1px;
}

@media (max-width: 760px) {
  .history__head,
  .history__row {
    grid-template-columns: 1fr auto;
  }

  .history__head span:first-child {
    display: none;
  }

  .history__time {
    grid-column: 1 / -1;
    order: 2;
  }

  .history__main {
    order: 1;
  }

  .history__result {
    grid-column: 2;
    grid-row: 1;
    order: 0;
  }
}
</style>
