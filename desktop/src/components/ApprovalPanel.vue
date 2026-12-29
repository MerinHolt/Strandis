<script setup lang="ts">
import { computed, ref, useId } from 'vue';
import Icon from './Icon.vue';
import SafetyCode from './SafetyCode.vue';
import { cancelConnect } from '@/actions';
import { formatHostPort, safetyCodeFromPin } from '@/format';
import { state } from '@/store';
import type { ClientStatus } from '@/api';

const props = defineProps<{
  client: ClientStatus;
}>();

const busy = ref(false);
const titleId = useId();

const destination = computed(() =>
  formatHostPort(
    props.client.host ?? state.connectAttempt?.host,
    props.client.port ?? state.connectAttempt?.port,
  ),
);
const safetyCode = computed(
  () => props.client.safetyCode ?? safetyCodeFromPin(props.client.pin ?? state.connectAttempt?.pin),
);

async function cancel(): Promise<void> {
  if (busy.value) return;
  busy.value = true;
  await cancelConnect();
  busy.value = false;
}
</script>

<template>
  <section class="card approval" :aria-labelledby="titleId">
    <div class="approval__top">
      <span class="approval__orb" aria-hidden="true">
        <span class="spin"></span>
      </span>
      <div>
        <p class="eyebrow">Ожидание оператора</p>
        <h2 :id="titleId" class="approval__title" tabindex="-1" data-phase-heading>
          Ожидает подтверждения на компьютере-хосте…
        </h2>
      </div>
    </div>
    <p class="approval__text">
      Попросите оператора на хосте открыть вкладку «Сессия» и нажать «Разрешить».
    </p>
    <div class="approval__dest">
      <div class="stack stack--sm grow">
        <span class="faint small">Компьютер-хост</span>
        <span class="mono approval__dest-value">{{ destination }}</span>
      </div>
      <SafetyCode :code="safetyCode" size="md" label="Код безопасности" />
    </div>
    <div class="approval__actions">
      <button type="button" class="btn btn--lg" :disabled="busy" @click="cancel">
        <span v-if="busy" class="spin" aria-hidden="true"></span>
        <Icon v-else name="close" :size="16" />
        Отменить подключение
      </button>
    </div>
  </section>
</template>

<style scoped lang="scss">
.approval {
  display: flex;
  flex-direction: column;
  gap: 16px;
  border-color: var(--warning-line);
}

.approval__top {
  display: flex;
  align-items: flex-start;
  gap: 12px;
}

.approval__orb {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex: none;
  width: 42px;
  height: 42px;
  border: 1px solid var(--warning-line);
  border-radius: 12px;
  background: var(--warning-soft);
}

.approval__title {
  margin-top: 2px;
  font-size: 19px;
  font-weight: 650;
  line-height: 1.3;
}

.approval__text {
  color: var(--text-soft);
  font-size: 13px;
  line-height: 1.55;
}

.approval__dest {
  display: flex;
  align-items: center;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: 12px 20px;
  padding: 13px 15px;
  border: 1px solid var(--border);
  border-radius: 11px;
  background: var(--bg-elevated);
}

.approval__dest-value {
  color: var(--text);
  font-size: 15px;
  font-weight: 650;
  overflow-wrap: anywhere;
}

.approval__actions {
  display: flex;
  flex-wrap: wrap;
  gap: 10px;
}
</style>
