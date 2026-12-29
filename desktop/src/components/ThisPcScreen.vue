<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import Icon from './Icon.vue';
import StatusPill from './StatusPill.vue';
import HostControls from './HostControls.vue';
import HostSessionCard from './HostSessionCard.vue';
import LimiterCard from './LimiterCard.vue';
import NetworkPanel from './NetworkPanel.vue';
import HistoryList from './HistoryList.vue';
import { state } from '@/store';

const running = computed(() => state.host?.running === true);
const limiterNeedsAttention = computed(() => {
  const limiter = state.host?.limiter;
  return limiter?.locked === true || Boolean(limiter?.persistentError);
});
const detailsOpen = ref(limiterNeedsAttention.value);

// Auto-open the disclosure so the limiter reset stays reachable without moving it in the DOM.
watch(limiterNeedsAttention, (needsAttention) => {
  if (needsAttention) detailsOpen.value = true;
});

function onDetailsToggle(event: Event): void {
  detailsOpen.value = (event.currentTarget as HTMLDetailsElement).open;
}

function goConnect(): void {
  state.activeTab = 'connect';
}
</script>

<template>
  <section class="screen this-pc">
    <header class="page-head">
      <div class="page-head__title">
        <p class="eyebrow">Хост</p>
        <h1>Этот компьютер</h1>
        <p>Запустите хост, чтобы принимать подключения с других устройств в локальной сети.</p>
      </div>
      <StatusPill :tone="running ? 'success' : 'neutral'" :pulse="running">
        {{ running ? 'Хост запущен' : 'Хост остановлен' }}
      </StatusPill>
    </header>

    <HostControls />
    <HostSessionCard v-if="running" />

    <details class="more" :open="detailsOpen" @toggle="onDetailsToggle">
      <summary class="more__summary">
        <Icon class="more__chevron" name="chevronRight" :size="16" />
        <span>Сеть, лимит попыток и журнал</span>
      </summary>
      <div class="more__body">
        <NetworkPanel />
        <LimiterCard />
        <section class="card" aria-labelledby="host-history-title">
          <div class="card__head">
            <div>
              <p class="eyebrow eyebrow--muted">Журнал</p>
              <h2 id="host-history-title" class="card__title">Последние подключения</h2>
              <p class="card__sub">Входящие и исходящие сеансы, сохраняемые локальным ядром.</p>
            </div>
            <button type="button" class="btn btn--ghost btn--sm" @click="goConnect">
              К подключению
              <Icon name="chevronRight" :size="14" />
            </button>
          </div>
          <HistoryList :entries="state.history" :limit="8" />
        </section>
      </div>
    </details>
  </section>
</template>

<style scoped lang="scss">
.more {
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  background: var(--surface);
  box-shadow: var(--shadow-card);
}

.more__summary {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 14px 18px;
  border-radius: var(--radius-lg);
  color: var(--text);
  font-size: 13.5px;
  font-weight: 600;
  cursor: pointer;
  list-style: none;
}

.more__summary::-webkit-details-marker {
  display: none;
}

.more__summary:hover {
  background: var(--surface-2);
}

.more__summary:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}

.more__chevron {
  flex: none;
  color: var(--text-muted);
  transition: transform var(--transition);
}

.more[open] .more__summary {
  border-bottom: 1px solid var(--border);
  border-bottom-left-radius: 0;
  border-bottom-right-radius: 0;
}

.more[open] .more__chevron {
  transform: rotate(90deg);
}

.more__body {
  display: flex;
  flex-direction: column;
  gap: 16px;
  padding: 16px;
}

.more__body :deep(.card) {
  box-shadow: none;
}

@media (max-width: 720px) {
  .more__summary {
    padding: 13px 14px;
  }

  .more__body {
    padding: 12px;
  }
}
</style>
