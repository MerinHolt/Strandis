<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, useId } from 'vue';
import { Channel } from '@tauri-apps/api/core';
import Icon from './Icon.vue';
import type { IconName } from '@/icons';
import { clientSubscribeVideo, extractError } from '@/api';
import type { VideoRaw } from '@/api';
import { fitCanvasSize, parseVideoFrame, type StreamStats } from '@/video';
import { useRemoteInput } from '@/useRemoteInput';
import { pushToast, state } from '@/store';

const emit = defineEmits<{
  stats: [stats: StreamStats];
}>();

const stageRef = ref<HTMLDivElement | null>(null);
const canvasRef = ref<HTMLCanvasElement | null>(null);
const focused = ref(false);
const hasFrame = ref(false);
const frameWidth = ref(0);
const frameHeight = ref(0);
const stageWidth = ref(0);
const stageHeight = ref(0);
const instructionsId = useId();

const clientActive = computed(() => state.client?.phase === 'active');
const canControl = computed(() => clientActive.value && state.client?.permissions?.control === true);
const streamState = computed(() => state.client?.streamState ?? null);
const paused = computed(() => streamState.value === 'paused');
const streamError = computed(() => streamState.value === 'error');
const showOverlay = computed(() => !hasFrame.value || paused.value || streamError.value);

const overlayTitle = computed(() =>
  streamError.value ? 'Видеопоток недоступен' : paused.value ? 'Поток приостановлен' : 'Ожидание первого кадра…',
);
const overlayText = computed(() => {
  if (streamError.value) return state.client?.streamReason || 'Хост сообщил об ошибке видеопотока.';
  if (paused.value) return 'Хост временно не передаёт изображение. Экран обновится автоматически.';
  return 'Изображение появится после запуска видеопотока на хосте.';
});
const descriptorIcon = computed<IconName | null>(() =>
  streamError.value ? 'alert' : paused.value ? 'pause' : null,
);
const canvasStyle = computed(() => {
  const size = fitCanvasSize(stageWidth.value, stageHeight.value, frameWidth.value, frameHeight.value);
  return size.width === 0 ? {} : { width: `${size.width}px`, height: `${size.height}px` };
});

// ---------------------------------------------------------------------------
// Video pump: single subscription, latest-frame conflation, stale frame drop.
// ---------------------------------------------------------------------------

let channel: Channel<VideoRaw> | null = null;
let disposed = false;
let pendingFrame: { jpeg: Uint8Array; timestamp: number } | null = null;
let decoding = false;
let lastTimestamp = 0;
let received = 0;
let dropped = 0;
let framesInWindow = 0;
let windowStartedAt = performance.now();
let rxFps = 0;
let statsTimer: number | null = null;
let statsObserver: IntersectionObserver | null = null;
let stageVisible = false;
let resizeObserver: ResizeObserver | null = null;

function emitStats(): void {
  emit('stats', {
    rxFps,
    dropped,
    received,
    hasFrame: hasFrame.value,
    width: frameWidth.value,
    height: frameHeight.value,
  });
}

function tickStats(): void {
  const now = performance.now();
  const elapsed = now - windowStartedAt;
  if (elapsed >= 250) {
    rxFps = Math.round((framesInWindow / elapsed) * 1000 * 10) / 10;
    framesInWindow = 0;
    windowStartedAt = now;
  }
  emitStats();
}

function startStats(): void {
  if (statsTimer === null) statsTimer = window.setInterval(tickStats, 400);
}

function stopStats(): void {
  if (statsTimer !== null) window.clearInterval(statsTimer);
  statsTimer = null;
}

function syncStats(): void {
  if (stageVisible && document.visibilityState !== 'hidden') {
    if (statsTimer === null) tickStats();
    startStats();
  } else {
    stopStats();
  }
}

function drawBitmap(bitmap: ImageBitmap): void {
  const canvas = canvasRef.value;
  if (!canvas) return;
  if (canvas.width !== bitmap.width || canvas.height !== bitmap.height) {
    canvas.width = bitmap.width;
    canvas.height = bitmap.height;
  }
  const ctx = canvas.getContext('2d');
  if (!ctx) return;
  ctx.drawImage(bitmap, 0, 0);
  if (frameWidth.value !== bitmap.width || frameHeight.value !== bitmap.height) {
    frameWidth.value = bitmap.width;
    frameHeight.value = bitmap.height;
  }
  if (!hasFrame.value) hasFrame.value = true;
  emitStats();
}

