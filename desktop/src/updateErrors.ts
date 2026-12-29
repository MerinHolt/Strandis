// Russian user-facing copy for desktop update errors.

import type { StrandisError } from './api';
import type { UpdateErrorContext } from './updateStore';

export const UPDATE_CHECK_ERROR =
  'Не удалось проверить обновления. Проверьте подключение к интернету и повторите попытку.';
export const UPDATE_INSTALL_ERROR =
  'Не удалось установить обновление. Повторите попытку или скачайте новую версию с GitHub.';
export const UPDATE_BUSY_ERROR = 'Другая операция обновления уже выполняется. Подождите и повторите.';
export const UPDATE_NOT_AVAILABLE_ERROR = 'Обновление уже не актуально. Проверьте обновления снова.';

export function updateErrorText(error: StrandisError | null, context: UpdateErrorContext): string {
  const code = error?.code ?? '';
  if (code === 'updateBusy') return UPDATE_BUSY_ERROR;
  if (code === 'updateNotAvailable') return UPDATE_NOT_AVAILABLE_ERROR;
  if (code === 'updateInstallFailed') return UPDATE_INSTALL_ERROR;
  if (code === 'updateCheckFailed') return UPDATE_CHECK_ERROR;
  return context === 'install' ? UPDATE_INSTALL_ERROR : UPDATE_CHECK_ERROR;
}

/** Raw backend messages are never surfaced in the Russian UI. */
export function updateErrorDetail(_error: StrandisError | null): string | null {
  return null;
}
