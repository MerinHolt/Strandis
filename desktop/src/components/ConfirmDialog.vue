<script setup lang="ts">
import { nextTick, onBeforeUnmount, ref, useId, watch } from 'vue';
import Icon from './Icon.vue';

const props = withDefaults(
  defineProps<{
    open: boolean;
    title: string;
    message: string;
    confirmLabel?: string;
    cancelLabel?: string;
    danger?: boolean;
  }>(),
  { confirmLabel: 'Подтвердить', cancelLabel: 'Отмена', danger: false },
);

const emit = defineEmits<{
  confirm: [];
  cancel: [];
}>();

const titleId = useId();
const messageId = useId();
const dialogRef = ref<HTMLDivElement | null>(null);
const confirmRef = ref<HTMLButtonElement | null>(null);
let previousFocus: HTMLElement | null = null;

async function focusDialog(): Promise<void> {
  await nextTick();
  confirmRef.value?.focus();
}

function close(): void {
  emit('cancel');
}

function confirm(): void {
  emit('confirm');
}

function onKeydown(event: KeyboardEvent): void {
  if (!props.open) return;
  if (event.key === 'Escape') {
    event.preventDefault();
    close();
    return;
  }
  if (event.key !== 'Tab') return;
  const root = dialogRef.value;
  if (!root) return;
  const focusable = Array.from(root.querySelectorAll<HTMLElement>('button:not([disabled])'));
  if (focusable.length === 0) {
    event.preventDefault();
    return;
  }
  const first = focusable[0];
  const last = focusable[focusable.length - 1];
  if (!first || !last) return;
  const active = document.activeElement;
  if (!root.contains(active)) {
    event.preventDefault();
    (event.shiftKey ? last : first).focus();
    return;
  }
  if (event.shiftKey && active === first) {
    event.preventDefault();
    last.focus();
  } else if (!event.shiftKey && active === last) {
    event.preventDefault();
    first.focus();
  }
}

function removeKeydown(): void {
  document.removeEventListener('keydown', onKeydown);
}

function restoreFocus(): void {
  if (!previousFocus) return;
  previousFocus.focus();
  previousFocus = null;
}

watch(
  () => props.open,
  (open) => {
    if (open) {
      previousFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null;
      document.removeEventListener('keydown', onKeydown);
      document.addEventListener('keydown', onKeydown);
      void focusDialog();
    } else {
      removeKeydown();
      restoreFocus();
    }
  },
  { immediate: true },
);

onBeforeUnmount(() => {
  removeKeydown();
  restoreFocus();
});
</script>

<template>
  <Teleport to="body">
    <Transition name="dialog">
      <div v-if="open" class="dialog-backdrop" @mousedown.self="close">
        <div
          ref="dialogRef"
          class="dialog"
          role="alertdialog"
          aria-modal="true"
          :aria-labelledby="titleId"
          :aria-describedby="messageId"
        >
          <div class="dialog__head">
            <span class="dialog__icon" :class="{ 'dialog__icon--danger': danger }" aria-hidden="true">
              <Icon :name="danger ? 'alert' : 'info'" :size="18" />
            </span>
            <h2 :id="titleId" class="dialog__title">{{ title }}</h2>
          </div>
          <p :id="messageId" class="dialog__message">{{ message }}</p>
          <div class="dialog__actions">
            <button type="button" class="btn" @click="close">{{ cancelLabel }}</button>
            <button
              ref="confirmRef"
              type="button"
              class="btn"
              :class="danger ? 'btn--danger-solid' : 'btn--primary'"
              @click="confirm"
            >
              {{ confirmLabel }}
            </button>
          </div>
        </div>
      </div>
    </Transition>
  </Teleport>
</template>

<style scoped lang="scss">
.dialog-backdrop {
  position: fixed;
  inset: 0;
  z-index: 100;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 24px;
  background: rgba(3, 6, 11, 0.72);
}

.dialog {
  width: min(440px, 100%);
  padding: 20px 22px 18px;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-lg);
  background: var(--surface);
  box-shadow: var(--shadow-pop);
}

.dialog__head {
  display: flex;
  align-items: center;
  gap: 10px;
}

.dialog__icon {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex: none;
  width: 34px;
  height: 34px;
  border-radius: 10px;
  background: var(--sky-soft);
  color: var(--sky);
}

.dialog__icon--danger {
  background: var(--danger-soft);
  color: var(--danger);
}

.dialog__title {
  font-size: 16px;
  font-weight: 650;
  line-height: 1.3;
}

.dialog__message {
  margin-top: 12px;
  color: var(--text-muted);
  font-size: 13px;
  line-height: 1.55;
}

.dialog__actions {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  margin-top: 18px;
}

.dialog-enter-active,
.dialog-leave-active {
  transition: opacity 140ms ease;
}

.dialog-enter-from,
.dialog-leave-to {
  opacity: 0;
}
</style>
