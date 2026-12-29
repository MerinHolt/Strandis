<script setup lang="ts">
import { computed, ref } from 'vue';
import Icon from './Icon.vue';
import ConfirmDialog from './ConfirmDialog.vue';
import { disconnectClient } from '@/actions';
import { formatHostPort } from '@/format';
import { pushToast, state } from '@/store';

const disconnectBusy = ref(false);
const confirmDisconnectOpen = ref(false);
const client = computed(() => state.client);
const isActive = computed(() => state.client?.phase === 'active');
const destination = computed(() =>
  formatHostPort(state.client?.host ?? state.connectAttempt?.host, state.client?.port ?? state.connectAttempt?.port),
);
const canControl = computed(() => state.client?.permissions?.control === true);
const streamLabel = computed(() => {
  switch (state.client?.streamState ?? null) {
    case 'running':
      return 'Поток активен';
    case 'paused':
      return 'Поток приостановлен';
    case 'stopped':
      return 'Поток остановлен';
    case 'error':
      return 'Ошибка потока';
    default:
      return 'Поток не запущен';
  }
});
const streamTone = computed(() => {
  const streamState = state.client?.streamState ?? null;
  if (streamState === 'running') return 'badge--success';
  if (streamState === 'error') return 'badge--danger';
  if (streamState === 'paused') return 'badge--warn';
  return '';
});
const effectiveLabel = computed(() => {
  const effective = state.client?.effective ?? null;
  if (!effective) return 'Параметры потока ещё не согласованы';
  return `${effective.width}×${effective.height} · ${effective.fps} кадр/с · качество ${effective.quality}`;
});

function goSession(): void {
  state.activeTab = 'session';
}

function requestDisconnect(): void {
  if (disconnectBusy.value) return;
  confirmDisconnectOpen.value = true;
}

async function confirmDisconnect(): Promise<void> {
  confirmDisconnectOpen.value = false;
  await disconnect();
}

async function disconnect(): Promise<void> {
  if (disconnectBusy.value) return;
  disconnectBusy.value = true;
  const result = await disconnectClient();
  disconnectBusy.value = false;
  if (!result.ok) pushToast('error', `Не удалось отключиться: ${result.error.message}`);
}
</script>

<template>
  <section v-if="isActive && client" class="card active-hero" aria-labelledby="active-hero-title">
    <div class="active-hero__main">
      <div class="active-hero__top">
        <span class="active-hero__mark" aria-hidden="true">
          <Icon name="session" :size="22" />
        </span>
        <div class="grow">
          <p class="eyebrow">Активный сеанс</p>
          <h2 id="active-hero-title" class="active-hero__title">
            {{ client.label || formatHostPort(client.host, client.port) }}
          </h2>
          <p class="mono active-hero__dest">{{ destination }}</p>
        </div>
        <span class="badge" :class="canControl ? 'badge--accent' : 'badge--warn'">
          <Icon :name="canControl ? 'mouse' : 'eye'" :size="13" />
          {{ canControl ? 'Управление разрешено' : 'Только просмотр' }}
        </span>
      </div>
      <dl class="active-hero__facts">
        <div>
          <dt>Сессия</dt>
          <dd class="mono">{{ client.sessionId ?? '—' }}</dd>
        </div>
        <div>
          <dt>Поток</dt>
          <dd><span class="badge" :class="streamTone">{{ streamLabel }}</span></dd>
        </div>
        <div class="active-hero__wide">
          <dt>Параметры изображения</dt>
          <dd>{{ effectiveLabel }}</dd>
        </div>
      </dl>
      <p v-if="client.streamReason" class="field__hint">Причина состояния потока: {{ client.streamReason }}</p>
    </div>
    <div class="active-hero__actions">
      <button type="button" class="btn btn--primary btn--lg" @click="goSession">
        <Icon name="play" :size="17" />
        Открыть сеанс
      </button>
      <button type="button" class="btn btn--lg" :disabled="disconnectBusy" @click="requestDisconnect">
        <span v-if="disconnectBusy" class="spin" aria-hidden="true"></span>
        <Icon v-else name="power" :size="16" />
        Отключиться
      </button>
    </div>

    <ConfirmDialog
      :open="confirmDisconnectOpen"
      title="Отключиться от активного сеанса?"
      message="Текущий удалённый сеанс завершится, ввод и видеопоток прекратятся. Для продолжения работы потребуется подключиться заново."
      confirm-label="Отключиться"
      :danger="true"
      @confirm="confirmDisconnect"
      @cancel="confirmDisconnectOpen = false"
    />
  </section>
</template>

<style scoped lang="scss">
.active-hero {
  display: flex;
  align-items: stretch;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: 18px 24px;
  border-color: var(--accent-line);
}

.active-hero__main {
  flex: 1 1 480px;
  min-width: 0;
}

.active-hero__top {
  display: flex;
  align-items: flex-start;
  gap: 12px;
}

.active-hero__mark {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex: none;
  width: 44px;
  height: 44px;
  border: 1px solid var(--accent-line);
  border-radius: 12px;
  background: var(--accent-soft);
  color: var(--accent-strong);
}

.active-hero__title {
  margin-top: 2px;
  font-size: 20px;
  font-weight: 650;
  line-height: 1.25;
  overflow-wrap: anywhere;
}

.active-hero__dest {
  margin-top: 3px;
  color: var(--text-muted);
  font-size: 12.5px;
  overflow-wrap: anywhere;
}

.active-hero__facts {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, auto)) minmax(0, 1fr);
  gap: 10px 22px;
  margin: 16px 0 0;
  padding-top: 14px;
  border-top: 1px solid var(--border);
}

.active-hero__facts dt {
  margin-bottom: 4px;
  color: var(--text-faint);
  font-size: 10.5px;
  font-weight: 650;
  letter-spacing: 0.1em;
  text-transform: uppercase;
}

.active-hero__facts dd {
  margin: 0;
  color: var(--text-soft);
  font-size: 12.5px;
  overflow-wrap: anywhere;
}

.active-hero__actions {
  display: flex;
  flex-direction: column;
  justify-content: center;
  gap: 9px;
  flex: 0 0 auto;
}

@media (max-width: 760px) {
  .active-hero__facts {
    grid-template-columns: 1fr 1fr;
  }

  .active-hero__wide {
    grid-column: 1 / -1;
  }

  .active-hero__actions {
    flex-direction: row;
    flex-wrap: wrap;
  }
}
</style>
