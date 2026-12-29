<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref } from 'vue';
import Icon from './Icon.vue';
import { rotateHostPassword, saveSettings } from '@/actions';
import { copyToClipboard } from '@/clipboard';
import { pushToast, state } from '@/store';
import type { PasswordMode } from '@/api';

const host = computed(() => state.host);
const settings = computed(() => state.settings);
const running = computed(() => state.host?.running === true);
const rotateBusy = ref(false);
const switchBusy = ref(false);
const copied = ref(false);
const copyAnnouncement = ref('');
let copyTimer: number | null = null;

const passwordMode = computed<PasswordMode>(() => {
  if (settings.value) return settings.value.passwordMode;
  if (host.value?.authMode === 'approval') return 'approval';
  return host.value?.sessionPassword ? 'session' : 'permanent';
});
const permanentConfigured = computed(() => settings.value?.permanentPasswordConfigured === true);
const sessionPassword = computed(() => host.value?.sessionPassword ?? null);

async function rotate(): Promise<void> {
  if (rotateBusy.value) return;
  rotateBusy.value = true;
  const result = await rotateHostPassword();
  rotateBusy.value = false;
  if (result.ok) {
    pushToast('success', 'Сессионный пароль обновлён. Старый пароль больше не действует.');
  } else {
    pushToast('error', `Не удалось обновить пароль: ${result.error.message}`);
  }
}

async function enableApproval(): Promise<void> {
  if (switchBusy.value) return;
  const current = settings.value;
  if (!current) {
    pushToast('error', 'Настройки недоступны: нет связи с локальным ядром.');
    return;
  }
  switchBusy.value = true;
  const result = await saveSettings({
    hostName: current.hostName,
    port: current.port,
    passwordMode: 'approval',
    permanentPasswordConfigured: current.permanentPasswordConfigured,
  });
  switchBusy.value = false;
  if (result.ok) {
    pushToast(
      'success',
      running.value
        ? 'Подключение без пароля включено. Перезапустите хост, чтобы применить режим.'
        : 'Подключение без пароля включено.',
    );
  } else {
    pushToast('error', `Не удалось изменить способ входа: ${result.error.message}`);
  }
}

async function announceCopy(message: string): Promise<void> {
  copyAnnouncement.value = '';
  await nextTick();
  copyAnnouncement.value = message;
}

async function copyPassword(value: string): Promise<void> {
  const ok = await copyToClipboard(value);
  if (!ok) {
    void announceCopy('Не удалось скопировать пароль.');
    pushToast('error', 'Не удалось скопировать пароль в буфер обмена.');
    return;
  }
  copied.value = true;
  if (copyTimer !== null) window.clearTimeout(copyTimer);
  copyTimer = window.setTimeout(() => {
    copied.value = false;
    copyAnnouncement.value = '';
    copyTimer = null;
  }, 1600);
  await announceCopy('Пароль скопирован.');
}

function goSettings(): void {
  state.activeTab = 'settings';
}

onBeforeUnmount(() => {
  if (copyTimer !== null) window.clearTimeout(copyTimer);
});
</script>

