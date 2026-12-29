// User-facing presentation for client connection errors (Russian UI strings).

import type { StrandisError } from './api';
import { retrySeconds } from './format';

export interface ClientErrorPresentation {
  title: string;
  description: string;
  hint: string | null;
  canRetry: boolean;
  isPinMismatch: boolean;
  isLocked: boolean;
  showDetail: boolean;
}

interface ErrorCopy {
  title: string;
  description: string;
  hint?: string;
}

const NETWORK_HINT =
  'Проверьте: хост запущен во вкладке «Этот компьютер»; оба устройства в одной локальной сети (Wi‑Fi или Ethernet); VPN выключен или Strandis добавлен в исключения на обоих устройствах; брандмауэр Windows разрешает Strandis.';

const ERROR_COPY: Record<string, ErrorCopy> = {
  locked: {
    title: 'Слишком много попыток входа',
    description: 'Хост временно блокирует новые попытки ввода пароля.',
  },
  invalidCredentials: {
    title: 'Неверный пароль',
    description: 'Хост отклонил пароль. Проверьте раскладку клавиатуры и попробуйте снова.',
  },
  approvalDenied: {
    title: 'Подключение отклонено',
    description: 'Оператор на компьютере-хосте отклонил запрос на подключение.',
  },
  busy: {
    title: 'Хост занят',
    description: 'На этом компьютере уже есть активный сеанс или другое подключение в процессе.',
  },
  unsupportedVersion: {
    title: 'Несовместимая версия',
    description: 'Версия протокола Strandis на хосте не поддерживается этим приложением.',
  },
  timeout: {
    title: 'Время ожидания истекло',
    description: 'Хост не ответил вовремя. Проверьте адрес, порт и подключение к локальной сети.',
    hint: 'Проверьте, что хост запущен во вкладке «Этот компьютер» и доступен по этому адресу в локальной сети.',
  },
  protocolError: {
    title: 'Ошибка протокола',
    description: 'Ответ хоста не соответствует протоколу Strandis v1. Соединение закрыто.',
  },
  internalError: {
    title: 'Внутренняя ошибка',
    description: 'Локальное ядро Strandis сообщило о внутренней ошибке. Попробуйте ещё раз.',
  },
  pinMismatch: {
    title: 'Отпечаток хоста не совпадает',
    description:
      'Отпечаток хоста отличается от сохранённого пина. Подключение заблокировано, чтобы защитить вас от подмены хоста.',
  },
  connectionRefused: {
    title: 'Хост недоступен',
    description: 'Не удалось подключиться. Убедитесь, что хост запущен, а адрес и порт указаны верно.',
    hint: NETWORK_HINT,
  },
  networkError: {
    title: 'Сетевая ошибка',
    description: 'Не удалось установить сетевое соединение. Проверьте, что компьютеры находятся в одной сети.',
    hint: NETWORK_HINT,
  },
  network: {
    title: 'Сетевая ошибка',
    description: 'Не удалось установить сетевое соединение. Проверьте, что компьютеры находятся в одной сети.',
    hint: NETWORK_HINT,
  },
  tlsError: {
    title: 'Ошибка защищённого соединения',
    description: 'Не удалось согласовать TLS-соединение с хостом. Повторите попытку или проверьте адрес хоста.',
    hint: 'Повторите попытку. Если ошибка повторяется, проверьте адрес и порт хоста.',
  },
  tls: {
    title: 'Ошибка защищённого соединения',
    description: 'Не удалось согласовать TLS-соединение с хостом. Повторите попытку или проверьте адрес хоста.',
    hint: 'Повторите попытку. Если ошибка повторяется, проверьте адрес и порт хоста.',
  },
  certificateError: {
    title: 'Ошибка сертификата хоста',
    description: 'Сертификат хоста не прошёл проверку. Подключение остановлено.',
    hint: 'Проверьте адрес хоста и повторите подключение.',
  },
  connectionReset: {
    title: 'Соединение разорвано',
    description: 'Хост внезапно закрыл соединение. Проверьте, что он всё ещё запущен, и повторите попытку.',
    hint: NETWORK_HINT,
  },
  dnsError: {
    title: 'Хост не найден',
    description: 'Не удалось определить адрес по имени. Проверьте имя хоста или используйте IP-адрес.',
    hint: 'Проверьте имя хоста или укажите IP-адрес хоста вручную.',
  },
};

const NETWORK_CODES = new Set(['connectionRefused', 'networkError', 'network', 'connectionReset', 'dnsError']);
const TLS_CODES = new Set(['tlsError', 'tls', 'certificateError']);

function normalizeCode(code: string): string {
  return code.trim();
}

export function presentClientError(error: StrandisError): ClientErrorPresentation {
  const code = normalizeCode(error.code);
  const known = ERROR_COPY[code];
  const isNetwork = NETWORK_CODES.has(code);
  const isTls = TLS_CODES.has(code);
  const isPinMismatch = code === 'pinMismatch';
  const isLocked = code === 'locked';
  const title = known?.title ?? (isNetwork ? 'Не удалось подключиться' : isTls ? 'Ошибка защищённого соединения' : 'Ошибка подключения');
  const description =
    known?.description ??
    'Не удалось завершить подключение. Проверьте адрес хоста, порт и состояние локальной сети.';
  let hint: string | null = known?.hint ?? null;
  if (isLocked) {
    const seconds = retrySeconds(error.retryAfterMs);
    hint = seconds > 0 ? `Повторите попытку через ${seconds} с.` : 'Повторите попытку немного позже.';
  }
  if (isPinMismatch) {
    hint =
      'Сбросьте доверие к сохранённому хосту и подтвердите новый код безопасности вручную. Автоматическое доверие новому отпечатку отключено.';
  }
  return {
    title,
    description,
    hint,
    canRetry: !isPinMismatch,
    isPinMismatch,
    isLocked,
    showDetail: !known,
  };
}
