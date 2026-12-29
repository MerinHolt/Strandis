<script setup lang="ts">
import { computed } from 'vue';
import Icon from './Icon.vue';
import { dismissToast, state, type ToastItem } from '@/store';
import type { IconName } from '@/icons';

const ICONS: Record<ToastItem['level'], IconName> = {
  info: 'info',
  success: 'check',
  warn: 'alert',
  error: 'alert',
};

const toasts = computed(() => state.toasts);
</script>

<template>
  <div class="toast-stack" role="region" aria-label="Уведомления" aria-live="polite">
    <TransitionGroup name="toast">
      <div
        v-for="toast in toasts"
        :key="toast.id"
        class="toast"
        :class="`toast--${toast.level}`"
        :role="toast.level === 'error' || toast.level === 'warn' ? 'alert' : 'status'"
      >
        <span class="toast__icon" aria-hidden="true">
          <Icon :name="ICONS[toast.level]" :size="16" />
        </span>
        <p class="toast__message">{{ toast.message }}</p>
        <button
          type="button"
          class="toast__close"
          aria-label="Закрыть уведомление"
          @click="dismissToast(toast.id)"
        >
          <Icon name="close" :size="14" />
        </button>
      </div>
    </TransitionGroup>
  </div>
</template>

<style scoped lang="scss">
.toast-stack {
  position: fixed;
  top: 18px;
  right: 22px;
  z-index: 90;
  display: flex;
  flex-direction: column;
  align-items: flex-end;
  gap: 8px;
  width: min(390px, calc(100vw - 32px));
  pointer-events: none;
}

.toast {
  pointer-events: auto;
  display: flex;
  align-items: flex-start;
  gap: 10px;
  width: 100%;
  padding: 11px 10px 11px 12px;
  border: 1px solid var(--border-strong);
  border-left: 3px solid var(--sky);
  border-radius: 11px;
  background: #111b2b;
  box-shadow: var(--shadow-pop);
  color: var(--text);
}

.toast--success {
  border-left-color: var(--success);
}

.toast--warn {
  border-left-color: var(--warning);
}

.toast--error {
  border-left-color: var(--danger);
}

.toast__icon {
  flex: none;
  margin-top: 1px;
  color: var(--sky);
}

.toast--success .toast__icon {
  color: var(--success);
}

.toast--warn .toast__icon {
  color: var(--warning);
}

.toast--error .toast__icon {
  color: var(--danger);
}

.toast__message {
  flex: 1 1 auto;
  min-width: 0;
  font-size: 12.5px;
  line-height: 1.5;
  overflow-wrap: anywhere;
}

.toast__close {
  flex: none;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 36px;
  height: 36px;
  margin: -6px -8px -6px 0;
  padding: 0;
  border: 0;
  border-radius: 8px;
  background: transparent;
  color: var(--text-faint);
}

.toast__close:hover {
  background: var(--surface-3);
  color: var(--text);
}

.toast-enter-active,
.toast-leave-active {
  transition:
    opacity 180ms ease,
    transform 180ms ease;
}

.toast-enter-from,
.toast-leave-to {
  opacity: 0;
  transform: translateX(18px);
}

.toast-move {
  transition: transform 180ms ease;
}
</style>
