<script setup lang="ts">
import { onMounted, ref } from 'vue';
import Icon from './Icon.vue';
import { refreshNetworkDiagnostics } from '@/actions';
import { state } from '@/store';

const loading = ref(false);
const errorDetail = ref<string | null>(null);

async function load(): Promise<void> {
  if (loading.value) return;
  loading.value = true;
  errorDetail.value = null;
  const result = await refreshNetworkDiagnostics();
  if (!result.ok) errorDetail.value = result.error.message;
  loading.value = false;
}

onMounted(() => {
  // Bootstrap already loads diagnostics; fetch only when no snapshot is available yet.
  if (state.network === null) void load();
});
</script>

<template>
  <section class="card network" aria-labelledby="network-title">
    <div class="card__head">
      <div>
        <p class="eyebrow eyebrow--muted">Сеть</p>
        <h2 id="network-title" class="card__title">Диагностика сети</h2>
        <p class="card__sub">Активные адаптеры и маршрут по умолчанию. Данные обновляются по запросу.</p>
      </div>
      <button type="button" class="btn btn--sm" :disabled="loading" @click="load">
        <span v-if="loading" class="spin" aria-hidden="true"></span>
        <Icon v-else name="refresh" :size="14" />
        Обновить
      </button>
    </div>

    <div v-if="errorDetail" class="note note--danger" role="alert">
      <Icon class="note__icon" name="alert" :size="16" />
      <span>Не удалось получить диагностику сети: <code class="mono">{{ errorDetail }}</code></span>
    </div>

    <template v-else-if="state.network">
      <div v-if="state.network.defaultRouteIsTun || state.network.warning" class="note note--warn net-warn" role="status">
        <Icon class="note__icon" name="alert" :size="16" />
        <div class="stack stack--sm">
          <span v-if="state.network.defaultRouteIsTun">
            Маршрут по умолчанию проходит через TUN-адаптер (VPN). Прямое подключение по локальной сети может
            не работать, пока трафик Strandis идёт через туннель.
          </span>
          <span v-if="state.network.warning">{{ state.network.warning }}</span>
        </div>
      </div>

      <div v-if="state.network.adapters.length === 0" class="net-empty">
        Активные сетевые адаптеры не найдены. Проверьте подключение к локальной сети.
      </div>
      <ul v-else class="adapters">
        <li v-for="adapter in state.network.adapters" :key="adapter.name" class="adapter">
          <div class="adapter__top">
            <div class="adapter__name">
              <span class="mono adapter__id">{{ adapter.name }}</span>
              <span class="adapter__desc">{{ adapter.description || 'Без описания' }}</span>
            </div>
            <div class="adapter__badges">
              <span class="badge" :class="adapter.isUp ? 'badge--success' : ''">
                {{ adapter.isUp ? 'Подключён' : 'Отключён' }}
              </span>
              <span v-if="adapter.isTunLike" class="badge badge--warn">TUN / VPN</span>
            </div>
          </div>
          <dl class="adapter__facts">
            <div class="adapter__fact">
              <dt>IPv4</dt>
              <dd>
                <template v-if="adapter.ipv4.length > 0">
                  <span v-for="address in adapter.ipv4" :key="address" class="chip mono">{{ address }}</span>
                </template>
                <span v-else class="faint">нет адресов</span>
              </dd>
            </div>
            <div class="adapter__fact">
              <dt>Шлюзы</dt>
              <dd>
                <template v-if="adapter.gateways.length > 0">
                  <span v-for="gateway in adapter.gateways" :key="gateway" class="chip mono">{{ gateway }}</span>
                </template>
                <span v-else class="faint">нет шлюзов</span>
              </dd>
            </div>
          </dl>
        </li>
      </ul>
    </template>

    <div v-else class="net-empty">
      {{ loading ? 'Загрузка диагностики сети…' : 'Диагностика сети пока не загружена.' }}
    </div>

    <div class="note net-help">
      <Icon class="note__icon" name="info" :size="16" />
      <p>
        Если включён VPN/TUN, разрешите Strandis обмен по локальной сети: исключите Strandis.exe из VPN-туннеля или
        добавьте локальную подсеть в обход VPN в настройках вашего VPN-клиента.
      </p>
    </div>
  </section>
</template>

<style scoped lang="scss">
.network {
  display: flex;
  flex-direction: column;
  gap: 14px;
}

.network .card__head {
  margin-bottom: 0;
}

.net-warn {
  margin: 0;
}

.net-empty {
  padding: 16px;
  border: 1px dashed var(--border-strong);
  border-radius: 10px;
  color: var(--text-muted);
  font-size: 12.5px;
  text-align: center;
}

.adapters {
  display: flex;
  flex-direction: column;
  gap: 8px;
  margin: 0;
  padding: 0;
  list-style: none;
}

.adapter {
  padding: 12px 14px;
  border: 1px solid var(--border);
  border-radius: 11px;
  background: var(--bg-elevated);
}

.adapter__top {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 10px;
  flex-wrap: wrap;
}

.adapter__name {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}

.adapter__id {
  color: var(--text);
  font-size: 12.5px;
  font-weight: 600;
  overflow-wrap: anywhere;
}

.adapter__desc {
  color: var(--text-muted);
  font-size: 12px;
  overflow-wrap: anywhere;
}

.adapter__badges {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}

.adapter__facts {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 10px 18px;
  margin: 10px 0 0;
}

.adapter__fact {
  min-width: 0;
}

.adapter__fact dt {
  margin-bottom: 4px;
  color: var(--text-faint);
  font-size: 10.5px;
  font-weight: 650;
  letter-spacing: 0.1em;
  text-transform: uppercase;
}

.adapter__fact dd {
  display: flex;
  flex-wrap: wrap;
  gap: 5px;
  margin: 0;
  font-size: 12px;
}

.chip {
  padding: 2px 7px;
  border: 1px solid var(--border);
  border-radius: 6px;
  background: var(--surface-2);
  color: var(--text-soft);
  font-size: 11.5px;
}

.net-help {
  margin-top: 2px;
}

.net-help p {
  margin: 0;
}

@media (max-width: 700px) {
  .adapter__facts {
    grid-template-columns: 1fr;
  }
}
</style>
