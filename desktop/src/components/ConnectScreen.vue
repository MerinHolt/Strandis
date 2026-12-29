<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue';
import Icon from './Icon.vue';
import StatusPill from './StatusPill.vue';
import ConnectHero from './ConnectHero.vue';
import InviteInput from './InviteInput.vue';
import ManualConnectForm from './ManualConnectForm.vue';
import SavedHostsList from './SavedHostsList.vue';
import TrustPanel from './TrustPanel.vue';
import PasswordPanel from './PasswordPanel.vue';
import ApprovalPanel from './ApprovalPanel.vue';
import ClientErrorPanel from './ClientErrorPanel.vue';
import { cancelConnect, connectClient } from '@/actions';
import { presentClientError } from '@/clientErrors';
import { clientPhaseLabel } from '@/labels';
import { formatHostPort, isTrustedSavedHost } from '@/format';
import type { ParsedInvite } from '@/invite';
import type { SavedHost } from '@/api';
import { pushToast, state } from '@/store';

type ConnectMode = 'invite' | 'manual';

interface ManualTarget {
  host: string;
  port: number;
  label: string;
}

const cancelBusy = ref(false);
const connecting = ref(false);
const mode = ref<ConnectMode>('invite');
const inviteTab = ref<HTMLButtonElement | null>(null);
const manualTab = ref<HTMLButtonElement | null>(null);
const mainRef = ref<HTMLElement | null>(null);

const phase = computed(() => state.client?.phase ?? 'disconnected');
const client = computed(() => state.client);
const isActive = computed(() => phase.value === 'active');
const hasSavedHosts = computed(() => state.savedHosts.length > 0);
const destination = computed(() =>
  formatHostPort(state.client?.host ?? state.connectAttempt?.host, state.client?.port ?? state.connectAttempt?.port),
);
const errorSavedHostId = computed(() => state.client?.savedHostId ?? state.connectAttempt?.savedHostId ?? null);
const highlightId = computed(() => (phase.value === 'error' ? errorSavedHostId.value : null));
const hasPendingAttention = computed(
  () => phase.value !== 'disconnected' && phase.value !== 'active' && phase.value !== 'error',
);
const heroPill = computed(() => {
  if (isActive.value) return { tone: 'success' as const, label: 'Сеанс активен' };
  if (phase.value === 'error') return { tone: 'danger' as const, label: clientPhaseLabel('error') };
  if (phase.value !== 'disconnected') return { tone: 'warn' as const, label: clientPhaseLabel(phase.value) };
  return { tone: 'neutral' as const, label: clientPhaseLabel('disconnected') };
});
const phaseAnnouncement = computed(() => {
  switch (phase.value) {
    case 'connecting':
      return 'Подключение…';
    case 'authenticating':
      return 'Проверка пароля…';
    case 'awaitingTrust':
      return 'Подтвердите код безопасности';
    case 'awaitingPassword':
      return 'Введите пароль';
    case 'awaitingApproval':
      return 'Ожидает подтверждения на хосте';
    case 'error':
      return presentClientError(state.client?.error ?? { code: 'unknown', message: '' }).title;
    case 'active':
      return 'Сеанс активен';
    default:
      return '';
  }
});

function focusPhaseHeading(): void {
  const root = mainRef.value;
  if (!root) return;
  const heading =
    root.querySelector<HTMLElement>('[data-phase-heading]') ?? root.querySelector<HTMLElement>('#new-connect-title');
  heading?.focus();
}

// Move focus to the new panel heading after phase transitions (skip initial mount).
watch(phase, async (next, previous) => {
  if (next === previous || next === 'active') return;
  await nextTick();
  focusPhaseHeading();
});

function findSaved(host: string, port: number): { trusted: SavedHost | null; any: SavedHost | null } {
  const matching = state.savedHosts.filter(
    (saved) => saved.host.toLowerCase() === host.toLowerCase() && saved.port === port,
  );
  return { trusted: matching.find(isTrustedSavedHost) ?? null, any: matching[0] ?? null };
}

function selectMode(next: ConnectMode): void {
  mode.value = next;
}

function onTabKey(event: KeyboardEvent, current: ConnectMode): void {
  if (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight' && event.key !== 'Home' && event.key !== 'End') {
    return;
  }
  event.preventDefault();
  let next: ConnectMode = current === 'invite' ? 'manual' : 'invite';
  if (event.key === 'Home') next = 'invite';
  else if (event.key === 'End') next = 'manual';
  mode.value = next;
  (next === 'invite' ? inviteTab.value : manualTab.value)?.focus();
}