async function pump(): Promise<void> {
  if (decoding || disposed) return;
  decoding = true;
  while (pendingFrame && !disposed) {
    const frame = pendingFrame;
    pendingFrame = null;
    let bitmap: ImageBitmap | null = null;
    try {
      bitmap = await createImageBitmap(new Blob([frame.jpeg.slice()], { type: 'image/jpeg' }));
      if (disposed) break;
      drawBitmap(bitmap);
      framesInWindow += 1;
    } catch {
      dropped += 1;
    } finally {
      bitmap?.close();
    }
  }
  decoding = false;
}

function handleMessage(raw: VideoRaw): void {
  const frame = parseVideoFrame(raw);
  if (!frame) return;
  if (frame.timestamp <= lastTimestamp) {
    dropped += 1;
    return;
  }
  lastTimestamp = frame.timestamp;
  received += 1;
  if (pendingFrame) dropped += 1;
  pendingFrame = { jpeg: frame.jpeg.slice(), timestamp: frame.timestamp };
  void pump();
}

async function subscribeVideo(): Promise<void> {
  const ch = new Channel<VideoRaw>();
  ch.onmessage = (raw: VideoRaw) => {
    if (!disposed) handleMessage(raw);
  };
  channel = ch;
  try {
    await clientSubscribeVideo(ch);
  } catch (error) {
    if (!disposed) {
      pushToast('error', `Не удалось подписаться на видеопоток: ${extractError(error).message}`);
    }
  }
}

function observeStage(): void {
  const stage = stageRef.value;
  if (!stage) return;
  const update = (): void => {
    stageWidth.value = stage.clientWidth;
    stageHeight.value = stage.clientHeight;
  };
  update();
  resizeObserver = new ResizeObserver(update);
  resizeObserver.observe(stage);
}

// ---------------------------------------------------------------------------
// Input forwarding lives in useRemoteInput (gated on control permission).
// ---------------------------------------------------------------------------

const input = useRemoteInput(canvasRef);
const { onPointerMove, onPointerDown, onPointerUp, onPointerCancel, onKeyDown, onKeyUp, onWheel, focusStage } =
  input;

defineExpose({ focusStage });

function handleBlur(): void {
  focused.value = false;
  input.onBlur();
}

// Escape always leaves the keyboard-capture surface: release held input and
// move focus off the canvas so keyboard users are never trapped.
function onCanvasKeyDown(event: KeyboardEvent): void {
  if (event.key !== 'Escape') return onKeyDown(event);
  event.preventDefault();
  event.stopPropagation();
  canvasRef.value?.blur();
}

onMounted(() => {
  observeStage();
  emitStats();
  if (stageRef.value && typeof IntersectionObserver !== 'undefined') {
    statsObserver = new IntersectionObserver((entries) => {
      stageVisible = entries.some((entry) => entry.isIntersecting);
      syncStats();
    });
    statsObserver.observe(stageRef.value);
  } else {
    stageVisible = true;
  }
  document.addEventListener('visibilitychange', syncStats);
  syncStats();
  void subscribeVideo();
});

onBeforeUnmount(() => {
  disposed = true;
  stopStats();
  statsObserver?.disconnect();
  statsObserver = null;
  document.removeEventListener('visibilitychange', syncStats);
  resizeObserver?.disconnect();
  resizeObserver = null;
  if (channel) {
    channel.onmessage = () => undefined;
    channel = null;
  }
  pendingFrame = null;
});
</script>

