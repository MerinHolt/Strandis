<script setup lang="ts">
import { computed, onMounted, ref, useId, watch } from 'vue';
import Icon from './Icon.vue';
import ToggleSwitch from './ToggleSwitch.vue';
import { getAutostart, setAutostart, updateSettings } from '@/actions';
import { pushToast, state } from '@/store';

const titleId = useId();
const offlineNoteId = useId();
const autostartErrorId = useId();

const autostartEnabled = ref(false);
const autostartLoading = ref(true);
const autostartBusy = ref(false);
const autostartError = ref('');
const preventSleepBusy = ref(false);

const coreOffline = computed(() => state.coreError !== null);
const settings = computed(() => state.settings);
const settingsUnavailable = computed(() => coreOffline.value || settings.value === null);
const preventSleep = computed(() => settings.value?.preventSleep === true);
const integrationBusy = computed(() => autostartBusy.value || preventSleepBusy.value);

const autostartDisabled = computed(
  () => settingsUnavailable.value || autostartLoading.value || autostartError.value.length > 0,
);
const preventSleepDisabled = computed(() => settingsUnavailable.value);
const autostartBusyState = computed(() => autostartBusy.value || autostartLoading.value);

const offlineNote = computed(() =>
  coreOffline.value
    ? 'Нет связи с локальным ядром Strandis. Настройки интеграции недоступны до восстановления связи.'
    : 'Настройки Strandis ещё не загружены или недоступны. Параметры интеграции временно отключены.',
);
const offlineDescription = computed(() => (settingsUnavailable.value ? offlineNoteId : undefined));
const autostartDescribedBy = computed(() => {
  const ids: string[] = [];
  if (offlineDescription.value) ids.push(offlineDescription.value);
  if (autostartError.value) ids.push(autostartErrorId);
  return ids.length > 0 ? ids.join(' ') : undefined;
});

const busyAnnouncement = computed(() => (integrationBusy.value ? 'Применяем…' : ''));
const showLoading = computed(() => autostartLoading.value && !settingsUnavailable.value);
const loadingAnnouncement = computed(() => (showLoading.value ? 'Проверяем состояние автозапуска…' : ''));

async function loadAutostart(): Promise<void> {
  if (coreOffline.value) {
    autostartLoading.value = false;
    return;
  }
  autostartLoading.value = true;
  const result = await getAutostart();
  autostartLoading.value = false;
  if (result.ok) {
    autostartEnabled.value = result.value;
    autostartError.value = '';
  } else {
    autostartError.value = `Не удалось узнать состояние автозапуска: ${result.error.message}`;
  }
}

function retryAutostart(): void {
  if (autostartLoading.value || autostartBusy.value) return;
  void loadAutostart();
}

async function onAutostartToggle(next: boolean): Promise<void> {
  if (autostartBusy.value || autostartDisabled.value) return;
  const previous = autostartEnabled.value;
  autostartBusy.value = true;
  const result = await setAutostart(next);
  autostartBusy.value = false;
  if (result.ok) {
    autostartEnabled.value = result.value;
    pushToast(
      'success',
      result.value ? 'Автозапуск Strandis включён.' : 'Автозапуск Strandis выключен.',
    );
  } else {
    autostartEnabled.value = previous;
    pushToast('error', `Не удалось изменить автозапуск: ${result.error.message}`);
  }
}

async function onPreventSleepToggle(next: boolean): Promise<void> {
  if (preventSleepBusy.value || preventSleepDisabled.value) return;
  const current = settings.value;
  if (!current) {
    pushToast('error', 'Настройки недоступны: нет связи с локальным ядром.');
    return;
  }
  preventSleepBusy.value = true;
  const result = await updateSettings({ preventSleep: next });
  preventSleepBusy.value = false;
  if (result.ok) {
    pushToast(
      'success',
      result.value.preventSleep
        ? 'Компьютер не будет засыпать, пока хост запущен.'
        : 'Компьютер снова может засыпать.',
    );
  } else {
    pushToast('error', `Не удалось изменить режим сна: ${result.error.message}`);
  }
}