async function connectByInvite(invite: ParsedInvite): Promise<void> {
  if (connecting.value) return;
  const match = findSaved(invite.host, invite.port);
  connecting.value = true;
  await connectClient({
    host: invite.host,
    port: invite.port,
    pin: invite.fp,
    savedHostId: match.trusted?.id ?? match.any?.id ?? null,
    label: match.trusted?.label ?? match.any?.label ?? null,
  });
  connecting.value = false;
}

async function connectManual(target: ManualTarget): Promise<void> {
  if (connecting.value) return;
  const match = findSaved(target.host, target.port);
  const chosen = match.trusted ?? match.any;
  connecting.value = true;
  await connectClient({
    host: target.host,
    port: target.port,
    pin: match.trusted ? match.trusted.pin : null,
    savedHostId: chosen?.id ?? null,
    label: target.label.length > 0 ? target.label : chosen?.label ?? null,
  });
  connecting.value = false;
}

function go(tab: 'session' | 'settings'): void {
  state.activeTab = tab;
}

async function cancelFlow(): Promise<void> {
  if (cancelBusy.value) return;
  cancelBusy.value = true;
  const result = await cancelConnect();
  cancelBusy.value = false;
  if (!result.ok) pushToast('error', `Не удалось отменить подключение: ${result.error.message}`);
}
</script>

<template>
  <section class="screen connect">
    <header class="page-head">
      <div class="page-head__title">
        <p class="eyebrow">Удалённый доступ</p>
        <h1>Подключение</h1>
        <p>Подключитесь к другому компьютеру Strandis в локальной сети.</p>
      </div>
      <StatusPill :tone="heroPill.tone" :pulse="isActive || hasPendingAttention">{{ heroPill.label }}</StatusPill>
    </header>

    <p class="sr-only" role="status" aria-live="polite">{{ phaseAnnouncement }}</p>

    <ConnectHero />

    <div
      v-if="!isActive"
      class="connect__grid"
      :class="{ 'connect__grid--solo': !hasSavedHosts }"
    >
      <div ref="mainRef" class="connect__main stack stack--lg">
        <template v-if="client && phase !== 'disconnected'">
          <TrustPanel v-if="phase === 'awaitingTrust'" :client="client" />
          <PasswordPanel v-else-if="phase === 'awaitingPassword'" :client="client" />
          <ApprovalPanel v-else-if="phase === 'awaitingApproval'" :client="client" />
          <ClientErrorPanel v-else-if="phase === 'error'" :client="client" />
          <section v-else-if="phase === 'connecting' || phase === 'authenticating'" class="card progress">
            <span class="spinner-lg" aria-hidden="true"></span>
            <div class="grow">
              <p class="eyebrow">{{ phase === 'connecting' ? 'Соединение' : 'Аутентификация' }}</p>
              <h2 id="progress-title" class="progress__title" tabindex="-1" data-phase-heading>
                {{ phase === 'connecting' ? 'Устанавливаем защищённое соединение…' : 'Проверяем пароль на хосте…' }}
              </h2>
              <p class="progress__text">Хост: <span class="mono">{{ destination }}</span></p>
            </div>
            <button type="button" class="btn" :disabled="cancelBusy" @click="cancelFlow">Отмена</button>
          </section>
        </template>

        <section v-show="phase === 'disconnected'" class="card new-connect" aria-labelledby="new-connect-title">
          <div class="card__head new-connect__head">
            <div>
              <p class="eyebrow eyebrow--muted">Новое подключение</p>
              <h2 id="new-connect-title" class="card__title" tabindex="-1" data-phase-heading>Способ подключения</h2>
            </div>
          </div>

          <div class="seg" role="tablist" aria-label="Выбор способа подключения">
            <button
              id="connect-tab-invite"
              ref="inviteTab"
              type="button"
              role="tab"
              class="seg__tab"
              :class="{ 'seg__tab--active': mode === 'invite' }"
              :aria-selected="mode === 'invite'"
              :tabindex="mode === 'invite' ? 0 : -1"
              aria-controls="connect-panel"
              @click="selectMode('invite')"
              @keydown="onTabKey($event, 'invite')"
            >
              По приглашению
            </button>
            <button
              id="connect-tab-manual"
              ref="manualTab"
              type="button"
              role="tab"
              class="seg__tab"
              :class="{ 'seg__tab--active': mode === 'manual' }"
              :aria-selected="mode === 'manual'"
              :tabindex="mode === 'manual' ? 0 : -1"
              aria-controls="connect-panel"
              @click="selectMode('manual')"
              @keydown="onTabKey($event, 'manual')"
            >
              Вручную
            </button>
          </div>

          <div
            id="connect-panel"
            class="connect__panel"
            role="tabpanel"
            :aria-labelledby="mode === 'invite' ? 'connect-tab-invite' : 'connect-tab-manual'"
          >
            <InviteInput v-show="mode === 'invite'" :busy="connecting" @connect="connectByInvite" />
            <ManualConnectForm v-show="mode === 'manual'" :busy="connecting" @connect="connectManual" />
          </div>
        </section>

        <p v-if="phase === 'disconnected' && !hasSavedHosts" class="card card--tight connect__saved-empty">
          <Icon name="info" :size="15" aria-hidden="true" />
          <span>Сохраните отпечаток хоста при первом подключении — он появится в списке сохранённых.</span>
        </p>
      </div>

      <aside v-if="hasSavedHosts" class="connect__side" aria-label="Сохранённые хосты">
        <section class="card card--tight" aria-labelledby="saved-title">
          <div class="card__head connect__saved-head">
            <h2 id="saved-title" class="card__title">Сохранённые хосты</h2>
            <span class="badge">{{ state.savedHosts.length }}</span>
          </div>
          <SavedHostsList :highlight-id="highlightId" />
          <div class="connect__side-foot">
            <button type="button" class="btn btn--ghost btn--sm" @click="go('settings')">
              <Icon name="settings" :size="14" />
              Настроить
            </button>
          </div>
        </section>
      </aside>
    </div>
  </section>
