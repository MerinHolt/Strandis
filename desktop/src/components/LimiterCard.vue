<script setup lang="ts">
import { computed, ref } from 'vue';
import Icon from './Icon.vue';
import { resetHostLimiter } from '@/actions';
import { retrySeconds } from '@/format';
import { pushToast, state } from '@/store';

const busy = ref(false);

const limiter = computed(() => state.host?.limiter ?? null);
const retry = computed(() => retrySeconds(limiter.value?.retryAfterMs));
const isLocked = computed(() => limiter.value?.locked === true);
const missingText = computed(() => {
  if (state.coreError !== null) return 'Нет данных о лимитере: локальное ядро недоступно.';
  if (state.host?.running !== true) return 'Лимитер станет доступен после запуска хоста.';
  return 'Состояние лимитера пока не получено.';
});

async function reset(): Promise<void> {
  if (busy.value) return;
  busy.value = true;
  const result = await resetHostLimiter();
  busy.value = false;
  if (result.ok) {
    pushToast('success', 'Лимитер попыток входа сброшен.');
  } else {
    pushToast('error', `Не удалось сбросить лимитер: ${result.error.message}`);
  }
}
</script>

<template>
  <section class="card limiter" aria-labelledby="limiter-title">
    <div class="card__head">
      <div>
        <p class="eyebrow eyebrow--muted">Безопасность входа</p>
        <h2 id="limiter-title" class="card__title">Лимитер попыток</h2>
        <p class="card__sub">Ограничивает перебор пароля при входящих подключениях.</p>
      </div>
      <span v-if="limiter" class="badge" :class="isLocked ? 'badge--danger' : 'badge--success'">
        {{ isLocked ? 'Заблокирован' : 'Активен' }}
      </span>
      <span v-else class="badge">Нет данных</span>
    </div>

    <div v-if="limiter" class="limiter__stats">
      <div class="stat">
        <span class="stat__label">Неудачных попыток</span>
        <span class="stat__value mono">{{ limiter.failures }}</span>
      </div>
      <div class="stat">
        <span class="stat__label">Состояние</span>
        <span class="stat__value stat__value--text">
          {{ isLocked ? `Пауза ${retry} с` : 'Вход разрешён' }}
        </span>
      </div>
    </div>
    <p v-else class="muted small">{{ missingText }}</p>

    <p v-if="isLocked && retry > 0" class="limiter__wait">
      Новые попытки входа будут отклоняться ещё <strong class="mono">{{ retry }}</strong> с.
    </p>

    <div v-if="limiter?.persistentError" class="note note--warn" role="alert">
      <Icon class="note__icon" name="alert" :size="16" />
      <div>
        <strong>Файл лимитера повреждён.</strong>
        Вход по паролю заблокирован до сброса счётчика. Сбросьте лимитер, чтобы снова разрешить подключения.
        <div class="limiter__detail mono">{{ limiter.persistentError }}</div>
      </div>
    </div>

    <div class="limiter__actions">
      <button type="button" class="btn" :disabled="busy || !limiter" @click="reset">
        <span v-if="busy" class="spin" aria-hidden="true"></span>
        <Icon v-else name="refresh" :size="15" />
        Сбросить лимитер
      </button>
    </div>
  </section>
</template>

<style scoped lang="scss">
.limiter {
  display: flex;
  flex-direction: column;
  gap: 14px;
}

.limiter .card__head {
  margin-bottom: 0;
}

.limiter__stats {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 10px;
}

.stat {
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 11px 13px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--bg-elevated);
}

.stat__label {
  color: var(--text-faint);
  font-size: 11px;
  font-weight: 600;
  letter-spacing: 0.04em;
}

.stat__value {
  color: var(--text);
  font-size: 22px;
  font-weight: 650;
  line-height: 1.2;
}

.stat__value--text {
  font-family: var(--font-sans);
  font-size: 14px;
  font-weight: 600;
  line-height: 1.95;
}

.limiter__wait {
  color: #f4d6a4;
  font-size: 12.5px;
}

.limiter__detail {
  margin-top: 5px;
  color: #d9b98c;
  font-size: 11.5px;
  overflow-wrap: anywhere;
}

.limiter__actions {
  display: flex;
  justify-content: flex-start;
}
</style>
