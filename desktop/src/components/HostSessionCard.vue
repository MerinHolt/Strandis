<script setup lang="ts">
import { computed, ref } from 'vue';
import Icon from './Icon.vue';
import ToggleSwitch from './ToggleSwitch.vue';
import { approveHostRequest, setHostControl } from '@/actions';
import { pushToast, state } from '@/store';

const host = computed(() => state.host);
const running = computed(() => state.host?.running === true);
const controllerActive = computed(() => state.host?.controllerName != null);
const pending = computed(() => state.host?.pendingApproval ?? null);
const paused = computed(() => state.host?.paused === true);

const controlBusy = ref(false);
const approveBusy = ref(false);

async function setControl(control: boolean): Promise<void> {
  if (controlBusy.value) return;
  controlBusy.value = true;
  const result = await setHostControl(control);
  controlBusy.value = false;
  if (result.ok) {
    pushToast(
      'success',
      control
        ? 'Управление для подключённого клиента разрешено.'
        : 'Доступ к управлению отключён — клиент работает в режиме просмотра.',
    );
  } else {
    pushToast('error', `Не удалось изменить разрешение: ${result.error.message}`);
  }
}

async function decide(requestId: string, allow: boolean): Promise<void> {
  if (approveBusy.value) return;
  approveBusy.value = true;
  const result = await approveHostRequest(requestId, allow);
  approveBusy.value = false;
  if (result.ok) {
    pushToast('success', allow ? 'Подключение разрешено.' : 'Подключение отклонено.');
  } else {
    pushToast('error', `Не удалось обработать запрос: ${result.error.message}`);
  }
}
</script>

<template>
  <section v-if="running && host" class="card session-host" aria-labelledby="host-session-title">
    <div class="card__head">
      <div>
        <p class="eyebrow">Входящий сеанс</p>
        <h2 id="host-session-title" class="card__title">
          {{ controllerActive ? 'Активный сеанс' : 'Ожидание подключения' }}
        </h2>
        <p class="card__sub">
          {{
            controllerActive
              ? 'Управление входящим подключением и запросы подтверждения.'
              : 'Хост запущен и ждёт подключения клиента.'
          }}
        </p>
      </div>
      <span class="badge" :class="controllerActive ? 'badge--accent' : 'badge--success'">
        {{ controllerActive ? 'Клиент подключён' : 'Ожидание клиента' }}
      </span>
    </div>

    <div v-if="controllerActive" class="session-host__controller">
      <div class="session-host__who">
        <span class="session-host__avatar" aria-hidden="true">
          <Icon name="computer" :size="18" />
        </span>
        <div class="grow">
          <p class="session-host__name">{{ host.controllerName }}</p>
          <p class="session-host__meta">
            <span class="mono">Сессия {{ host.sessionId ?? '—' }}</span>
            <span v-if="paused" class="badge badge--warn">Поток приостановлен</span>
            <span v-else class="badge badge--success">Поток активен</span>
          </p>
        </div>
      </div>

      <div class="session-host__control">
        <ToggleSwitch
          :model-value="host.control"
          :disabled="controlBusy"
          label="Разрешить управление"
          description="Если выключено, клиент видит экран, но не может управлять вводом."
          @update:model-value="setControl"
        />
      </div>
    </div>
    <p v-else class="note">Когда клиент подключится, здесь появятся сведения о сеансе и управление доступом.</p>

    <div v-if="pending" class="session-host__pending">
      <div class="grow" role="alert">
        <p class="eyebrow">Запрос на подключение</p>
        <p class="session-host__pending-name">{{ pending.clientName || 'Неизвестный клиент' }}</p>
        <p class="session-host__pending-addr mono">{{ pending.remoteAddress }}</p>
      </div>
      <div class="session-host__pending-actions">
        <button
          type="button"
          class="btn btn--primary"
          :disabled="approveBusy"
          @click="decide(pending.requestId, true)"
        >
          <span v-if="approveBusy" class="spin" aria-hidden="true"></span>
          <Icon v-else name="check" :size="16" />
          Разрешить
        </button>
        <button type="button" class="btn btn--danger" :disabled="approveBusy" @click="decide(pending.requestId, false)">
          <Icon name="close" :size="16" />
          Запретить
        </button>
      </div>
    </div>
  </section>
</template>

<style scoped lang="scss">
.session-host {
  display: flex;
  flex-direction: column;
  gap: 14px;
}

.session-host .card__head {
  margin-bottom: 0;
}

.session-host__controller {
  display: flex;
  flex-direction: column;
  gap: 14px;
  padding: 14px;
  border: 1px solid var(--border);
  border-radius: 12px;
  background: var(--bg-elevated);
}

.session-host__who {
  display: flex;
  align-items: flex-start;
  gap: 11px;
}

.session-host__avatar {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex: none;
  width: 38px;
  height: 38px;
  border: 1px solid var(--sky-line);
  border-radius: 10px;
  background: var(--sky-soft);
  color: var(--sky);
}

.session-host__name {
  color: var(--text);
  font-size: 15px;
  font-weight: 650;
  overflow-wrap: anywhere;
}

.session-host__meta {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px 10px;
  margin-top: 4px;
  color: var(--text-muted);
  font-size: 12px;
}

.session-host__control {
  padding-top: 13px;
  border-top: 1px solid var(--border);
}

.session-host__pending {
  display: flex;
  align-items: center;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: 12px 16px;
  padding: 13px 14px;
  border: 1px solid var(--warning-line);
  border-radius: 12px;
  background: var(--warning-soft);
}

.session-host__pending-name {
  margin-top: 3px;
  color: var(--text);
  font-size: 14.5px;
  font-weight: 650;
  overflow-wrap: anywhere;
}

.session-host__pending-addr {
  margin-top: 2px;
  color: var(--text-muted);
  font-size: 12px;
  overflow-wrap: anywhere;
}

.session-host__pending-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}
</style>
