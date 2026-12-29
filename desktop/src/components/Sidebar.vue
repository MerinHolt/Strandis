<script setup lang="ts">
import { computed } from 'vue';
import Icon from './Icon.vue';
import StatusPill from './StatusPill.vue';
import { clientPhaseLabel } from '@/labels';
import { state, type TabId } from '@/store';
import type { IconName } from '@/icons';

interface NavItem {
  id: TabId;
  label: string;
  icon: IconName;
}

const NAV_ITEMS: readonly NavItem[] = [
  { id: 'connect', label: 'Подключение', icon: 'connect' },
  { id: 'thisPc', label: 'Этот компьютер', icon: 'computer' },
  { id: 'session', label: 'Сессия', icon: 'session' },
  { id: 'settings', label: 'Настройки', icon: 'settings' },
];

const hostRunning = computed(() => state.host?.running === true);
const clientPhase = computed(() => state.client?.phase ?? 'disconnected');
const controllerActive = computed(() => clientPhase.value === 'active');
const clientInProgress = computed(
  () => clientPhase.value !== 'disconnected' && clientPhase.value !== 'error' && clientPhase.value !== 'active',
);
const hasHostAttention = computed(() => {
  const host = state.host;
  if (!host) return false;
  const limiterAttention = host.limiter?.locked === true || Boolean(host.limiter?.persistentError);
  const approvalAttention = host.running && host.pendingApproval != null;
  return approvalAttention || limiterAttention;
});

function go(tab: TabId): void {
  state.activeTab = tab;
}
</script>

<template>
  <aside class="sidebar" aria-label="Боковая панель Strandis">
    <div class="brand">
      <span class="brand__mark" aria-hidden="true">
        <svg width="26" height="26" viewBox="0 0 26 26" fill="none">
          <path d="M5 16.5c4.2-7.5 11.8-7.5 16 0" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" />
          <path d="M8 19.5c2.9-4.4 7.1-4.4 10 0" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" />
          <circle cx="13" cy="7" r="2.2" fill="currentColor" />
        </svg>
      </span>
      <span class="brand__text">
        <span class="brand__name">Strandis</span>
        <span class="brand__tag">локальный доступ</span>
      </span>
    </div>

    <nav class="nav" aria-label="Основная навигация">
      <button
        v-for="item in NAV_ITEMS"
        :key="item.id"
        type="button"
        class="nav__item"
        :class="{ 'nav__item--active': state.activeTab === item.id }"
        :aria-current="state.activeTab === item.id ? 'page' : undefined"
        @click="go(item.id)"
      >
        <Icon :name="item.icon" :size="18" />
        <span class="nav__label">{{ item.label }}</span>
      </button>
    </nav>

    <div class="side-foot">
      <div class="side-foot__pills">
        <StatusPill :tone="hostRunning ? 'success' : 'neutral'" :pulse="hostRunning">
          {{ hostRunning ? 'Хост запущен' : 'Хост остановлен' }}
        </StatusPill>
        <StatusPill v-if="controllerActive" tone="accent" :pulse="true" :title="clientPhaseLabel(clientPhase)">
          Сеанс активен
        </StatusPill>
        <StatusPill v-else-if="clientInProgress" tone="warn" :pulse="true">
          {{ clientPhaseLabel(clientPhase) }}
        </StatusPill>
        <StatusPill v-if="hasHostAttention" tone="warn">Требуется внимание</StatusPill>
      </div>
    </div>
  </aside>
</template>

<style scoped lang="scss">
.sidebar {
  flex: none;
  display: flex;
  flex-direction: column;
  gap: 22px;
  width: var(--sidebar-width);
  height: 100%;
  padding: 20px 14px 16px;
  background: var(--bg-elevated);
  border-right: 1px solid var(--border);
}

.brand {
  display: flex;
  align-items: center;
  gap: 11px;
  padding: 2px 8px 0;
}

.brand__mark {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex: none;
  width: 38px;
  height: 38px;
  border: 1px solid var(--accent-line);
  border-radius: 11px;
  background: var(--accent-soft);
  color: var(--accent-strong);
}

.brand__text {
  display: flex;
  flex-direction: column;
  min-width: 0;
}

.brand__name {
  color: var(--text);
  font-size: 19px;
  font-weight: 700;
  letter-spacing: 0.01em;
  line-height: 1.15;
}

.brand__tag {
  margin-top: 2px;
  color: var(--text-faint);
  font-size: 11px;
  letter-spacing: 0.04em;
}

.nav {
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.nav__item {
  position: relative;
  display: flex;
  align-items: center;
  gap: 10px;
  width: 100%;
  padding: 10px 11px;
  border: 1px solid transparent;
  border-radius: 10px;
  background: transparent;
  color: var(--text-muted);
  font-size: 13.5px;
  font-weight: 600;
  text-align: left;
  transition:
    background var(--transition),
    border-color var(--transition),
    color var(--transition);
}

.nav__item:hover {
  background: var(--surface);
  color: var(--text);
}

.nav__item--active {
  background: var(--surface-2);
  border-color: var(--border);
  color: var(--text);
}

.nav__item--active::before {
  content: '';
  position: absolute;
  left: -1px;
  top: 50%;
  width: 3px;
  height: 18px;
  border-radius: 0 3px 3px 0;
  background: var(--accent);
  transform: translateY(-50%);
}

.nav__item--active :deep(svg) {
  color: var(--accent-strong);
}

.nav__label {
  flex: 1 1 auto;
  min-width: 0;
}

.side-foot {
  margin-top: auto;
  padding: 13px 10px 2px;
  border-top: 1px solid var(--border);
}

.side-foot__pills {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}
</style>
