<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue';
import Sidebar from './components/Sidebar.vue';
import CoreBanner from './components/CoreBanner.vue';
import UpdateBanner from './components/UpdateBanner.vue';
import ApprovalBanner from './components/ApprovalBanner.vue';
import ToastStack from './components/ToastStack.vue';
import ConnectScreen from './components/ConnectScreen.vue';
import ThisPcScreen from './components/ThisPcScreen.vue';
import SessionScreen from './components/SessionScreen.vue';
import SettingsScreen from './components/SettingsScreen.vue';
import {
  bootstrap,
  flushPendingEvents,
  pushToast,
  startEventBridge,
  state,
  stopEventBridge,
} from './store';
import { startUpdateAutoCheck, stopUpdateAutoCheck } from './updateActions';
import { autoStartHostOnce } from './autoStart';

const retrying = ref(false);
let disposed = false;

const bannerDetail = computed(() => state.coreError ?? state.eventBridgeError);
const showBanner = computed(() => bannerDetail.value !== null && bannerDetail.value.length > 0);
const liveSession = computed(() => state.activeTab === 'session' && state.client?.phase === 'active');
const bootLoading = computed(() => !state.bootstrapped && state.coreError === null);

async function runBootstrap(): Promise<void> {
  await startEventBridge();
  await bootstrap();
  flushPendingEvents();
  await autoStartHostOnce();
}

async function retryCore(): Promise<void> {
  if (retrying.value) return;
  retrying.value = true;
  if (!state.eventBridgeActive) await startEventBridge();
  await bootstrap();
  flushPendingEvents();
  retrying.value = false;
  if (state.coreError === null && state.eventBridgeError === null) {
    pushToast('success', 'Связь с локальным ядром Strandis восстановлена.');
  } else {
    pushToast('error', 'Локальное ядро Strandis по-прежнему недоступно.');
  }
}

onMounted(() => {
  void runBootstrap()
    .catch(() => undefined)
    .finally(() => {
      if (!disposed) startUpdateAutoCheck();
    });
});

onBeforeUnmount(() => {
  disposed = true;
  stopUpdateAutoCheck();
  stopEventBridge();
});
</script>

<template>
  <div class="app">
    <Sidebar />
    <div class="app-body">
      <CoreBanner
        v-if="showBanner"
        title="Нет связи с локальным ядром Strandis"
        :detail="bannerDetail ?? ''"
        :retrying="retrying"
        @retry="retryCore"
      />
      <UpdateBanner v-if="state.activeTab !== 'settings'" />
      <ApprovalBanner />
      <main class="app-main" :class="{ 'app-main--flush': liveSession }">
        <div v-if="bootLoading" class="boot" role="status" aria-live="polite">
          <span class="boot__spinner" aria-hidden="true"></span>
          <div>
            <p class="eyebrow">Запуск</p>
            <p class="boot__title">Подключение к локальному ядру Strandis…</p>
            <p class="boot__text">Загружаем состояние хоста, настройки и журнал подключений.</p>
          </div>
        </div>
        <template v-else>
          <ConnectScreen v-show="state.activeTab === 'connect'" />
          <ThisPcScreen v-show="state.activeTab === 'thisPc'" />
          <SessionScreen v-show="state.activeTab === 'session'" />
          <SettingsScreen v-show="state.activeTab === 'settings'" />
        </template>
      </main>
    </div>
    <ToastStack />
  </div>
</template>

<style scoped lang="scss">
.app {
  display: flex;
  width: 100%;
  height: 100%;
  min-height: 0;
  background: var(--bg);
}

.app-body {
  flex: 1 1 auto;
  display: flex;
  flex-direction: column;
  min-width: 0;
  min-height: 0;
}

.app-main {
  flex: 1 1 auto;
  min-height: 0;
  overflow-x: hidden;
  overflow-y: auto;
  background:
    radial-gradient(1100px 480px at 78% -12%, rgba(53, 201, 189, 0.07), transparent 62%),
    radial-gradient(900px 420px at 12% 112%, rgba(90, 169, 248, 0.06), transparent 60%),
    var(--bg);
}

.app-main--flush {
  overflow: hidden;
}

.boot {
  display: flex;
  align-items: center;
  gap: 14px;
  max-width: 520px;
  margin: 64px auto 0;
  padding: 20px 22px;
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  background: var(--surface);
  box-shadow: var(--shadow-card);
}

.boot__spinner {
  flex: none;
  width: 28px;
  height: 28px;
  border: 3px solid rgba(148, 180, 214, 0.2);
  border-top-color: var(--accent);
  border-radius: 50%;
  animation: spin 800ms linear infinite;
}

.boot__title {
  margin-top: 2px;
  color: var(--text);
  font-size: 16px;
  font-weight: 650;
}

.boot__text {
  margin-top: 3px;
  color: var(--text-muted);
  font-size: 12.5px;
}

@media (max-width: 960px) {
  .app {
    min-width: 0;
  }
}
</style>