<template>
  <div ref="stageRef" class="stage">
    <canvas
      ref="canvasRef" class="stage__canvas"
      :class="{ 'stage__canvas--hidden': !hasFrame, 'stage__canvas--control': canControl }"
      :style="canvasStyle" tabindex="0" role="application" aria-roledescription="Удалённый экран"
      :aria-label="canControl ? 'Удалённый экран с управлением' : 'Удалённый экран только для просмотра'"
      :aria-describedby="instructionsId"
      @pointermove="onPointerMove" @pointerdown="onPointerDown" @pointerup="onPointerUp" @pointercancel="onPointerCancel"
      @wheel.prevent="onWheel" @contextmenu.prevent @keydown="onCanvasKeyDown" @keyup="onKeyUp"
      @focus="focused = true" @blur="handleBlur"
    ></canvas>

    <p :id="instructionsId" class="sr-only">
      <template v-if="canControl">Интерактивный удалённый экран. Нажмите на экран или перейдите к нему клавишей Tab, чтобы захватить клавиатуру и мышь. Клавиша Esc освобождает ввод и снимает фокус с экрана; потеря фокуса или переключение вкладки также освобождают ввод.</template>
      <template v-else>Удалённый экран только для просмотра. Ввод с клавиатуры и мышь не передаются, пока хост не разрешит управление. Клавиша Esc снимает фокус с экрана.</template>
    </p>

    <div v-if="showOverlay" class="overlay" role="status">
      <span v-if="descriptorIcon" class="overlay__icon" aria-hidden="true">
        <Icon :name="descriptorIcon" :size="22" />
      </span>
      <span v-else class="overlay__spinner" aria-hidden="true"></span>
      <p class="overlay__title">{{ overlayTitle }}</p>
      <p class="overlay__text">{{ overlayText }}</p>
    </div>

    <div v-if="canControl && hasFrame && !focused && !paused && !streamError" class="hint" aria-hidden="true">
      <Icon name="mouse" :size="14" />
      Нажмите на экран, чтобы управлять клавиатурой и мышью
    </div>
    <div v-else-if="canControl && hasFrame && focused && !paused && !streamError" class="hint" aria-hidden="true">
      <Icon name="keyboard" :size="14" />
      Esc — освободить ввод и снять фокус
    </div>
    <div v-else-if="clientActive && !canControl && hasFrame" class="hint hint--view" aria-hidden="true">
      <Icon name="eye" :size="14" />
      Только просмотр — ввод не передаётся
    </div>
  </div>
</template>

<style scoped lang="scss">
.stage {
  position: relative;
  display: flex;
  align-items: center;
  justify-content: center;
  flex: 1 1 auto;
  min-height: 0;
  min-width: 0;
  padding: 10px;
  overflow: hidden;
  border: 1px solid var(--border);
  border-radius: var(--radius);
  background:
    radial-gradient(circle at 50% 0%, rgba(53, 201, 189, 0.06), transparent 55%),
    var(--stage);
}

.stage__canvas {
  display: block;
  max-width: 100%;
  max-height: 100%;
  border-radius: 6px;
  background: #02040a;
  box-shadow: 0 18px 44px -22px rgba(0, 0, 0, 0.9);
  outline: none;
  touch-action: none;
  user-select: none;
}

.stage__canvas--hidden {
  visibility: hidden;
}

.stage__canvas--control {
  cursor: default;
}

.stage__canvas:focus-visible {
  box-shadow:
    0 0 0 2px var(--focus),
    0 18px 44px -22px rgba(0, 0, 0, 0.9);
}

.overlay {
  position: absolute;
  top: 50%;
  left: 50%;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 6px;
  width: min(380px, calc(100% - 40px));
  padding: 18px 20px;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius);
  background: rgba(10, 16, 26, 0.92);
  box-shadow: var(--shadow-pop);
  text-align: center;
  transform: translate(-50%, -50%);
}

.overlay__icon {
  display: inline-flex;
  color: var(--warning);
}

.overlay__spinner {
  width: 24px;
  height: 24px;
  border: 2.5px solid rgba(148, 180, 214, 0.2);
  border-top-color: var(--accent);
  border-radius: 50%;
  animation: spin 800ms linear infinite;
}

.overlay__title {
  color: var(--text);
  font-size: 14px;
  font-weight: 650;
}

.overlay__text {
  color: var(--text-muted);
  font-size: 12.5px;
  line-height: 1.5;
}

.hint {
  position: absolute;
  bottom: 16px;
  left: 50%;
  display: inline-flex;
  align-items: center;
  gap: 7px;
  max-width: calc(100% - 32px);
  padding: 6px 12px;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-pill);
  background: rgba(10, 16, 26, 0.88);
  color: var(--text-soft);
  font-size: 12px;
  white-space: nowrap;
  transform: translateX(-50%);
  pointer-events: none;
}

.hint--view {
  color: var(--warning);
  border-color: var(--warning-line);
}
</style>