watch(coreOffline, (offline, wasOffline) => {
  if (wasOffline && !offline) void loadAutostart();
});

onMounted(() => {
  if (coreOffline.value) {
    autostartLoading.value = false;
    return;
  }
  void loadAutostart();
});
</script>

<template>
  <section class="card system-card" :aria-labelledby="titleId">
    <div class="card__head">
      <div>
        <p class="eyebrow eyebrow--muted">Windows</p>
        <h2 :id="titleId" class="card__title">Интеграция с Windows</h2>
        <p class="card__sub">Автозапуск при входе в систему, режим сна и работа из трея.</p>
      </div>
    </div>

    <span class="sr-only" role="status" aria-live="polite">{{ busyAnnouncement }}</span>
    <span class="sr-only" role="status" aria-live="polite">{{ loadingAnnouncement }}</span>

    <p v-if="settingsUnavailable" :id="offlineNoteId" class="note note--warn" role="alert">
      <Icon class="note__icon" name="alert" :size="16" />
      <span>{{ offlineNote }}</span>
    </p>

    <div class="system-card__rows">
      <div class="system-card__row">
        <ToggleSwitch
          :model-value="autostartEnabled"
          label="Запускать Strandis при входе в Windows"
          description="Windows откроет Strandis, а он сам запустит хост."
          :disabled="autostartDisabled"
          :busy="autostartBusyState"
          :described-by="autostartDescribedBy"
          @update:model-value="onAutostartToggle"
        />
        <p v-if="showLoading" class="field__hint system-card__status">
          <span class="spin system-card__spin" aria-hidden="true"></span>
          Проверяем состояние автозапуска…
        </p>
        <div v-if="autostartError" class="system-card__error">
          <p :id="autostartErrorId" class="inline-error" role="alert">{{ autostartError }}</p>
          <button
            v-if="!coreOffline"
            type="button"
            class="btn btn--ghost btn--sm system-card__retry"
            aria-label="Повторить проверку автозапуска"
            :disabled="autostartLoading || autostartBusy"
            @click="retryAutostart"
          >
            Повторить
          </button>
        </div>
      </div>

      <div class="system-card__row">
        <ToggleSwitch
          :model-value="preventSleep"
          label="Не давать компьютеру засыпать, пока хост запущен"
          description="Экран и система не будут засыпать во время работы хоста, в том числе при управлении с телефона."
          :disabled="preventSleepDisabled"
          :busy="preventSleepBusy"
          :described-by="offlineDescription"
          @update:model-value="onPreventSleepToggle"
        />
      </div>
    </div>

    <p class="field__hint system-card__tray">
      Пока Strandis запущен, в меню значка в трее есть пункт «Остановить хост».
    </p>
  </section>
</template>

<style scoped lang="scss">
.system-card {
  display: flex;
  flex-direction: column;
  gap: 14px;
}

.system-card .card__head {
  margin-bottom: 0;
}

.system-card__rows {
  display: flex;
  flex-direction: column;
  gap: 14px;
}

.system-card__row {
  display: flex;
  flex-direction: column;
  gap: 6px;
  min-width: 0;
}

.system-card__row + .system-card__row {
  padding-top: 14px;
  border-top: 1px solid var(--border);
}

.system-card__status {
  display: flex;
  align-items: center;
  gap: 8px;
  color: var(--text-muted);
}

.system-card__spin {
  width: 14px;
  height: 14px;
}

.system-card__error {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px 10px;
}

.system-card__error .inline-error {
  flex: 1 1 200px;
  min-width: 0;
}

.system-card__retry {
  flex: none;
}

.system-card__tray {
  max-width: 72ch;
  color: var(--text-muted);
}

@media (max-width: 520px) {
  .system-card__row {
    gap: 8px;
  }
}
</style>