<template>
  <div class="auth-block">
    <span class="sr-only" role="status" aria-atomic="true">{{ copyAnnouncement }}</span>
    <template v-if="passwordMode === 'session'">
      <div class="auth-block__head">
        <h3 class="auth-block__title">Сессионный пароль</h3>
        <span class="badge badge--accent">Новый при каждом запуске</span>
      </div>
      <template v-if="running && sessionPassword">
        <div class="session-pass">
          <span class="mono session-pass__value">{{ sessionPassword }}</span>
          <button
            type="button"
            class="btn btn--ghost btn--sm session-pass__copy"
            :aria-label="copied ? 'Пароль скопирован' : 'Скопировать сессионный пароль'"
            @click="copyPassword(sessionPassword)"
          >
            <Icon :name="copied ? 'check' : 'copy'" :size="15" />
            <span>{{ copied ? 'Скопировано' : 'Копировать' }}</span>
          </button>
        </div>
        <div class="auth-block__actions">
          <button type="button" class="btn btn--sm" :disabled="rotateBusy" @click="rotate">
            <span v-if="rotateBusy" class="spin" aria-hidden="true"></span>
            <Icon v-else name="refresh" :size="14" />
            Создать новый пароль
          </button>
          <span class="field__hint">После обновления старый пароль перестаёт действовать.</span>
        </div>
      </template>
      <p v-else-if="running" class="field__hint">Сессионный пароль ещё не сформирован.</p>
      <p v-else class="field__hint">Сессионный пароль появится после запуска хоста.</p>
    </template>

    <template v-else-if="passwordMode === 'permanent'">
      <div class="auth-block__head">
        <h3 class="auth-block__title">Постоянный пароль</h3>
        <span class="badge" :class="permanentConfigured ? 'badge--success' : 'badge--warn'">
          {{ permanentConfigured ? 'Настроен' : 'Не настроен' }}
        </span>
      </div>
      <p class="field__hint">
        Подключения проверяются по постоянному паролю. Пароль хранится только в виде хеша Argon2id PHC и не
        отображается в приложении.
      </p>
      <div class="auth-block__actions">
        <button type="button" class="btn btn--sm" @click="goSettings">
          <Icon name="settings" :size="14" />
          {{ permanentConfigured ? 'Сменить пароль в настройках' : 'Задать пароль в настройках' }}
        </button>
        <span v-if="!permanentConfigured" class="field__hint">
          Пока пароль не задан, вход по постоянному паролю невозможен.
        </span>
      </div>
    </template>

    <template v-else>
      <div class="auth-block__head">
        <h3 class="auth-block__title">Подтверждение на хосте</h3>
        <span class="badge badge--sky">Без пароля</span>
      </div>
      <p class="field__hint">
        Каждое входящее подключение требует вашего подтверждения на этом компьютере. Запрос появится в разделе
        «Сессия» и в карточке активного сеанса.
      </p>
    </template>

    <div v-if="passwordMode !== 'approval'" class="auth-block__switch">
      <button
        type="button"
        class="btn btn--sm auth-block__switch-btn"
        :disabled="switchBusy || !settings"
        @click="enableApproval"
      >
        <span v-if="switchBusy" class="spin" aria-hidden="true"></span>
        <Icon v-else name="shield" :size="14" />
        Включить подключение без пароля (подтверждение на ПК)
      </button>
      <span class="field__hint">
        Каждое подключение подтверждается кнопкой «Разрешить» на этом компьютере. Режим применится при следующем
        запуске хоста.
      </span>
    </div>
  </div>
</template>

<style scoped lang="scss">
.auth-block {
  display: flex;
  flex-direction: column;
  gap: 9px;
  padding-top: 16px;
  border-top: 1px solid var(--border);
}

.auth-block__head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: 8px;
}

.auth-block__title {
  font-size: 13.5px;
  font-weight: 650;
  color: var(--text);
}

.auth-block__actions {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px 12px;
}

.auth-block__actions .field__hint {
  flex: 1 1 240px;
  max-width: 60ch;
}

.auth-block__switch {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px 12px;
  margin-top: 2px;
  padding-top: 12px;
  border-top: 1px dashed var(--border);
}

.auth-block__switch-btn {
  white-space: normal;
  text-align: left;
}

.auth-block__switch .field__hint {
  flex: 1 1 220px;
  max-width: 60ch;
}

.session-pass {
  display: flex;
  align-items: center;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: 8px 10px;
  padding: 10px 10px 10px 16px;
  border: 1px solid var(--accent-line);
  border-radius: 12px;
  background: var(--surface-inset);
}

.session-pass__value {
  flex: 1 1 auto;
  min-width: 0;
  color: var(--accent-strong);
  font-size: clamp(22px, 3vw, 30px);
  font-weight: 700;
  letter-spacing: 0.1em;
  line-height: 1.25;
  overflow-wrap: anywhere;
}

.session-pass__copy {
  flex: none;
  color: var(--text-muted);
}
</style>