</template>

<style scoped lang="scss">
.connect__grid {
  display: grid;
  grid-template-columns: minmax(0, 1.35fr) minmax(280px, 0.65fr);
  align-items: start;
  gap: 20px;
}

.connect__grid--solo {
  grid-template-columns: minmax(0, 1fr);
}

.connect__main,
.connect__side {
  min-width: 0;
}

.new-connect {
  display: flex;
  flex-direction: column;
  gap: 16px;
}

.new-connect__head {
  margin-bottom: 0;
}

.seg {
  display: inline-flex;
  align-self: flex-start;
  gap: 4px;
  padding: 4px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--bg-elevated);
}

.seg__tab {
  min-height: 36px;
  padding: 7px 16px;
  border: 1px solid transparent;
  border-radius: 7px;
  background: transparent;
  color: var(--text-muted);
  font-size: 13px;
  font-weight: 600;
  transition:
    background var(--transition),
    border-color var(--transition),
    color var(--transition);
}

.seg__tab:hover {
  color: var(--text);
}

.seg__tab--active {
  background: var(--surface-3);
  border-color: var(--accent);
  color: var(--text);
  box-shadow: inset 0 -2px 0 var(--accent);
}

.connect__panel {
  min-width: 0;
}

.connect__side .card__head {
  margin-bottom: 12px;
}

.connect__saved-head {
  align-items: center;
}

.connect__side-foot {
  display: flex;
  justify-content: flex-start;
  margin-top: 10px;
  padding-top: 8px;
  border-top: 1px solid var(--border);
}

.connect__saved-empty {
  display: flex;
  align-items: center;
  gap: 8px;
  margin: 0;
  color: var(--text-muted);
  font-size: 12.5px;
}

.progress {
  display: flex;
  align-items: center;
  gap: 14px;
  flex-wrap: wrap;
}

.spinner-lg {
  width: 28px;
  height: 28px;
  flex: none;
  border: 3px solid rgba(148, 180, 214, 0.2);
  border-top-color: var(--accent);
  border-radius: 50%;
  animation: spin 800ms linear infinite;
}

.progress__title {
  margin-top: 2px;
  font-size: 17px;
  font-weight: 650;
}

.progress__text {
  margin-top: 3px;
  color: var(--text-muted);
  font-size: 12.5px;
  overflow-wrap: anywhere;
}

@media (max-width: 1180px) {
  .connect__grid {
    grid-template-columns: 1fr;
  }
}
</style>
