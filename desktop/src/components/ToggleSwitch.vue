<script setup lang="ts">
import { useId } from 'vue';

const props = withDefaults(
  defineProps<{
    modelValue: boolean;
    label: string;
    description?: string;
    disabled?: boolean;
  }>(),
  { description: '', disabled: false },
);

const emit = defineEmits<{
  'update:modelValue': [value: boolean];
}>();

const labelId = useId();
const descId = useId();

function toggle(): void {
  if (props.disabled) return;
  emit('update:modelValue', !props.modelValue);
}
</script>

<template>
  <div class="toggle" :class="{ 'toggle--disabled': disabled }">
    <span class="toggle__text">
      <span :id="labelId" class="toggle__label">{{ label }}</span>
      <span v-if="description" :id="descId" class="toggle__desc">{{ description }}</span>
    </span>
    <button
      type="button"
      role="switch"
      class="toggle__track"
      :class="{ 'toggle__track--on': modelValue }"
      :aria-checked="modelValue"
      :aria-labelledby="labelId"
      :aria-describedby="description ? descId : undefined"
      :disabled="disabled"
      @click="toggle"
    >
      <span class="toggle__thumb" aria-hidden="true"></span>
    </button>
  </div>
</template>

<style scoped lang="scss">
.toggle {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
}

.toggle--disabled {
  opacity: 0.55;
}

.toggle__text {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}

.toggle__label {
  color: var(--text);
  font-size: 13px;
  font-weight: 600;
}

.toggle__desc {
  color: var(--text-muted);
  font-size: 12px;
  line-height: 1.4;
}

.toggle__track {
  position: relative;
  flex: none;
  width: 40px;
  height: 24px;
  padding: 0;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-pill);
  background: var(--surface-3);
  transition:
    background var(--transition),
    border-color var(--transition);
}

.toggle__track--on {
  background: var(--accent);
  border-color: transparent;
}

.toggle__track:disabled {
  cursor: not-allowed;
}

.toggle__thumb {
  position: absolute;
  top: 3px;
  left: 3px;
  width: 16px;
  height: 16px;
  border-radius: 50%;
  background: #dfe9f5;
  box-shadow: 0 1px 3px rgba(0, 0, 0, 0.4);
  transition: transform var(--transition);
}

.toggle__track--on .toggle__thumb {
  transform: translateX(16px);
  background: #05211f;
}
</style>
