<script setup lang="ts">
import { computed, ref, useId, watch } from 'vue';
import Icon from './Icon.vue';
import StatusPill from './StatusPill.vue';
import ConfirmDialog from './ConfirmDialog.vue';
import { configureStream, disconnectClient } from '@/actions';
import { formatHostPort } from '@/format';
import { useTextInput } from '@/useTextInput';
import { pushToast, state } from '@/store';
import type { StreamStats } from '@/video';

const props = defineProps<{
  stats: StreamStats;
}>();

const textMode = defineModel<boolean>('textMode', { default: false });

const WIDTH_OPTIONS = [640, 960, 1280, 1600, 1920, 2560] as const;
const FPS_OPTIONS = [5, 8, 10, 15, 20, 24] as const;

const configOpen = ref(false);
const maxWidth = ref(1600);
const maxFps = ref(15);
const quality = ref(55);
const applying = ref(false);
const disconnectBusy = ref(false);
const confirmDisconnectOpen = ref(false);
const textInputRef = ref<HTMLInputElement | null>(null);
const textInputId = useId();
const textHintId = useId();
const { textBuffer, textSending, flushText, onTextKeyDown, onTextKeyUp, releaseModifiers } = useTextInput(
  textMode,
  textInputRef,
);

const client = computed(() => state.client);
const canControl = computed(() => client.value?.phase === 'active' && client.value?.permissions?.control === true);
const destination = computed(() => formatHostPort(client.value?.host, client.value?.port));
const title = computed(() => {
  const current = client.value;
  if (!current) return 'Сеанс';
  return current.label && current.label.trim().length > 0 ? current.label : destination.value;
});
const effective = computed(() => client.value?.effective ?? null);
const configured = computed(() => client.value?.stream ?? null);
const widthOptions = computed(() => {
  const values = new Set<number>(WIDTH_OPTIONS);
  values.add(maxWidth.value);
  if (configured.value) values.add(configured.value.maxWidth);
  return [...values].sort((a, b) => a - b);
});
const fpsOptions = computed(() => {
  const values = new Set<number>(FPS_OPTIONS);
  values.add(maxFps.value);
  if (configured.value) values.add(configured.value.maxFps);
  return [...values].sort((a, b) => a - b);
});
const streamState = computed(() => client.value?.streamState ?? null);
const streamPill = computed<{ tone: 'success' | 'warn' | 'danger' | 'neutral'; label: string }>(() => {
  switch (streamState.value) {
    case 'running':
      return { tone: 'success', label: 'Поток активен' };
    case 'paused':
      return { tone: 'warn', label: 'Пауза' };
    case 'error':
      return { tone: 'danger', label: 'Ошибка потока' };
    case 'stopped':
      return { tone: 'neutral', label: 'Поток остановлен' };
    default:
      return { tone: 'neutral', label: 'Нет потока' };
  }
});
const streamSummary = computed(() => {
  if (effective.value) {
    const e = effective.value;
    return `${e.width}×${e.height} · ${e.fps} кадр/с · качество ${e.quality}`;
  }
  if (configured.value) {
    const c = configured.value;
    return `до ${c.maxWidth} px · ${c.maxFps} кадр/с · качество ${c.quality}`;
  }
  return 'Параметры потока не согласованы';
});
const rxSummary = computed(() => {
  if (!props.stats.hasFrame) return 'Кадры ещё не получены';
  const fps = props.stats.rxFps;
  const fpsText = Number.isInteger(fps) ? `${fps}` : fps.toFixed(1);
  return `${fpsText} кадр/с · принято ${props.stats.received} · потеряно ${props.stats.dropped}`;
});

function syncDraft(): void {
  const value = configured.value;
  if (!value) return;
  maxWidth.value = value.maxWidth;
  maxFps.value = value.maxFps;
  quality.value = value.quality;
}

// Sync the editable config with the server-side configured stream, but never
// overwrite an open draft while the config panel is visible.
watch(
  configured,
  () => {
    if (!configOpen.value) syncDraft();
  },
  { immediate: true },
);

watch(configOpen, (open) => {
  if (!open) syncDraft();
});

