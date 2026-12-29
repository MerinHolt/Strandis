<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue';
import Icon from './Icon.vue';
import StatusPill from './StatusPill.vue';
import SessionToolbar from './SessionToolbar.vue';
import RemoteCanvas from './RemoteCanvas.vue';
import SessionHostPanel from './SessionHostPanel.vue';
import ApprovalPanel from './ApprovalPanel.vue';
import EmptyState from './EmptyState.vue';
import { presentClientError } from '@/clientErrors';
import { formatHostPort } from '@/format';
import { clientPhaseLabel } from '@/labels';
import { state } from '@/store';
import type { StreamStats } from '@/video';

const textMode = ref(false);
const remoteRef = ref<InstanceType<typeof RemoteCanvas> | null>(null);
const stats = ref<StreamStats>({ rxFps: 0, dropped: 0, received: 0, hasFrame: false, width: 0, height: 0 });

const client = computed(() => state.client);
const phase = computed(() => state.client?.phase ?? 'disconnected');
const isActive = computed(() => phase.value === 'active');
const isDisconnected = computed(() => phase.value === 'disconnected');
const hasFlow = computed(() => !isActive.value && !isDisconnected.value);
const hostRunning = computed(() => state.host?.running === true);
const destination = computed(() =>
  formatHostPort(state.client?.host ?? state.connectAttempt?.host, state.client?.port ?? state.connectAttempt?.port),
);
const sessionKey = computed(() => {
  const current = state.client;
  return `${current?.sessionId ?? 'session'}:${current?.host ?? ''}:${current?.port ?? ''}`;
});

const presentError = computed(() => {
  const error = state.client?.error;
  return error ? presentClientError(error) : null;
});
const waitingTitle = computed(() => {
  switch (phase.value) {
    case 'connecting':
      return 'Устанавливаем защищённое соединение…';
    case 'awaitingTrust':
      return 'Требуется подтвердить код безопасности хоста';
    case 'awaitingPassword':
      return 'Хост запрашивает пароль';
    case 'authenticating':
      return 'Проверяем пароль на хосте…';
    case 'error':
      return presentError.value?.title ?? 'Ошибка подключения';
    default:
      return clientPhaseLabel(phase.value);
  }
});
const waitingText = computed(() => {
  switch (phase.value) {
    case 'awaitingTrust':
      return 'Откройте вкладку «Подключение» и сравните код безопасности с кодом на экране хоста.';
    case 'awaitingPassword':
      return 'Введите пароль хоста во вкладке «Подключение» — после подтверждения кода безопасности.';
    case 'error':
      return presentError.value?.description ?? 'Не удалось завершить подключение.';
    default:
      return 'Подготовка сеанса выполняется во вкладке «Подключение».';
  }
});

function goConnect(): void {
  state.activeTab = 'connect';
}

function goHost(): void {
  state.activeTab = 'thisPc';
}

function onStats(next: StreamStats): void {
  stats.value = next;
}

watch(isActive, (active) => {
  if (!active) {
    textMode.value = false;
    stats.value = { rxFps: 0, dropped: 0, received: 0, hasFrame: false, width: 0, height: 0 };
  }
});

watch(textMode, async (enabled) => {
  if (enabled) return;
  await nextTick();
  remoteRef.value?.focusStage();
});
</script>

