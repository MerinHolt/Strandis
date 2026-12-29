<script setup lang="ts">
import { ref } from 'vue';
import Icon from './Icon.vue';

const model = defineModel<string>({ required: true });

withDefaults(
  defineProps<{
    id: string;
    placeholder?: string;
    autocomplete?: string;
    disabled?: boolean;
    invalid?: boolean;
    describedBy?: string;
    large?: boolean;
    toggleLabel?: boolean;
  }>(),
  {
    placeholder: '',
    autocomplete: 'off',
    disabled: false,
    invalid: false,
    describedBy: undefined,
    large: false,
    toggleLabel: false,
  },
);

const visible = ref(false);
</script>

<template>
  <div class="secret">
    <input
      :id="id"
      v-model="model"
      :type="visible ? 'text' : 'password'"
      class="input secret__input"
      :class="{ 'input--lg': large }"
      :placeholder="placeholder"
      :autocomplete="autocomplete"
      :disabled="disabled"
      :aria-invalid="invalid || undefined"
      :aria-describedby="describedBy"
      autocapitalize="off"
      autocorrect="off"
      spellcheck="false"
    />
    <button
      type="button"
      class="secret__toggle"
      :class="{ 'secret__toggle--labeled': toggleLabel }"
      :aria-label="visible ? 'Скрыть пароль' : 'Показать пароль'"
      :aria-pressed="visible"
      :disabled="disabled"
      @click="visible = !visible"
    >
      <Icon :name="visible ? 'eyeOff' : 'eye'" :size="16" />
      <span v-if="toggleLabel">{{ visible ? 'Скрыть' : 'Показать' }}</span>
    </button>
  </div>
</template>

<style scoped lang="scss">
.secret {
  position: relative;
  display: flex;
  align-items: center;
}

.secret__input {
  padding-right: 48px;
}

.secret__toggle {
  position: absolute;
  right: 2px;
  top: 50%;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 5px;
  min-width: 36px;
  height: 36px;
  padding: 0 8px;
  border: 0;
  border-radius: 7px;
  background: transparent;
  color: var(--text-faint);
  font-size: 11.5px;
  font-weight: 600;
  transform: translateY(-50%);
  transition:
    background var(--transition),
    color var(--transition);
}

.secret__toggle:hover:not(:disabled) {
  background: var(--surface-3);
  color: var(--text);
}

.secret__toggle:disabled {
  opacity: 0.5;
  cursor: not-allowed;
}

.secret__toggle--labeled {
  padding: 0 10px;
}

.secret:has(.secret__toggle--labeled) .secret__input {
  padding-right: 104px;
}
</style>
