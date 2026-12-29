<script setup lang="ts">
import { computed } from 'vue';
import Icon from './Icon.vue';
import { state } from '@/store';
import { useHostApproval } from '@/useHostApproval';

const { pending, approveBusy, decide } = useHostApproval();
// The "This PC" tab already shows its own pending block in HostSessionCard.
const visible = computed(() => pending.value !== null && state.activeTab !== 'thisPc');
const clientName = computed(() => pending.value?.clientName || 'Неизвестный клиент');
</script>

<template>
  <div v-if="pending && visible" class="approval-banner" role="alert" aria-atomic="true">
    <span class="approval-banner__icon" aria-hidden="true">
      <Icon name="computer" :size="17" />
    </span>
    <div class="approval-banner__body">
      <p class="approval-banner__title">Запрос на подключение</p>
      <p class="approval-banner__who">
        <span class="approval-banner__name">{{ clientName }}</span>
        <span class="approval-banner__addr mono">{{ pending.remoteAddress }}</span>
      </p>
    </div>
    <div class="approval-banner__actions">
      <button
        type="button"
        class="btn btn--primary btn--sm"
        :disabled="approveBusy"
        @click="decide(pending.requestId, true)"
      >
        <span v-if="approveBusy" class="spin" aria-hidden="true"></span>
        <Icon v-else name="check" :size="14" />
        Разрешить
      </button>
      <button
        type="button"
        class="btn btn--danger btn--sm"
        :disabled="approveBusy"
        @click="decide(pending.requestId, false)"
      >
        <Icon name="close" :size="14" />
        Отклонить
      </button>
    </div>
  </div>
</template>

<style scoped lang="scss">
.approval-banner {
  flex: none;
  display: flex;
  align-items: center;
  gap: 12px;
  margin: 14px 32px 0;
  padding: 10px 14px;
  border: 1px solid var(--warning-line);
  border-radius: var(--radius);
  background: var(--warning-soft);
  color: var(--text);
  box-shadow: var(--shadow-pop);
}

.approval-banner__icon {
  flex: none;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 32px;
  height: 32px;
  border: 1px solid var(--warning-line);
  border-radius: 10px;
  background: rgba(239, 180, 90, 0.16);
  color: var(--warning);
}

.approval-banner__body {
  flex: 1 1 auto;
  min-width: 0;
}

.approval-banner__title {
  color: #f4d6a4;
  font-size: 12px;
  font-weight: 650;
  letter-spacing: 0.02em;
}

.approval-banner__who {
  display: flex;
  align-items: baseline;
  flex-wrap: wrap;
  gap: 4px 10px;
  margin-top: 2px;
}

.approval-banner__name {
  color: var(--text);
  font-size: 14px;
  font-weight: 650;
  overflow-wrap: anywhere;
}

.approval-banner__addr {
  color: var(--text-muted);
  font-size: 12px;
  overflow-wrap: anywhere;
}

.approval-banner__actions {
  flex: none;
  display: flex;
  align-items: center;
  gap: 6px;
}

@media (max-width: 760px) {
  .approval-banner {
    flex-wrap: wrap;
    margin: 12px 16px 0;
  }

  .approval-banner__actions {
    margin-left: auto;
  }
}
</style>