<template>
  <div class="session-root">
    <div v-if="isActive && client" class="session-live">
      <SessionToolbar v-model:text-mode="textMode" :stats="stats" />
      <RemoteCanvas :key="sessionKey" ref="remoteRef" @stats="onStats" />
    </div>

    <section v-else-if="hasFlow" class="screen session-flow">
      <header class="page-head">
        <div class="page-head__title">
          <p class="eyebrow">Сеанс</p>
          <h1>Удалённый экран</h1>
          <p>Подключение к <span class="mono">{{ destination }}</span> ещё не готово к показу изображения.</p>
        </div>
        <StatusPill tone="warn" :pulse="phase !== 'error'">{{ clientPhaseLabel(phase) }}</StatusPill>
      </header>

      <ApprovalPanel v-if="phase === 'awaitingApproval' && client" :client="client" />

      <section v-else class="card flow-card" :class="{ 'flow-card--error': phase === 'error' }">
        <div class="flow-card__head">
          <span class="flow-card__icon" :class="{ 'flow-card__icon--error': phase === 'error' }" aria-hidden="true">
            <span v-if="phase !== 'error'" class="spinner-lg" aria-hidden="true"></span>
            <Icon v-else name="alert" :size="24" />
          </span>
          <div class="grow">
            <p class="eyebrow" :class="{ 'eyebrow--danger': phase === 'error' }">Подключение</p>
            <h2 class="flow-card__title">{{ waitingTitle }}</h2>
            <p class="flow-card__text">{{ waitingText }}</p>
            <p class="flow-card__dest">
              Хост: <span class="mono">{{ destination }}</span>
            </p>
          </div>
        </div>
        <p v-if="phase === 'error' && client?.error?.code" class="flow-card__code">
          Код ошибки: <span class="mono">{{ client.error.code }}</span>
        </p>
        <div class="flow-card__actions">
          <button type="button" class="btn btn--primary btn--lg" @click="goConnect">
            <Icon name="arrowLeft" :size="17" />
            К экрану подключения
          </button>
        </div>
      </section>
    </section>

    <section v-else class="screen session-idle">
      <header class="page-head">
        <div class="page-head__title">
          <p class="eyebrow">Сеанс</p>
          <h1>Удалённый экран</h1>
          <p>
            Здесь открывается изображение с подключённого компьютера и передаётся управление мышью и клавиатурой.
          </p>
        </div>
        <StatusPill :tone="hostRunning ? 'success' : 'neutral'" :pulse="hostRunning">
          {{ hostRunning ? 'Хост запущен' : 'Нет активного сеанса' }}
        </StatusPill>
      </header>

      <section v-if="hostRunning && state.host" class="card session-idle__host">
        <SessionHostPanel />
      </section>

      <EmptyState
        v-else
        icon="session"
        title="Активного сеанса нет"
        text="Подключитесь к другому компьютеру во вкладке «Подключение» или запустите хост на этом компьютере, чтобы принимать входящие подключения."
      >
        <button type="button" class="btn btn--primary" @click="goConnect">
          <Icon name="connect" :size="16" />
          Подключиться
        </button>
        <button type="button" class="btn" @click="goHost">
          <Icon name="computer" :size="16" />
          Этот компьютер
        </button>
      </EmptyState>
    </section>
  </div>
</template>

<style scoped lang="scss">
.session-root {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
}

.session-root > .screen {
  flex: 1 0 auto;
}

.session-live {
  flex: 1 1 auto;
  display: flex;
  flex-direction: column;
  min-height: 0;
  background: var(--bg);
}

.session-live :deep(.stage) {
  border-left: 0;
  border-right: 0;
  border-bottom: 0;
  border-radius: 0;
}

.flow-card {
  display: flex;
  flex-direction: column;
  gap: 14px;
  max-width: 720px;
}

.flow-card--error {
  border-color: var(--danger-line);
}

.flow-card__head {
  display: flex;
  align-items: flex-start;
  gap: 14px;
}

.flow-card__icon {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex: none;
  width: 46px;
  height: 46px;
  border: 1px solid var(--warning-line);
  border-radius: 12px;
  background: var(--warning-soft);
}

.flow-card__icon--error {
  border-color: var(--danger-line);
  background: var(--danger-soft);
  color: var(--danger);
}

.spinner-lg {
  width: 24px;
  height: 24px;
  border: 3px solid rgba(148, 180, 214, 0.2);
  border-top-color: var(--accent);
  border-radius: 50%;
  animation: spin 800ms linear infinite;
}

.eyebrow--danger {
  color: var(--danger);
}

.flow-card__title {
  margin-top: 2px;
  font-size: 19px;
  font-weight: 650;
  line-height: 1.3;
}

.flow-card__text {
  margin-top: 5px;
  color: var(--text-muted);
  font-size: 13px;
  line-height: 1.55;
}

.flow-card__dest {
  margin-top: 7px;
  color: var(--text-soft);
  font-size: 12.5px;
  overflow-wrap: anywhere;
}

.flow-card__code {
  color: var(--text-muted);
  font-size: 12px;
}

.flow-card__actions {
  display: flex;
  flex-wrap: wrap;
  gap: 10px;
}

.session-idle__host {
  width: 100%;
}
</style>
