<script setup lang="ts">
import Icon from './Icon.vue';
import type { IconName } from '@/icons';

withDefaults(
  defineProps<{
    icon?: IconName;
    title: string;
    text?: string;
    compact?: boolean;
  }>(),
  { icon: 'info', text: '', compact: false },
);
</script>

<template>
  <div class="empty" :class="{ 'empty--compact': compact }">
    <span class="empty__icon" aria-hidden="true">
      <Icon :name="icon" :size="compact ? 18 : 22" />
    </span>
    <div class="empty__body">
      <p class="empty__title">{{ title }}</p>
      <p v-if="text" class="empty__text">{{ text }}</p>
      <div v-if="$slots.default" class="empty__actions">
        <slot />
      </div>
    </div>
  </div>
</template>

<style scoped lang="scss">
.empty {
  display: flex;
  align-items: flex-start;
  gap: 14px;
  padding: 22px 20px;
  border: 1px dashed var(--border-strong);
  border-radius: var(--radius);
  background: var(--bg-elevated);
}

.empty--compact {
  padding: 14px 14px;
  gap: 11px;
}

.empty__icon {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex: none;
  width: 40px;
  height: 40px;
  border: 1px solid var(--border);
  border-radius: 11px;
  background: var(--surface-2);
  color: var(--accent);
}

.empty--compact .empty__icon {
  width: 32px;
  height: 32px;
  border-radius: 9px;
}

.empty__body {
  min-width: 0;
}

.empty__title {
  color: var(--text);
  font-size: 13.5px;
  font-weight: 650;
}

.empty__text {
  margin-top: 4px;
  color: var(--text-muted);
  font-size: 12.5px;
  line-height: 1.5;
  max-width: 60ch;
}

.empty__actions {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
  margin-top: 12px;
}
</style>
