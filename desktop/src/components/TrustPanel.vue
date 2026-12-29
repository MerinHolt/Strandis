<script setup lang="ts">
import { computed, onBeforeUnmount, ref, useId } from 'vue';
import Icon from './Icon.vue';
import PasswordInput from './PasswordInput.vue';
import SafetyCode from './SafetyCode.vue';
import { confirmTrust } from '@/actions';
import { formatHostPort, safetyCodeFromPin } from '@/format';
import { state } from '@/store';
import type { ClientStatus } from '@/api';

const props = defineProps<{
  client: ClientStatus;
}>();

const savePin = ref(true);
const label = ref(state.connectAttempt?.label ?? props.client.label ?? '');
const password = ref('');
const busy = ref(false);
const labelId = useId();
const labelHintId = useId();
const passwordId = useId();
const passwordHintId = useId();

const isPasswordMode = computed(() => props.client.authMode === 'password');
const destination = computed(() =>
  formatHostPort(
    props.client.host ?? state.connectAttempt?.host,
    props.client.port ?? state.connectAttempt?.port,
  ),
);
const safetyCode = computed(
  () => props.client.safetyCode ?? safetyCodeFromPin(props.client.pin ?? state.connectAttempt?.pin),
);
const canSubmit = computed(() => !busy.value);

async function accept(): Promise<void> {
  if (busy.value) return;
  busy.value = true;
  const enteredPassword = isPasswordMode.value && password.value.length > 0 ? password.value : null;
  password.value = '';
  await confirmTrust({
    accept: true,
    savePin: savePin.value,
    label: label.value.trim().length > 0 ? label.value.trim() : null,
    password: enteredPassword,
  });
  busy.value = false;
}

async function cancel(): Promise<void> {
  if (busy.value) return;
  busy.value = true;
  password.value = '';
  await confirmTrust({ accept: false, savePin: false, label: null, password: null });
  busy.value = false;
}

onBeforeUnmount(() => {
  password.value = '';
});
</script>

<template>
  <section class="card trust" aria-labelledby="trust-title">
    <div class="trust__head">
      <span class="trust__icon" aria-hidden="true">
        <Icon name="shield" :size="22" />
      </span>
      <div>
        <p class="eyebrow">Первый контакт с хостом</p>
        <h2 id="trust-title" class="trust__title" tabindex="-1" data-phase-heading>
          Подтвердите подлинность хоста
        </h2>
      </div>
    </div>

    <div class="trust__dest">
      <span class="trust__dest-label">Вы подключаетесь к</span>
      <span class="trust__dest-value mono">{{ destination }}</span>
      <span v-if="client.authMode" class="badge">
        {{ isPasswordMode ? 'Защита паролем' : 'Подтверждение оператором' }}
      </span>
    </div>

    <div class="trust__code">
      <span class="trust__code-label">Код безопасности</span>
      <SafetyCode :code="safetyCode" size="xl" tone="accent" />
      <p class="trust__code-help">
        Сравните код с экраном компьютера-хоста. Если код отличается, нажмите «Отмена» — подключаться небезопасно.
      </p>
    </div>

    <div class="trust__form">
      <label class="check">
        <input v-model="savePin" type="checkbox" :disabled="busy" />
        <span class="check__box" aria-hidden="true">
          <Icon v-if="savePin" name="check" :size="12" :stroke-width="2.6" />
        </span>
        <span class="check__text">Сохранить пин и добавить хост в сохранённые</span>
      </label>

      <div class="field">
        <label class="field__label" :for="labelId">Название компьютера (необязательно)</label>
        <input
          :id="labelId"
          v-model="label"
          class="input"
          type="text"
          maxlength="80"
          placeholder="Например, Рабочий ПК"
          autocomplete="off"
          :aria-describedby="labelHintId"
          :disabled="busy"
        />
        <p :id="labelHintId" class="field__hint">
          Отображается на хосте в запросе подтверждения и сохраняется как имя хоста.
        </p>
      </div>

      <div v-if="isPasswordMode" class="field">
        <label class="field__label" :for="passwordId">Пароль хоста (необязательно)</label>
        <PasswordInput
          :id="passwordId"
          v-model="password"
          placeholder="Можно ввести сейчас или на следующем шаге"
          :described-by="passwordHintId"
          :disabled="busy"
        />
        <p :id="passwordHintId" class="field__hint">
          Пароль передаётся только после подтверждения доверия.
        </p>
      </div>
      <p v-else class="field__hint">
        После подтверждения оператор на хосте разрешит подключение на своём экране.
      </p>
    </div>

    <div class="trust__actions">
      <button type="button" class="btn btn--primary btn--lg" :disabled="!canSubmit" @click="accept">
        <span v-if="busy" class="spin" aria-hidden="true"></span>
        <Icon v-else name="shield" :size="17" />
        Доверять и подключиться
      </button>
      <button type="button" class="btn btn--lg" :disabled="busy" @click="cancel">Отмена</button>
    </div>
  </section>
</template>

<style scoped lang="scss">
.trust {
  display: flex;
  flex-direction: column;
  gap: 18px;
  border-color: var(--accent-line);
}

.trust__head {
  display: flex;
  align-items: flex-start;
  gap: 12px;
}

.trust__icon {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex: none;
  width: 44px;
  height: 44px;
  border: 1px solid var(--accent-line);
  border-radius: 12px;
  background: var(--accent-soft);
  color: var(--accent-strong);
}

.trust__title {
  margin-top: 2px;
  font-size: 20px;
  font-weight: 650;
  line-height: 1.25;
}

.trust__dest {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px 10px;
  padding: 12px 14px;
  border: 1px solid var(--border);
  border-radius: 11px;
  background: var(--bg-elevated);
}

.trust__dest-label {
  color: var(--text-faint);
  font-size: 11.5px;
  font-weight: 600;
}

.trust__dest-value {
  color: var(--text);
  font-size: 16px;
  font-weight: 650;
  overflow-wrap: anywhere;
}

.trust__code {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 8px;
  padding: 22px 16px 18px;
  border: 1px solid var(--border);
  border-radius: var(--radius);
  background: var(--surface-inset);
  text-align: center;
}

.trust__code-label {
  color: var(--text-faint);
  font-size: 11px;
  font-weight: 650;
  letter-spacing: 0.14em;
  text-transform: uppercase;
}

.trust__code-help {
  max-width: 54ch;
  margin-top: 4px;
  color: var(--text-muted);
  font-size: 12.5px;
  line-height: 1.5;
}

.trust__form {
  display: flex;
  flex-direction: column;
  gap: 13px;
}

.check {
  display: inline-flex;
  align-items: center;
  gap: 9px;
  cursor: pointer;
  user-select: none;
  width: fit-content;
}

.check input {
  position: absolute;
  opacity: 0;
  width: 1px;
  height: 1px;
}

.check__box {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex: none;
  width: 18px;
  height: 18px;
  border: 1px solid var(--border-strong);
  border-radius: 5px;
  background: var(--bg-elevated);
  color: var(--accent-ink);
  transition:
    background var(--transition),
    border-color var(--transition);
}

.check input:checked + .check__box {
  background: var(--accent);
  border-color: transparent;
}

.check input:focus-visible + .check__box {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}

.check input:disabled + .check__box {
  opacity: 0.55;
}

.check__text {
  font-size: 13px;
  font-weight: 600;
  color: var(--text);
}

.trust__actions {
  display: flex;
  flex-wrap: wrap;
  gap: 10px;
}
</style>
