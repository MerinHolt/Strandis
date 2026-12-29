<script setup lang="ts">
import { computed } from 'vue';
import Icon from './Icon.vue';
import StatusPill from './StatusPill.vue';
import { formatTimestamp } from '@/format';
import { checkForUpdates, installUpdate } from '@/updateActions';
import { updateErrorText } from '@/updateErrors';
import { updateProgressPercent, updateState } from '@/updateStore';

type PillTone = 'neutral' | 'accent' | 'success' | 'warn' | 'danger';

interface PillInfo {
  tone: PillTone;
  label: string;
}

const phase = computed(() => updateState.phase);
const busy = computed(() => phase.value === 'checking' || phase.value === 'installing');
const installing = computed(() => phase.value === 'installing');
const percent = computed(() => updateProgressPercent(updateState.progress));
const isError = computed(() => phase.value === 'error' && updateState.error !== null);

const pill = computed<PillInfo | null>(() => {
  switch (phase.value) {
    case 'checking':
      return { tone: 'neutral', label: 'Проверка…' };
    case 'upToDate':
      return { tone: 'success', label: 'Актуально' };
    case 'available':
      return { tone: 'accent', label: 'Есть обновление' };
    case 'installing':
      return { tone: 'accent', label: 'Загрузка…' };
    case 'error':
      return { tone: 'danger', label: 'Ошибка' };
    default:
      return null;
  }
});

const statusText = computed(() => {
  switch (phase.value) {
    case 'checking':
      return 'Проверка обновлений…';
    case 'upToDate':
      return 'У вас последняя версия Strandis.';
    case 'available':
      return updateState.latestVersion
        ? `Доступно обновление Strandis ${updateState.latestVersion}.`
        : 'Доступно обновление Strandis.';
    case 'installing':
      return 'Загрузка обновления…';
    default:
      return 'Нажмите «Проверить обновления», чтобы узнать, есть ли новая версия.';
  }
});

const currentVersion = computed(() => updateState.currentVersion ?? '—');

const lastCheckedText = computed(() => {
  if (updateState.lastCheckedAt === null) return null;
  const date = new Date(updateState.lastCheckedAt);
  if (Number.isNaN(date.getTime())) return null;
  return formatTimestamp(date.toISOString());
});

const hasNotes = computed(
  () => updateState.available && updateState.notes !== null && updateState.notes.trim().length > 0,
);

const errorTitle = computed(() => updateErrorText(updateState.error, updateState.errorContext ?? 'check'));

const canInstall = computed(
  () => updateState.available && updateState.latestVersion !== null && phase.value !== 'checking',
);

async function check(): Promise<void> {
  if (busy.value) return;
  await checkForUpdates({ manual: true });
}

async function install(): Promise<void> {
  if (installing.value) return;
  await installUpdate();
}
</script>

<template>
  <section class="card update-card" aria-labelledby="update-card-title">
    <div class="card__head">
      <div>
        <p class="eyebrow eyebrow--muted">Strandis Desktop</p>
        <h2 id="update-card-title" class="card__title">Обновления</h2>
      </div>
      <StatusPill v-if="pill" :tone="pill.tone" :dot="false">{{ pill.label }}</StatusPill>
    </div>

    <p class="update-card__version">
      Текущая версия: <span class="mono">{{ currentVersion }}</span>
    </p>

    <p
      v-if="!isError"
      class="update-card__status"
      role="status"
      aria-live="polite"
      :class="{ 'update-card__status--ok': phase === 'upToDate' }"
    >
      {{ statusText }}
    </p>
    <div v-else class="note note--danger" role="alert">
      <Icon class="note__icon" name="alert" :size="16" />
      <span>{{ errorTitle }}</span>
    </div>

    <div v-if="installing" class="update-card__progress">
      <div
        class="update-card__track"
        role="progressbar"
        aria-label="Загрузка обновления"
        aria-valuemin="0"
        aria-valuemax="100"
        :aria-valuenow="percent === null ? undefined : percent"
        :aria-valuetext="percent === null ? 'Загрузка…' : `${percent}%`"
      >
        <span
          class="update-card__bar"
          :class="{ 'update-card__bar--indeterminate': percent === null }"
          :style="percent === null ? undefined : { width: `${percent}%` }"
        ></span>
      </div>
      <span v-if="percent !== null" class="update-card__percent mono">{{ percent }}%</span>
    </div>

    <div
      v-if="hasNotes"
      class="update-card__notes"
      role="region"
      tabindex="0"
      aria-label="Описание обновления"
    >
      {{ updateState.notes }}
    </div>

    <div class="update-card__actions">
      <button type="button" class="btn btn--sm" :disabled="busy" @click="check">
        <span v-if="phase === 'checking'" class="spin" aria-hidden="true"></span>
        <Icon v-else name="refresh" :size="14" />
        {{ phase === 'checking' ? 'Проверка…' : 'Проверить обновления' }}
      </button>
      <button v-if="canInstall" type="button" class="btn btn--primary btn--sm" :disabled="busy" @click="install">
        <span v-if="installing" class="spin" aria-hidden="true"></span>
        <Icon v-else name="refresh" :size="14" />
        {{ installing ? 'Загрузка…' : 'Установить и перезапустить' }}
      </button>
    </div>

    <p v-if="lastCheckedText || updateState.repository" class="update-card__meta">
      <span v-if="lastCheckedText">Последняя проверка: {{ lastCheckedText }}</span>
      <span v-if="updateState.repository">
        GitHub: <span class="mono">{{ updateState.repository }}</span>
      </span>
    </p>

    <p class="update-card__hint">
      Проверка выполняется автоматически при запуске и раз в 6 часов. Установка запускается по кнопке, чтобы не
      прерывать активный сеанс.
    </p>
  </section>
</template>

<style scoped lang="scss">
.update-card {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.update-card .card__head {
  margin-bottom: 0;
}

.update-card__version {
  color: var(--text-muted);
  font-size: 12.5px;
}

.update-card__status {
  color: var(--text-soft);
  font-size: 13px;
  line-height: 1.5;
  overflow-wrap: anywhere;
}

.update-card__status--ok {
  color: var(--success);
}

.update-card__progress {
  display: flex;
  align-items: center;
  gap: 10px;
}

.update-card__track {
  position: relative;
  flex: 1 1 auto;
  min-width: 80px;
  height: 6px;
  overflow: hidden;
  border-radius: var(--radius-pill);
  background: var(--surface-3);
}

.update-card__bar {
  display: block;
  height: 100%;
  border-radius: inherit;
  background: var(--accent);
  transition: width 180ms ease;
}

.update-card__bar--indeterminate {
  width: 35%;
  animation: update-card-slide 1.1s ease-in-out infinite;
}

.update-card__percent {
  flex: none;
  min-width: 38px;
  text-align: right;
  color: var(--text-soft);
  font-size: 11.5px;
}

.update-card__notes {
  max-height: 160px;
  overflow-y: auto;
  padding: 10px 12px;
  border: 1px solid var(--border);
  border-radius: 9px;
  background: var(--surface-inset);
  color: var(--text-soft);
  font-size: 12.5px;
  line-height: 1.5;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.update-card__actions {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px;
}

.update-card__meta {
  display: flex;
  flex-wrap: wrap;
  gap: 4px 14px;
  color: var(--text-faint);
  font-size: 12px;
  overflow-wrap: anywhere;
}

.update-card__hint {
  color: var(--text-faint);
  font-size: 12px;
  line-height: 1.45;
}

@keyframes update-card-slide {
  0% {
    transform: translateX(-110%);
  }
  100% {
    transform: translateX(320%);
  }
}
</style>
