<script setup lang="ts">
import { computed, onBeforeUnmount, ref } from 'vue';
import Icon from './Icon.vue';
import PasswordInput from './PasswordInput.vue';
import ConfirmDialog from './ConfirmDialog.vue';
import { clearPermanentPassword, setPermanentPassword } from '@/actions';
import { utf8ByteLength } from '@/keymap';
import { pushToast, state } from '@/store';

const MIN_BYTES = 12;
const MAX_BYTES = 256;

const password = ref('');
const confirm = ref('');
const saving = ref(false);
const clearing = ref(false);
const confirmOpen = ref(false);

const settings = computed(() => state.settings);
const configured = computed(() => settings.value?.permanentPasswordConfigured === true);
const bytes = computed(() => utf8ByteLength(password.value));
const passwordError = computed(() => {
  if (password.value.length === 0) return '';
  if (bytes.value < MIN_BYTES) return `Минимум ${MIN_BYTES} байт в UTF-8 (сейчас ${bytes.value}).`;
  if (bytes.value > MAX_BYTES) return `Максимум ${MAX_BYTES} байт в UTF-8 (сейчас ${bytes.value}).`;
  return '';
});
const mismatchError = computed(() => {
  if (confirm.value.length === 0) return '';
  return confirm.value === password.value ? '' : 'Пароли не совпадают.';
});
const canSave = computed(
  () =>
    settings.value !== null &&
    password.value.length > 0 &&
    confirm.value === password.value &&
    passwordError.value === '',
);

async function submit(): Promise<void> {
  if (saving.value || !canSave.value) return;
  const value = password.value;
  saving.value = true;
  const result = await setPermanentPassword(value);
  saving.value = false;
  password.value = '';
  confirm.value = '';
  if (result.ok) {
    pushToast('success', configured.value ? 'Постоянный пароль обновлён.' : 'Постоянный пароль задан.');
  } else {
    pushToast('error', `Не удалось сохранить пароль: ${result.error.message}`);
  }
}

async function clearPassword(): Promise<void> {
  if (clearing.value) return;
  confirmOpen.value = false;
  clearing.value = true;
  const result = await clearPermanentPassword();
  clearing.value = false;
  password.value = '';
  confirm.value = '';
  if (result.ok) {
    pushToast('success', 'Постоянный пароль удалён.');
  } else {
    pushToast('error', `Не удалось удалить пароль: ${result.error.message}`);
  }
}

onBeforeUnmount(() => {
  password.value = '';
  confirm.value = '';
});
</script>

<template>
  <section class="card password-card" aria-labelledby="password-settings-title">
    <div class="card__head">
      <div>
        <p class="eyebrow eyebrow--muted">Безопасность</p>
        <h2 id="password-settings-title" class="card__title">Постоянный пароль</h2>
        <p class="card__sub">Используется, когда для хоста выбран режим «Постоянный пароль».</p>
      </div>
      <span class="badge" :class="configured ? 'badge--success' : 'badge--warn'">
        {{ configured ? 'Пароль задан' : 'Пароль не задан' }}
      </span>
    </div>

    <p class="field__hint password-card__about">
      Постоянный пароль хранится только в виде хеша Argon2id (PHC) и никогда не отображается и не записывается в
      журналы. Сессионный пароль создаётся заново при каждом запуске хоста и обновляется в разделе «Этот компьютер».
    </p>

    <form class="password-card__form" novalidate @submit.prevent="submit">
      <div class="field">
        <label class="field__label" for="permanent-password">Новый пароль</label>
        <PasswordInput
          id="permanent-password"
          v-model="password"
          placeholder="Не менее 12 байт UTF-8"
          autocomplete="new-password"
          :disabled="saving || clearing || !settings"
          :invalid="passwordError.length > 0"
          :described-by="passwordError ? 'permanent-password-error' : 'permanent-password-hint'"
        />
        <p v-if="passwordError" id="permanent-password-error" class="inline-error" role="alert">{{ passwordError }}</p>
        <p id="permanent-password-hint" class="field__hint">
          Длина от {{ MIN_BYTES }} до {{ MAX_BYTES }} байт в UTF-8. Введено: <span class="mono">{{ bytes }}</span> /
          {{ MAX_BYTES }} байт.
        </p>
      </div>

      <div class="field">
        <label class="field__label" for="permanent-password-confirm">Повторите пароль</label>
        <PasswordInput
          id="permanent-password-confirm"
          v-model="confirm"
          placeholder="Введите пароль ещё раз"
          autocomplete="new-password"
          :disabled="saving || clearing || !settings"
          :invalid="mismatchError.length > 0"
          :described-by="mismatchError ? 'permanent-password-confirm-error' : undefined"
        />
        <p v-if="mismatchError" id="permanent-password-confirm-error" class="inline-error" role="alert">
          {{ mismatchError }}
        </p>
      </div>

      <div class="password-card__actions">
        <button type="submit" class="btn btn--primary" :disabled="saving || clearing || !canSave">
          <span v-if="saving" class="spin" aria-hidden="true"></span>
          <Icon v-else name="key" :size="16" />
          {{ configured ? 'Сменить пароль' : 'Задать пароль' }}
        </button>
        <button
          v-if="configured"
          type="button"
          class="btn btn--danger"
          :disabled="saving || clearing"
          @click="confirmOpen = true"
        >
          <span v-if="clearing" class="spin" aria-hidden="true"></span>
          <Icon v-else name="trash" :size="16" />
          Удалить постоянный пароль
        </button>
      </div>
    </form>

    <ConfirmDialog
      :open="confirmOpen"
      title="Удалить постоянный пароль?"
      message="После удаления подключения по постоянному паролю будут невозможны, пока пароль не будет задан снова. Активные сеансы не затрагиваются."
      confirm-label="Удалить"
      :danger="true"
      @confirm="clearPassword"
      @cancel="confirmOpen = false"
    />
  </section>
</template>

<style scoped lang="scss">
.password-card {
  display: flex;
  flex-direction: column;
  gap: 14px;
}

.password-card .card__head {
  margin-bottom: 0;
}

.password-card__about {
  max-width: 78ch;
}

.password-card__form {
  display: flex;
  flex-direction: column;
  gap: 13px;
}

.password-card__actions {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
  padding-top: 4px;
}
</style>
