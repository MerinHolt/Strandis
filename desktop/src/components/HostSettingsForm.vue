<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import Icon from './Icon.vue';
import { updateSettings } from '@/actions';
import { isValidHostName, isValidPort } from '@/format';
import { passwordModeLabel } from '@/labels';
import { pushToast, state } from '@/store';
import type { PasswordMode } from '@/api';

const PASSWORD_MODES: readonly PasswordMode[] = ['session', 'permanent', 'approval'];

const hostName = ref('');
const portText = ref('7443');
const passwordMode = ref<PasswordMode>('approval');
const saving = ref(false);
const hostError = ref('');
const portError = ref('');

const settings = computed(() => state.settings);
const modeOptions = computed(() => PASSWORD_MODES.map((mode) => ({ value: mode, label: passwordModeLabel(mode) })));
const permanentWarning = computed(
  () => passwordMode.value === 'permanent' && settings.value?.permanentPasswordConfigured !== true,
);

interface SettingsSnapshot {
  hostName: string;
  portText: string;
  passwordMode: PasswordMode;
}

let previousSettings: SettingsSnapshot | null = null;

watch(
  settings,
  (value) => {
    if (!value) return;
    const next: SettingsSnapshot = {
      hostName: value.hostName,
      portText: String(value.port),
      passwordMode: value.passwordMode,
    };
    if (previousSettings === null) {
      hostName.value = next.hostName;
      portText.value = next.portText;
      passwordMode.value = next.passwordMode;
      hostError.value = '';
      portError.value = '';
    } else {
      if (hostName.value === previousSettings.hostName) hostName.value = next.hostName;
      if (portText.value === previousSettings.portText) portText.value = next.portText;
      if (passwordMode.value === previousSettings.passwordMode) passwordMode.value = next.passwordMode;
    }
    previousSettings = next;
  },
  { immediate: true },
);

function parsePort(raw: string): number | null {
  const trimmed = raw.trim();
  if (!/^[0-9]{1,5}$/.test(trimmed)) return null;
  const value = Number(trimmed);
  return isValidPort(value) ? value : null;
}

async function save(): Promise<void> {
  if (saving.value) return;
  const trimmedName = hostName.value.trim();
  const port = parsePort(portText.value);
  hostError.value = isValidHostName(trimmedName)
    ? ''
    : 'Имя компьютера должно содержать от 1 до 64 символов и не содержать управляющих символов.';
  portError.value = port === null ? 'Порт должен быть целым числом от 1 до 65535.' : '';
  if (hostError.value || portError.value || port === null) return;
  if (!settings.value) {
    pushToast('error', 'Настройки недоступны: нет связи с локальным ядром.');
    return;
  }
  saving.value = true;
  const result = await updateSettings({
    hostName: trimmedName,
    port,
    passwordMode: passwordMode.value,
  });
  saving.value = false;
  if (result.ok) {
    hostName.value = result.value.hostName;
    portText.value = String(result.value.port);
    pushToast('success', 'Настройки хоста сохранены.');
  } else {
    pushToast('error', `Не удалось сохранить настройки: ${result.error.message}`);
  }
}
</script>

<template>
  <section class="card settings-form" aria-labelledby="host-settings-title">
    <div class="card__head">
      <div>
        <p class="eyebrow eyebrow--muted">Хост</p>
        <h2 id="host-settings-title" class="card__title">Параметры этого компьютера</h2>
        <p class="card__sub">Имя в сети, порт прослушивания и способ подтверждения входящих подключений.</p>
      </div>
    </div>

    <p v-if="!settings" class="note note--warn">
      <Icon class="note__icon" name="alert" :size="16" />
      <span>Настройки пока недоступны: нет связи с локальным ядром Strandis. Повторите после восстановления связи.</span>
    </p>

    <form class="settings-form__body" novalidate @submit.prevent="save">
      <div class="field">
        <label class="field__label" for="settings-host-name">Имя компьютера</label>
        <input
          id="settings-host-name"
          v-model="hostName"
          class="input"
          type="text"
          maxlength="64"
          placeholder="Например, Рабочий ПК"
          autocomplete="off"
          :disabled="saving || !settings"
          :aria-invalid="hostError.length > 0 || undefined"
          :aria-describedby="
            hostError ? 'settings-host-name-error settings-host-name-hint' : 'settings-host-name-hint'
          "
        />
        <p v-if="hostError" id="settings-host-name-error" class="inline-error" role="alert">{{ hostError }}</p>
        <p id="settings-host-name-hint" class="field__hint">
          От 1 до 64 символов. Отображается у клиента при подтверждении подключения и в журнале.
        </p>
      </div>

      <div class="settings-form__row">
        <div class="field settings-form__port">
          <label class="field__label" for="settings-port">Порт</label>
          <input
            id="settings-port"
            v-model="portText"
            class="input input--mono"
            type="text"
            inputmode="numeric"
            maxlength="5"
            placeholder="7443"
            autocomplete="off"
            :disabled="saving || !settings"
            :aria-invalid="portError.length > 0 || undefined"
            :aria-describedby="portError ? 'settings-port-error settings-port-hint' : 'settings-port-hint'"
          />
          <p v-if="portError" id="settings-port-error" class="inline-error" role="alert">{{ portError }}</p>
          <p id="settings-port-hint" class="field__hint">
            Целое число от 1 до 65535. Новый порт применяется после перезапуска хоста.
          </p>
        </div>

        <div class="field settings-form__mode">
          <label class="field__label" for="settings-password-mode">Способ входа</label>
          <select
            id="settings-password-mode"
            v-model="passwordMode"
            class="select"
            :disabled="saving || !settings"
            aria-describedby="settings-password-mode-hint"
          >
            <option v-for="option in modeOptions" :key="option.value" :value="option.value">
              {{ option.label }}
            </option>
          </select>
          <p id="settings-password-mode-hint" class="field__hint">
            {{
              passwordMode === 'session'
                ? 'Пароль создаётся при запуске хоста и меняется при каждом запуске или обновлении.'
                : passwordMode === 'permanent'
                  ? 'Пароль задаётся один раз и проверяется при каждом подключении.'
                  : 'Каждое подключение подтверждается вручную на этом компьютере, пароль не нужен.'
            }}
          </p>
        </div>
      </div>

      <div v-if="permanentWarning" class="note note--warn">
        <Icon class="note__icon" name="alert" :size="16" />
        <span>
          Выбран постоянный пароль, но он ещё не задан. Задайте его в карточке «Постоянный пароль» ниже, иначе
          клиенты не смогут войти.
        </span>
      </div>

      <div class="settings-form__actions">
        <button type="submit" class="btn btn--primary" :disabled="saving || !settings">
          <span v-if="saving" class="spin" aria-hidden="true"></span>
          <Icon v-else name="check" :size="16" />
          Сохранить настройки
        </button>
        <span class="field__hint">Изменения имени и режима входа вступают в силу при следующем запуске хоста.</span>
      </div>
    </form>
  </section>
</template>

<style scoped lang="scss">
.settings-form {
  display: flex;
  flex-direction: column;
  gap: 14px;
}

.settings-form .card__head {
  margin-bottom: 0;
}

.settings-form__body {
  display: flex;
  flex-direction: column;
  gap: 14px;
}

.settings-form__row {
  display: grid;
  grid-template-columns: 128px minmax(0, 1fr);
  gap: 12px;
}

.settings-form__actions {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px 12px;
  padding-top: 4px;
}

.settings-form__actions .field__hint {
  flex: 1 1 240px;
}

@media (max-width: 620px) {
  .settings-form__row {
    grid-template-columns: 1fr;
  }
}
</style>
