<script setup lang="ts">
import { computed, ref, useId } from 'vue';
import Icon from './Icon.vue';
import SafetyCode from './SafetyCode.vue';
import { inviteHint, parseInvite, type ParsedInvite } from '@/invite';
import { formatHostPort, safetyCodeFromPin } from '@/format';

const props = withDefaults(
  defineProps<{
    busy?: boolean;
  }>(),
  { busy: false },
);

const emit = defineEmits<{
  connect: [invite: ParsedInvite];
}>();

const raw = ref('');
const attempted = ref(false);
const inputId = useId();
const hintId = useId();
const errorId = useId();

const trimmed = computed(() => raw.value.trim());
const parsed = computed(() => (trimmed.value.length === 0 ? null : parseInvite(trimmed.value)));
const validInvite = computed<ParsedInvite | null>(() => (parsed.value?.ok ? parsed.value.value : null));
const rejectHint = computed(() => (parsed.value && !parsed.value.ok ? inviteHint(parsed.value.reason) : ''));
const safetyCode = computed(() => (validInvite.value ? safetyCodeFromPin(validInvite.value.fp) : null));
// Only reveal validation errors after a submit attempt or blur, not on every keystroke.
const hasError = computed(() => attempted.value && parsed.value !== null && !parsed.value.ok);

function onBlur(): void {
  if (trimmed.value.length > 0) attempted.value = true;
}

function submit(): void {
  attempted.value = true;
  if (props.busy || !validInvite.value) return;
  emit('connect', validInvite.value);
}
</script>

<template>
  <form class="invite" novalidate @submit.prevent="submit">
    <div class="field">
      <label class="field__label" :for="inputId">Приглашение с компьютера-хоста</label>
      <input
        :id="inputId"
        v-model="raw"
        class="input input--mono"
        type="text"
        placeholder="strandis://192.168.1.20:7443?fp=…"
        autocomplete="off"
        autocapitalize="off"
        autocorrect="off"
        spellcheck="false"
        :disabled="busy"
        :aria-invalid="hasError || undefined"
        :aria-describedby="hasError ? `${errorId} ${hintId}` : hintId"
        @blur="onBlur"
      />
      <p :id="hintId" class="field__hint">
        Вставьте ссылку целиком: адрес, порт и отпечаток хоста. Пароль в приглашении не передаётся.
      </p>
    </div>

    <p v-if="hasError" :id="errorId" class="inline-error invite__error" role="alert">
      <Icon name="alert" :size="14" />
      <span>{{ rejectHint }}</span>
    </p>

    <div v-if="validInvite" class="invite__preview">
      <div class="invite__item">
        <span class="invite__label">Адрес</span>
        <span class="mono invite__value">{{ formatHostPort(validInvite.host, validInvite.port) }}</span>
      </div>
      <div class="invite__item invite__item--code">
        <span class="invite__label">Код безопасности из отпечатка</span>
        <SafetyCode :code="safetyCode" size="md" tone="accent" />
      </div>
    </div>

    <div class="invite__actions">
      <button type="submit" class="btn btn--primary btn--lg" :disabled="busy || !validInvite">
        <span v-if="busy" class="spin" aria-hidden="true"></span>
        <Icon v-else name="connect" :size="17" />
        Подключиться
      </button>
    </div>
  </form>
</template>

<style scoped lang="scss">
.invite {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.invite__error {
  display: flex;
  align-items: flex-start;
  gap: 6px;
}

.invite__error :deep(svg) {
  flex: none;
  margin-top: 1px;
}

.invite__preview {
  display: flex;
  align-items: center;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: 10px 22px;
  padding: 11px 13px;
  border: 1px solid var(--accent-line);
  border-radius: 10px;
  background: var(--accent-soft);
}

.invite__item {
  display: flex;
  flex-direction: column;
  gap: 3px;
  min-width: 0;
}

.invite__label {
  color: var(--text-faint);
  font-size: 10.5px;
  font-weight: 650;
  letter-spacing: 0.1em;
  text-transform: uppercase;
}

.invite__value {
  color: var(--text);
  font-size: 14px;
  font-weight: 650;
  overflow-wrap: anywhere;
}

.invite__actions {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}
</style>
