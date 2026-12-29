<script setup lang="ts">
import { computed } from 'vue';
import { formatSafetyCode } from '@/format';

const props = withDefaults(
  defineProps<{
    code: string | null | undefined;
    size?: 'sm' | 'md' | 'lg' | 'xl';
    tone?: 'default' | 'accent';
    label?: string;
  }>(),
  { size: 'md', tone: 'default', label: '' },
);

const formatted = computed(() => formatSafetyCode(props.code));
const empty = computed(() => formatted.value === '—');
</script>

<template>
  <span class="safety">
    <span v-if="label" class="safety__label">{{ label }}</span>
    <span
      class="safety__code mono"
      :class="[`safety__code--${size}`, `safety__code--${tone}`, { 'safety__code--empty': empty }]"
    >
      {{ formatted }}
    </span>
  </span>
</template>

<style scoped lang="scss">
.safety {
  display: inline-flex;
  flex-direction: column;
  gap: 4px;
  min-width: 0;
}

.safety__label {
  color: var(--text-faint);
  font-size: 11px;
  font-weight: 650;
  letter-spacing: 0.12em;
  text-transform: uppercase;
}

.safety__code {
  display: inline-block;
  color: var(--text-soft);
  letter-spacing: 0.06em;
  line-height: 1.25;
  white-space: nowrap;
  font-variant-numeric: tabular-nums;
}

.safety__code--sm {
  font-size: 12.5px;
}

.safety__code--md {
  font-size: 15px;
  font-weight: 600;
}

.safety__code--lg {
  font-size: clamp(20px, 2.4vw, 28px);
  font-weight: 650;
  letter-spacing: 0.08em;
}

.safety__code--xl {
  font-size: clamp(24px, 3.4vw, 38px);
  font-weight: 700;
  letter-spacing: 0.1em;
}

.safety__code--accent {
  color: var(--accent-strong);
}

.safety__code--empty {
  color: var(--text-faint);
  letter-spacing: normal;
}
</style>
