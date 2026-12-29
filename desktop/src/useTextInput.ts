// Text mode input: accumulates text locally and sends it as protocol `text`
// events. Modified key combinations (Ctrl/Alt/Meta) bypass the buffer and are
// forwarded as regular key events.

import { nextTick, onBeforeUnmount, ref, watch, type Ref } from 'vue';
import { sendInputEvents } from './actions';
import type { InputEvent, StrandisError } from './api';
import { sendText } from './input';
import { isSupportedKeyCode } from './keymap';
import { pushToast, state } from './store';

export interface TextInputController {
  textBuffer: Ref<string>;
  textSending: Ref<boolean>;
  flushText: () => Promise<void>;
  onTextKeyDown: (event: KeyboardEvent) => void;
  onTextKeyUp: (event: KeyboardEvent) => void;
  releaseModifiers: (notify: boolean) => void;
}

export function useTextInput(
  textMode: Ref<boolean>,
  inputRef: Ref<HTMLInputElement | null>,
): TextInputController {
  const textBuffer = ref('');
  const textSending = ref(false);
  const heldTextKeys = new Set<string>();
  let lastErrorAt = 0;

  function reportError(error: StrandisError | null): void {
    if (!error) return;
    const now = Date.now();
    if (now - lastErrorAt < 5000) return;
    lastErrorAt = now;
    pushToast('warn', `События ввода не доставлены: ${error.message}`);
  }

  function inputAllowed(): boolean {
    const current = state.client;
    return current?.phase === 'active' && current.permissions?.control === true;
  }

  function sendKeyEvents(events: InputEvent[]): void {
    if (!inputAllowed() || events.length === 0) return;
    void sendInputEvents(events).then(reportError);
  }

  function releaseModifiers(notify: boolean): void {
    if (heldTextKeys.size === 0) return;
    const codes = [...heldTextKeys];
    heldTextKeys.clear();
    if (!notify) return;
    sendKeyEvents(codes.map((code) => ({ event: 'key', code, action: 'up' })));
  }

  async function flushText(): Promise<void> {
    const text = textBuffer.value;
    if (text.length === 0 || textSending.value) return;
    if (!inputAllowed()) return;
    textBuffer.value = '';
    textSending.value = true;
    const error = await sendText(text);
    textSending.value = false;
    reportError(error);
  }

  function onTextKeyDown(event: KeyboardEvent): void {
    if (event.key === 'Enter') {
      event.preventDefault();
      void flushText();
      return;
    }
    if (event.key === 'Escape') {
      event.preventDefault();
      textBuffer.value = '';
      return;
    }
    if (!event.ctrlKey && !event.altKey && !event.metaKey) return;
    const code = event.code;
    if (!isSupportedKeyCode(code)) return;
    event.preventDefault();
    if (event.repeat || heldTextKeys.has(code)) return;
    heldTextKeys.add(code);
    sendKeyEvents([{ event: 'key', code, action: 'down' }]);
  }

  function onTextKeyUp(event: KeyboardEvent): void {
    const code = event.code;
    if (!heldTextKeys.has(code)) return;
    event.preventDefault();
    heldTextKeys.delete(code);
    sendKeyEvents([{ event: 'key', code, action: 'up' }]);
  }

  watch(textMode, async (enabled) => {
    if (enabled) {
      await nextTick();
      inputRef.value?.focus();
      return;
    }
    textBuffer.value = '';
    releaseModifiers(inputAllowed());
  });

  onBeforeUnmount(() => {
    releaseModifiers(false);
  });

  return { textBuffer, textSending, flushText, onTextKeyDown, onTextKeyUp, releaseModifiers };
}
