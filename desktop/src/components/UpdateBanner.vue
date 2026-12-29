<script setup lang="ts">
import { computed } from 'vue';
import Icon from './Icon.vue';
import { dismissUpdateBanner, installUpdate } from '@/updateActions';
import { updateErrorText } from '@/updateErrors';
import { isUpdateBannerVisible, updateProgressPercent, updateState } from '@/updateStore';

const visible = computed(() => isUpdateBannerVisible(updateState));
const installing = computed(() => updateState.phase === 'installing');
const checking = computed(() => updateState.phase === 'checking');
const busy = computed(() => installing.value || checking.value);
const version = computed(() => updateState.latestVersion ?? '');
const percent = computed(() => updateProgressPercent(updateState.progress));
const installError = computed(() => updateState.phase === 'error' && updateState.errorContext === 'install');
const installErrorText = computed(() => updateErrorText(updateState.error, 'install'));

const primaryLabel = computed(() => {
  if (installing.value) return 'Загрузка…';
  if (installError.value) return 'Повторить';
  return 'Обновить';
});

const statusText = computed(() => {
  if (installing.value) return 'Загрузка обновления…';
  if (!visible.value) return '';
  if (installError.value) return installErrorText.value;
  if (updateState.latestVersion === null) return '';
  return `Доступно обновление Strandis ${updateState.latestVersion}.`;
});

async function install(): Promise<void> {
  if (busy.value) return;
  await installUpdate();
}

function later(): void {
  if (installing.value) return;
  dismissUpdateBanner();
}
</script>

<template>
  <span class="sr-only" role="status" aria-live="polite">{{ statusText }}</span>
  <div
    v-if="visible"
    class="update-banner"
    :class="{ 'update-banner--error': installError }"
    role="region"
    aria-label="Обновление Strandis"
  >
    <span class="update-banner__icon" aria-hidden="true">
      <Icon :name="installError ? 'alert' : 'refresh'" :size="17" />
    </span>
    <div class="update-banner__body">
      <p v-if="installError" class="update-banner__error">{{ installErrorText }}</p>
      <template v-else>
        <p class="update-banner__title">
          {{ installing ? 'Загрузка обновления…' : `Доступно обновление Strandis ${version}` }}
        </p>
        <div v-if="installing" class="update-banner__progress">
          <div
            class="update-banner__track"
            role="progressbar"
            aria-label="Загрузка обновления"
            aria-valuemin="0"
            aria-valuemax="100"
            :aria-valuenow="percent === null ? undefined : percent"
            :aria-valuetext="percent === null ? 'Загрузка…' : `${percent}%`"
          >
            <span
              class="update-banner__bar"
              :class="{ 'update-banner__bar--indeterminate': percent === null }"
              :style="percent === null ? undefined : { width: `${percent}%` }"
            ></span>
          </div>
          <span v-if="percent !== null" class="update-banner__percent mono">{{ percent }}%</span>
        </div>
      </template>
    </div>
    <div class="update-banner__actions">
      <button type="button" class="btn btn--primary btn--sm" :disabled="busy" @click="install">
        <span v-if="installing" class="spin" aria-hidden="true"></span>
        <Icon v-else name="refresh" :size="14" />
        {{ primaryLabel }}
      </button>
      <button type="button" class="btn btn--ghost btn--sm" :disabled="installing" @click="later">Позже</button>
    </div>
  </div>
</template>

<style scoped lang="scss">
.update-banner {
  flex: none;
  display: flex;
  align-items: center;
  gap: 12px;
  margin: 14px 32px 0;
  padding: 10px 14px;
  border: 1px solid var(--accent-line);
  border-radius: var(--radius);
  background: var(--accent-soft);
  color: var(--text);
}

.update-banner--error {
  border-color: var(--danger-line);
  background: rgba(53, 18, 24, 0.72);
}

.update-banner--error .update-banner__icon {
  color: var(--danger);
}

.update-banner__icon {
  flex: none;
  display: inline-flex;
  color: var(--accent-strong);
}

.update-banner__error {
  color: #ffc4c6;
  font-size: 12.5px;
  font-weight: 600;
  line-height: 1.5;
  overflow-wrap: anywhere;
}

.update-banner__body {
  flex: 1 1 auto;
  min-width: 0;
}

.update-banner__title {
  font-size: 13px;
  font-weight: 650;
  color: var(--text);
  overflow-wrap: anywhere;
}

.update-banner__progress {
  display: flex;
  align-items: center;
  gap: 10px;
  margin-top: 6px;
}

.update-banner__track {
  position: relative;
  flex: 1 1 auto;
  min-width: 80px;
  height: 6px;
  overflow: hidden;
  border-radius: var(--radius-pill);
  background: var(--surface-3);
}

.update-banner__bar {
  display: block;
  height: 100%;
  border-radius: inherit;
  background: var(--accent);
  transition: width 180ms ease;
}

.update-banner__bar--indeterminate {
  width: 35%;
  animation: update-slide 1.1s ease-in-out infinite;
}

.update-banner__percent {
  flex: none;
  min-width: 38px;
  text-align: right;
  color: var(--text-soft);
  font-size: 11.5px;
}

.update-banner__actions {
  flex: none;
  display: flex;
  align-items: center;
  gap: 6px;
}

@keyframes update-slide {
  0% {
    transform: translateX(-110%);
  }
  100% {
    transform: translateX(320%);
  }
}

@media (max-width: 760px) {
  .update-banner {
    flex-wrap: wrap;
    margin: 12px 16px 0;
  }

  .update-banner__actions {
    margin-left: auto;
  }
}
</style>
