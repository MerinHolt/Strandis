<script setup lang="ts">
import { computed, ref, useId } from 'vue';
import Icon from './Icon.vue';
import { formatHostPort, isTrustedSavedHost } from '@/format';
import { normalizeHostInput } from '@/invite';
import { state } from '@/store';
import type { SavedHost } from '@/api';

const props = withDefaults(
  defineProps<{
    busy?: boolean;
  }>(),
  { busy: false },
);

const emit = defineEmits<{
  connect: [target: { host: string; port: number; label: string }];
}>();

const manualHost = ref('');
const manualPort = ref('7443');
const manualLabel = ref('');
const manualError = ref('');
const manualErrorField = ref<'host' | 'port' | null>(null);
const errorId = useId();
const labelHintId = useId();

function findSaved(host: string, port: number): { trusted: SavedHost | null; any: SavedHost | null } {
  const matching = state.savedHosts.filter(
    (saved) => saved.host.toLowerCase() === host.toLowerCase() && saved.port === port,
  );
  return { trusted: matching.find(isTrustedSavedHost) ?? null, any: matching[0] ?? null };
}

const normalizedManual = computed(() => normalizeHostInput(manualHost.value));
const manualPortNumber = computed(() => {
  const raw = manualPort.value.trim();
  if (!/^[1-9][0-9]{0,4}$/.test(raw)) return null;
  const port = Number(raw);
  return port >= 1 && port <= 65535 ? port : null;
});
const manualMatch = computed(() => {
  if (!normalizedManual.value || manualPortNumber.value === null) return null;
  return findSaved(normalizedManual.value, manualPortNumber.value);
});
const manualMatchNote = computed(() => {
  const match = manualMatch.value;
  if (!match) return '';
  if (match.trusted) {
    return `Найден сохранённый хост «${match.trusted.label || formatHostPort(match.trusted.host, match.trusted.port)}»: будет использован сохранённый пин.`;
  }
  if (match.any) {
    return 'Этот хост сохранён без доверенного пина — потребуется подтвердить код безопасности.';
  }
  return '';
});

function submitManual(): void {
  if (props.busy) return;
  const host = normalizedManual.value;
  const port = manualPortNumber.value;
  if (!host) {
    manualError.value = 'Укажите корректный адрес хоста: IPv4, IPv6 или доменное имя.';
    manualErrorField.value = 'host';
    return;
  }
  if (port === null) {
    manualError.value = 'Порт должен быть целым числом от 1 до 65535 без ведущих нулей.';
    manualErrorField.value = 'port';
    return;
  }
  manualError.value = '';
  manualErrorField.value = null;
  emit('connect', { host, port, label: manualLabel.value.trim() });
}
</script>

<template>
  <form class="manual" novalidate @submit.prevent="submitManual">
    <div class="manual-grid">
      <div class="field">
        <label class="field__label" for="connect-host">Адрес хоста</label>
        <input
          id="connect-host"
          v-model="manualHost"
          class="input input--mono"
          type="text"
          placeholder="192.168.1.20 или desktop.lan"
          autocomplete="off"
          autocapitalize="off"
          spellcheck="false"
          :disabled="busy"
          :aria-invalid="manualErrorField === 'host' || undefined"
          :aria-describedby="manualErrorField === 'host' ? errorId : undefined"
        />
      </div>
      <div class="field">
        <label class="field__label" for="connect-port">Порт</label>
        <input
          id="connect-port"
          v-model="manualPort"
          class="input input--mono"
          type="text"
          inputmode="numeric"
          maxlength="5"
          placeholder="7443"
          autocomplete="off"
          :disabled="busy"
          :aria-invalid="manualErrorField === 'port' || undefined"
          :aria-describedby="manualErrorField === 'port' ? errorId : undefined"
        />
      </div>
    </div>
    <div class="field">
      <label class="field__label" for="connect-label">Название хоста (необязательно)</label>
      <input
        id="connect-label"
        v-model="manualLabel"
        class="input"
        type="text"
        maxlength="80"
        placeholder="Например, Рабочий ПК"
        autocomplete="off"
        :disabled="busy"
        :aria-describedby="manualMatchNote ? labelHintId : undefined"
      />
      <p v-if="manualMatchNote" :id="labelHintId" class="field__hint">{{ manualMatchNote }}</p>
    </div>

    <p v-if="manualError" :id="errorId" class="inline-error" role="alert">{{ manualError }}</p>

    <div class="manual__actions">
      <button type="submit" class="btn btn--primary btn--lg" :disabled="busy">
        <span v-if="busy" class="spin" aria-hidden="true"></span>
        <Icon v-else name="connect" :size="17" />
        Подключиться
      </button>
      <span class="field__hint">Для нового хоста потребуется подтвердить код безопасности.</span>
    </div>
  </form>
</template>

<style scoped lang="scss">
.manual {
  display: flex;
  flex-direction: column;
  gap: 13px;
}

.manual-grid {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 116px;
  gap: 12px;
}

.manual__actions {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 10px 14px;
}

.manual__actions .field__hint {
  flex: 1 1 220px;
  max-width: 44ch;
}

@media (max-width: 760px) {
  .manual-grid {
    grid-template-columns: 1fr;
  }
}
</style>
