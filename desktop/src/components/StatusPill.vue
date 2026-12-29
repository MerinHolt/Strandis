<script setup lang="ts">
withDefaults(
  defineProps<{
    tone?: 'neutral' | 'accent' | 'success' | 'warn' | 'danger';
    dot?: boolean;
    pulse?: boolean;
  }>(),
  { tone: 'neutral', dot: true, pulse: false },
);
</script>

<template>
  <span class="status-pill" :class="[`status-pill--${tone}`, { 'status-pill--pulse': pulse }]">
    <span v-if="dot" class="status-pill__dot" aria-hidden="true"></span>
    <slot />
  </span>
</template>

<style scoped lang="scss">
.status-pill {
  display: inline-flex;
  align-items: center;
  gap: 7px;
  padding: 3px 9px 3px 8px;
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  background: var(--surface-2);
  color: var(--text-muted);
  font-size: 11.5px;
  font-weight: 600;
  line-height: 1.45;
  white-space: nowrap;
}

.status-pill__dot {
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: currentColor;
  box-shadow: 0 0 0 3px rgba(148, 180, 214, 0.08);
}

.status-pill--accent {
  color: var(--accent-strong);
  background: var(--accent-soft);
  border-color: var(--accent-line);
}

.status-pill--success {
  color: var(--success);
  background: var(--success-soft);
  border-color: var(--success-line);
}

.status-pill--warn {
  color: var(--warning);
  background: var(--warning-soft);
  border-color: var(--warning-line);
}

.status-pill--danger {
  color: var(--danger);
  background: var(--danger-soft);
  border-color: var(--danger-line);
}

.status-pill--pulse .status-pill__dot {
  animation: pill-pulse 1.6s ease-in-out infinite;
}

@keyframes pill-pulse {
  0%,
  100% {
    box-shadow: 0 0 0 0 currentColor;
    opacity: 1;
  }
  50% {
    box-shadow: 0 0 0 4px transparent;
    opacity: 0.55;
  }
}
</style>