async function applyConfig(): Promise<void> {
  if (applying.value) return;
  applying.value = true;
  const result = await configureStream({
    maxWidth: maxWidth.value,
    maxFps: maxFps.value,
    quality: quality.value,
  });
  applying.value = false;
  if (result.ok) {
    pushToast('success', 'Параметры потока применены.');
    configOpen.value = false;
  } else {
    pushToast('error', `Не удалось изменить параметры потока: ${result.error.message}`);
  }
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
  releaseModifiers(false);
  disconnectBusy.value = true;
  const result = await disconnectClient();
  disconnectBusy.value = false;
  if (!result.ok) pushToast('error', `Не удалось отключиться: ${result.error.message}`);
}

function toggleTextMode(): void {
  textMode.value = !textMode.value;
}

watch(canControl, (allowed) => {
  if (!allowed) textMode.value = false;
});
</script>

<template>
  <header class="toolbar" aria-label="Управление сеансом">
    <div class="toolbar__row toolbar__row--main">
      <div class="toolbar__identity">
        <span class="toolbar__live" :class="{ 'toolbar__live--on': canControl }" aria-hidden="true"></span>
        <div class="toolbar__names">
          <span class="toolbar__title">{{ title }}</span>
          <span class="mono toolbar__dest">{{ destination }}</span>
        </div>
      </div>

      <div class="toolbar__pills">
        <span v-if="!canControl" class="badge badge--warn">
          <Icon name="eye" :size="13" />
          Только просмотр
        </span>
        <span v-else class="badge badge--accent">
          <Icon name="mouse" :size="13" />
          Управление
        </span>
        <StatusPill :tone="streamPill.tone" :pulse="streamState === 'running'">{{ streamPill.label }}</StatusPill>
      </div>

      <div class="toolbar__actions">
        <button type="button" class="btn btn--sm" :class="{ 'btn--primary': textMode }" :aria-pressed="textMode" :disabled="!canControl" :title="canControl ? 'Режим ввода текста' : 'Недоступно в режиме просмотра'" @click="toggleTextMode">
          <Icon name="text" :size="15" />
          Текст
        </button>
        <button type="button" class="btn btn--sm" :aria-expanded="configOpen" aria-controls="stream-config" @click="configOpen = !configOpen">
          <Icon name="settings" :size="15" />
          Поток
          <Icon :name="configOpen ? 'chevronDown' : 'chevronRight'" :size="13" />
        </button>
        <button type="button" class="btn btn--sm btn--danger" :disabled="disconnectBusy" @click="requestDisconnect">
          <span v-if="disconnectBusy" class="spin" aria-hidden="true"></span>
          <Icon v-else name="power" :size="15" />
          Отключиться
        </button>
      </div>
    </div>

    <div v-if="textMode" class="toolbar__text">
      <label class="sr-only" :for="textInputId">Текст для отправки на хост</label>
      <input
        :id="textInputId"
        ref="textInputRef"
        v-model="textBuffer"
        class="input toolbar__text-input"
        type="text"
        placeholder="Введите текст и нажмите Enter"
        autocomplete="off"
        autocapitalize="off"
        autocorrect="off"
        spellcheck="false"
        :aria-describedby="textHintId"
        :disabled="!canControl"
        @keydown="onTextKeyDown"
        @keyup="onTextKeyUp"
      />
      <button type="button" class="btn btn--sm btn--primary" :disabled="!canControl || textBuffer.length === 0 || textSending" @click="flushText">
        <span v-if="textSending" class="spin" aria-hidden="true"></span>
        <Icon v-else name="arrowRight" :size="14" />
        Отправить
      </button>
      <span :id="textHintId" class="field__hint toolbar__text-hint">
        Enter — отправить, Esc — очистить. Сочетания с Ctrl/Alt/Meta отправляются как клавиши.
      </span>
    </div>

    <div class="toolbar__meta">
      <span class="toolbar__meta-item">{{ streamSummary }}</span>
      <span class="toolbar__meta-sep" aria-hidden="true">·</span>
      <span class="toolbar__meta-item">{{ rxSummary }}</span>
    </div>

    <section v-if="configOpen" id="stream-config" class="toolbar__config" aria-label="Параметры потока">
      <div class="field toolbar__cfg-field">
        <label class="field__label" for="stream-max-width">Макс. ширина</label>
        <select id="stream-max-width" v-model.number="maxWidth" class="select" :disabled="applying">
          <option v-for="width in widthOptions" :key="width" :value="width">{{ width }} px</option>
        </select>
      </div>
      <div class="field toolbar__cfg-field">
        <label class="field__label" for="stream-max-fps">Кадров в секунду</label>
        <select id="stream-max-fps" v-model.number="maxFps" class="select" :disabled="applying">
          <option v-for="fps in fpsOptions" :key="fps" :value="fps">{{ fps }}</option>
        </select>
      </div>
      <div class="field toolbar__cfg-quality">
        <label class="field__label" for="stream-quality">Качество: <span class="mono">{{ quality }}</span></label>
        <input id="stream-quality" v-model.number="quality" class="toolbar__range" type="range" min="40" max="85" step="1" :disabled="applying" />
      </div>
      <div class="toolbar__cfg-actions">
        <button type="button" class="btn btn--primary btn--sm" :disabled="applying" @click="applyConfig">
          <span v-if="applying" class="spin" aria-hidden="true"></span>
          <Icon v-else name="check" :size="14" />
          Применить
        </button>
        <button type="button" class="btn btn--ghost btn--sm" :disabled="applying" @click="configOpen = false">
          Закрыть
        </button>
      </div>
    </section>

    <ConfirmDialog
      :open="confirmDisconnectOpen"
      title="Отключиться от сеанса?"
      message="Текущий удалённый сеанс завершится, ввод и видеопоток прекратятся. Для продолжения работы потребуется подключиться заново."
      confirm-label="Отключиться"
      :danger="true"
      @confirm="confirmDisconnect"
      @cancel="confirmDisconnectOpen = false"
    />
  </header>
