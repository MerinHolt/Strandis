<script setup lang="ts">
import { computed, onBeforeUnmount, ref, useId, watch } from 'vue';
import Icon from './Icon.vue';
import PasswordInput from './PasswordInput.vue';
import SafetyCode from './SafetyCode.vue';
import { cancelConnect, submitAuth } from '@/actions';
import { formatHostPort, safetyCodeFromPin } from '@/format';
import { state } from '@/store';
import type { ClientStatus } from '@/api';

const props = defineProps<{
  client: ClientStatus;
}>();

const password = ref('');
const busy = ref(false);
const inputId = useId();
const hintId = useId();

const destination = computed(() =>
  formatHostPort(
    props.client.host ?? state.connectAttempt?.host,
    props.client.port ?? state.connectAttempt?.port,
  ),
);
const safetyCode = computed(
  () => props.client.safetyCode ?? safetyCodeFromPin(props.client.pin ?? state.connectAttempt?.pin),
);
const canSubmit = computed(() => !busy.value && password.value.length > 0);

watch(
  () => props.client.phase,
  (phase) => {
    if (phase !== 'awaitingPassword') password.value = '';
  },
);

async function submit(): Promise<void> {
  if (!canSubmit.value) return;
  const entered = password.value;
  password.value = '';
  busy.value = true;
  await submitAuth(entered);
  busy.value = false;
}

async function cancel(): Promise<void> {
  if (busy.value) return;
  busy.value = true;
  password.value = '';
  await cancelConnect();
  busy.value = false;
}

onBeforeUnmount(() => {
  password.value = '';
});
</script>

<template>
  <section class="card auth" aria-labelledby="auth-title">
    <div class="auth__head">
      <span class="auth__icon" aria-hidden="true">
        <Icon name="lock" :size="20" />
      </span>
      <div>
        <p class="eyebrow">Хост запрашивает пароль</p>
        <h2 id="auth-title" class="auth__title" tabindex="-1" data-phase-heading>Введите пароль хоста</h2>
      </div>
    </div>

    <div class="auth__dest">
      <div class="stack stack--sm grow">
        <span class="faint small">Компьютер-хост</span>
        <span class="mono auth__dest-value">{{ destination }}</span>
        <span v-if="client.label" class="muted small">{{ client.label }}</span>
      </div>
      <SafetyCode :code="safetyCode" size="md" label="Код безопасности" />
    </div>

    <form class="stack" @submit.prevent="submit">
      <div class="field">
        <label class="field__label" :for="inputId">Пароль</label>
        <PasswordInput
          :id="inputId"
          v-model="password"
          large
          placeholder="Введите пароль"
          :described-by="hintId"
          :disabled="busy"
        />
        <p :id="hintId" class="field__hint">Пароль не сохраняется на этом компьютере.</p>
      </div>
      <div class="auth__actions">
        <button type="submit" class="btn btn--primary btn--lg" :disabled="!canSubmit">
          <span v-if="busy" class="spin" aria-hidden="true"></span>
          <Icon v-else name="arrowRight" :size="17" />
          Войти
        </button>
        <button type="button" class="btn btn--lg" :disabled="busy" @click="cancel">Отмена</button>
      </div>
    </form>
  </section>
</template>

<style scoped lang="scss">
.auth {
  display: flex;
  flex-direction: column;
  gap: 18px;
  border-color: var(--sky-line);
}

.auth__head {
  display: flex;
  align-items: flex-start;
  gap: 12px;
}

.auth__icon {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex: none;
  width: 42px;
  height: 42px;
  border: 1px solid var(--sky-line);
  border-radius: 12px;
  background: var(--sky-soft);
  color: var(--sky);
}

.auth__title {
  margin-top: 2px;
  font-size: 20px;
  font-weight: 650;
  line-height: 1.25;
}

.auth__dest {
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

.auth__dest-value {
  color: var(--text);
  font-size: 15px;
  font-weight: 650;
  overflow-wrap: anywhere;
}

.auth__actions {
  display: flex;
  flex-wrap: wrap;
  gap: 10px;
  margin-top: 4px;
}
</style>
