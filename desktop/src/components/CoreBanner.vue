<script setup lang="ts">
import Icon from './Icon.vue';

defineProps<{
  title: string;
  detail: string;
  retrying?: boolean;
}>();

const emit = defineEmits<{
  retry: [];
}>();
</script>

<template>
  <div class="core-banner" role="alert">
    <span class="core-banner__icon" aria-hidden="true">
      <Icon name="alert" :size="18" />
    </span>
    <div class="core-banner__body">
      <p class="core-banner__title">{{ title }}</p>
      <p class="core-banner__text">
        Команды локального ядра не выполняются. Если приложение открыто в обычном браузере, запустите его
        внутри Strandis Desktop. Технические подробности: <code class="mono">{{ detail }}</code>
      </p>
    </div>
    <button type="button" class="btn btn--sm" :disabled="retrying" @click="emit('retry')">
      <span v-if="retrying" class="spin" aria-hidden="true"></span>
      <Icon v-else name="refresh" :size="14" />
      Повторить
    </button>
  </div>
</template>

<style scoped lang="scss">
.core-banner {
  flex: none;
  display: flex;
  align-items: flex-start;
  gap: 12px;
  margin: 14px 32px 0;
  padding: 12px 14px;
  border: 1px solid var(--danger-line);
  border-radius: var(--radius);
  background: rgba(53, 18, 24, 0.72);
  color: #ffd2d4;
}

.core-banner__icon {
  flex: none;
  margin-top: 1px;
  color: var(--danger);
}

.core-banner__body {
  flex: 1 1 auto;
  min-width: 0;
}

.core-banner__title {
  font-size: 13px;
  font-weight: 650;
  color: #ffe4e5;
}

.core-banner__text {
  margin-top: 3px;
  font-size: 12.5px;
  line-height: 1.5;
  color: #efb9bd;
  overflow-wrap: anywhere;
}

.core-banner .btn {
  flex: none;
}
</style>