</template>

<style scoped lang="scss">
.toolbar {
  flex: none;
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 10px 16px;
  border-bottom: 1px solid var(--border);
  background: var(--bg-elevated);
}

.toolbar__row--main {
  display: flex;
  align-items: center;
  gap: 10px 16px; flex-wrap: wrap;
}

.toolbar__identity {
  display: flex;
  align-items: center;
  gap: 9px;
  min-width: 0; flex: 0 1 auto;
}

.toolbar__live {
  flex: none;
  width: 8px; height: 8px;
  border-radius: 50%;
  background: var(--text-faint);
}

.toolbar__live--on {
  background: var(--success);
  box-shadow: 0 0 0 3px var(--success-soft);
}

.toolbar__names {
  display: flex;
  align-items: baseline;
  gap: 8px; min-width: 0;
  flex-wrap: wrap;
}

.toolbar__title {
  color: var(--text);
  font-size: 14px;
  font-weight: 650;
  overflow-wrap: anywhere;
}

.toolbar__dest {
  color: var(--text-faint);
  font-size: 11.5px;
  overflow-wrap: anywhere;
}

.toolbar__pills {
  display: flex;
  align-items: center;
  flex-wrap: wrap; gap: 6px;
}

.toolbar__actions {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px; margin-left: auto;
}

.toolbar__text {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px; padding: 8px 10px;
  border: 1px solid var(--accent-line);
  border-radius: 10px; background: var(--surface);
}

.toolbar__text-input {
  flex: 1 1 240px;
  min-width: 0;
}

.toolbar__text-hint {
  flex: 1 1 100%;
}

.toolbar__meta {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
  color: var(--text-muted); font-size: 11.5px;
}

.toolbar__meta-sep {
  color: var(--text-faint);
}

.toolbar__config {
  display: flex;
  align-items: flex-end;
  flex-wrap: wrap;
  gap: 10px 14px; padding: 10px 12px;
  border: 1px solid var(--border);
  border-radius: 10px; background: var(--surface);
}

.toolbar__cfg-field {
  flex: 0 0 128px;
}

.toolbar__cfg-quality {
  flex: 1 1 180px;
}

.toolbar__range {
  width: 100%; accent-color: var(--accent);
}

.toolbar__cfg-actions {
  display: flex;
  align-items: center;
  gap: 6px; margin-left: auto;
}
</style>
