// User-facing Russian labels for domain enums. Keep UI strings out of logic modules.

import type { AuthMode, ClientPhase, HistoryEntry, PasswordMode } from './api';

export function authModeLabel(authMode: AuthMode, passwordMode?: PasswordMode): string {
  if (authMode === 'approval') return 'Подтверждение на хосте';
  if (passwordMode === 'permanent') return 'Постоянный пароль';
  if (passwordMode === 'session') return 'Сессионный пароль';
  return 'Пароль';
}

export function passwordModeLabel(mode: PasswordMode): string {
  switch (mode) {
    case 'session':
      return 'Сессионный пароль';
    case 'permanent':
      return 'Постоянный пароль';
    case 'approval':
      return 'Подтверждение на хосте';
  }
}

export function historyDirectionLabel(direction: HistoryEntry['direction']): string {
  return direction === 'hosted' ? 'Хост' : 'Клиент';
}

export function historyResultLabel(result: HistoryEntry['result']): string {
  switch (result) {
    case 'connected':
      return 'Подключено';
    case 'authFailed':
      return 'Ошибка входа';
    case 'disconnected':
      return 'Отключено';
    case 'error':
      return 'Ошибка';
  }
}

export function clientPhaseLabel(phase: ClientPhase): string {
  switch (phase) {
    case 'disconnected':
      return 'Нет подключения';
    case 'connecting':
      return 'Подключение…';
    case 'awaitingTrust':
      return 'Подтверждение отпечатка';
    case 'awaitingPassword':
      return 'Ожидание пароля';
    case 'authenticating':
      return 'Проверка пароля…';
    case 'awaitingApproval':
      return 'Ожидание подтверждения';
    case 'active':
      return 'Сеанс активен';
    case 'error':
      return 'Ошибка подключения';
  }
}
