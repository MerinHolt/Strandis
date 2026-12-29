<script setup lang="ts">
import { onBeforeUnmount, ref } from 'vue';
import Icon from './Icon.vue';
import { pushToast } from '@/store';

const props = withDefaults(
  defineProps<{
    value: string;
    label?: string;
    mono?: boolean;
    wrap?: boolean;
    copyLabel?: string;
    disabled?: boolean;
  }>(),
  { label: '', mono: true, wrap: true, copyLabel: 'Копировать', disabled: false },
);

const copied = ref(false);
let resetTimer: number | null = null;

async function copyText(text: string): Promise<boolean> {
  try {
    if (navigator.clipboard && window.isSecureContext) {
      await navigator.clipboard.writeText(text);
      return true;
    }
  } catch {
    // Fall through to the legacy selection-based copy path.
  }
  try {
    const area = document.createElement('textarea');
    area.value = text;
    area.setAttribute('readonly', 'true');
    area.style.position = 'fixed';
    area.style.opacity = '0';
    document.body.appendChild(area);
    area.select();
    const ok = document.execCommand('copy');
    document.body.removeChild(area);
    return ok;
  } catch {
    return false;
  }
}

async function handleCopy(): Promise<void> {
  if (props.disabled || props.value.length === 0) return;
  const ok = await copyText(props.value);
  if (!ok) {
    pushToast('error', 'Не удалось скопировать текст в буфер обмена.');
    return;
  }
  copied.value = true;
  if (resetTimer !== null) window.clearTimeout(resetTimer);
  resetTimer = window.setTimeout(() => {
    copied.value = false;
    resetTimer = null;
  }, 1600);
}

onBeforeUnmount(() => {
  if (resetTimer !== null) window.clearTimeout(resetTimer);
});
</script>

<template>
  <div class="copy-field">
    <span v-if="label" class="copy-field__label">{{ label }}</span>
    <div class="copy-field__box">
      <code class="copy-field__value" :class="{ 'copy-field__value--mono': mono, 'copy-field__value--nowrap': !wrap }">
        {{ value }}
      </code>
      <button
        type="button"
        class="btn btn--ghost btn--sm copy-field__btn"
        :disabled="disabled || value.length === 0"
        :aria-label="copied ? 'Скопировано' : `${copyLabel}: ${label || value.slice(0, 32)}`"
        @click="handleCopy"
      >
        <Icon :name="copied ? 'check' : 'copy'" :size="15" />
        <span>{{ copied ? 'Скопировано' : copyLabel }}</span>
      </button>
    </div>
  </div>
</template>

<style scoped lang="scss">
.copy-field {
  display: flex;
  flex-direction: column;
  gap: 6px;
  min-width: 0;
}

.copy-field__label {
  color: var(--text-muted);
  font-size: 12px;
  font-weight: 600;
}

.copy-field__box {
  display: flex;
  align-items: center;
  gap: 8px;
  min-height: 42px;
  padding: 5px 6px 5px 12px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--surface-inset);
}

.copy-field__value {
  flex: 1 1 auto;
  min-width: 0;
  color: var(--text);
  font-size: 12.5px;
  line-height: 1.5;
  overflow-wrap: anywhere;
  word-break: break-word;
}

.copy-field__value--mono {
  font-family: var(--font-mono);
}

.copy-field__value--nowrap {
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  overflow-wrap: normal;
  word-break: normal;
}

.copy-field__btn {
  flex: none;
  color: var(--text-muted);
}
</style>
