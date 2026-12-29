// Pointer, wheel and keyboard forwarding for the remote canvas.
// Every batch is gated on an active session with control permission.

import { onBeforeUnmount, onMounted, watch, type Ref } from 'vue';
import { sendInputEvents } from './actions';
import type { InputEvent, StrandisError } from './api';
import { mapPointerButton, pointerCoord, wheelDelta, type PointerButtonName } from './input';
import { isSupportedKeyCode } from './keymap';
import { pushToast, state } from './store';

export interface RemoteInputHandlers {
  onPointerMove: (event: PointerEvent) => void;
  onPointerDown: (event: PointerEvent) => void;
  onPointerUp: (event: PointerEvent) => void;
  onPointerCancel: (event: PointerEvent) => void;
  onKeyDown: (event: KeyboardEvent) => void;
  onKeyUp: (event: KeyboardEvent) => void;
  onWheel: (event: WheelEvent) => void;
  onBlur: () => void;
  focusStage: () => void;
  releaseAll: (notify: boolean) => void;
}

export function useRemoteInput(canvasRef: Ref<HTMLCanvasElement | null>): RemoteInputHandlers {
  const heldKeys = new Set<string>();
  const pressedButtons = new Set<PointerButtonName>();
  let lastPointer = { x: 0, y: 0 };
  let pendingMove: { x: number; y: number } | null = null;
  let moveFrame: number | null = null;
  let pointerCaptureId: number | null = null;
  let lastErrorToastAt = 0;

  function inputAllowed(): boolean {
    const client = state.client;
    return client?.phase === 'active' && client.permissions?.control === true;
  }

  function reportInputError(error: StrandisError | null): void {
    if (!error) return;
    const now = Date.now();
    if (now - lastErrorToastAt < 5000) return;
    lastErrorToastAt = now;
    pushToast('warn', `События ввода не доставлены: ${error.message}`);
  }

  function send(events: InputEvent[]): void {
    if (events.length === 0 || !inputAllowed()) return;
    void sendInputEvents(events).then(reportInputError);
  }

  function coordsFromEvent(event: PointerEvent | WheelEvent): { x: number; y: number } {
    const canvas = canvasRef.value;
    if (!canvas) return lastPointer;
    const rect = canvas.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return lastPointer;
    return {
      x: pointerCoord((event.clientX - rect.left) / rect.width),
      y: pointerCoord((event.clientY - rect.top) / rect.height),
    };
  }

  function flushMove(): void {
    moveFrame = null;
    const point = pendingMove;
    pendingMove = null;
    if (!point) return;
    send([{ event: 'pointerMove', x: point.x, y: point.y }]);
  }

  function cancelMove(): void {
    if (moveFrame !== null) {
      window.cancelAnimationFrame(moveFrame);
      moveFrame = null;
    }
    pendingMove = null;
  }

  function onPointerMove(event: PointerEvent): void {
    if (!inputAllowed() || document.activeElement !== canvasRef.value) return;
    const point = coordsFromEvent(event);
    lastPointer = point;
    pendingMove = point;
    if (moveFrame === null) moveFrame = window.requestAnimationFrame(flushMove);
  }

  function onPointerDown(event: PointerEvent): void {
    if (!inputAllowed()) return;
    const button = mapPointerButton(event.button);
    if (!button) return;
    event.preventDefault();
    const canvas = canvasRef.value;
    canvas?.focus({ preventScroll: true });
    const point = coordsFromEvent(event);
    lastPointer = point;
    if (canvas && pointerCaptureId === null) {
      try {
        canvas.setPointerCapture(event.pointerId);
        pointerCaptureId = event.pointerId;
      } catch {
        pointerCaptureId = null;
      }
    }
    if (pressedButtons.has(button)) return;
    pressedButtons.add(button);
    send([{ event: 'pointerButton', x: point.x, y: point.y, button, pressed: true }]);
  }

  function releaseCapture(pointerId: number): void {
    if (pointerCaptureId !== pointerId) return;
    const canvas = canvasRef.value;
    if (canvas?.hasPointerCapture(pointerId)) {
      try {
        canvas.releasePointerCapture(pointerId);
      } catch {
        // Pointer capture may already be released by the platform.
      }
    }
    pointerCaptureId = null;
  }

  function onPointerUp(event: PointerEvent): void {
    const button = mapPointerButton(event.button);
    if (!button) return;
    const point = coordsFromEvent(event);
    lastPointer = point;
    if (pressedButtons.has(button)) {
      pressedButtons.delete(button);
      send([{ event: 'pointerButton', x: point.x, y: point.y, button, pressed: false }]);
    }
    releaseCapture(event.pointerId);
  }

  function onPointerCancel(event: PointerEvent): void {
    releaseButtons(true);
    releaseCapture(event.pointerId);
  }

  function releaseKeys(notify: boolean): void {
    if (heldKeys.size === 0) return;
    const codes = [...heldKeys];
    heldKeys.clear();
    if (!notify) return;
    send(codes.map((code) => ({ event: 'key', code, action: 'up' })));
  }

  function releaseButtons(notify: boolean): void {
    if (pressedButtons.size === 0) return;
    const buttons = [...pressedButtons];
    pressedButtons.clear();
    if (!notify) return;
    send(
      buttons.map((button) => ({
        event: 'pointerButton',
        x: lastPointer.x,
        y: lastPointer.y,
        button,
        pressed: false,
      })),
    );
  }

  function releaseAll(notify: boolean): void {
    cancelMove();
    if (pointerCaptureId !== null) releaseCapture(pointerCaptureId);
    releaseKeys(notify);
    releaseButtons(notify);
  }

  function onKeyDown(event: KeyboardEvent): void {
    if (!inputAllowed()) return;
    const code = event.code;
    if (!isSupportedKeyCode(code)) return;
    event.preventDefault();
    if (event.repeat || heldKeys.has(code)) return;
    heldKeys.add(code);
    send([{ event: 'key', code, action: 'down' }]);
  }

  function onKeyUp(event: KeyboardEvent): void {
    const code = event.code;
    if (!heldKeys.has(code)) return;
    event.preventDefault();
    heldKeys.delete(code);
    send([{ event: 'key', code, action: 'up' }]);
  }

  function onWheel(event: WheelEvent): void {
    if (!inputAllowed() || document.activeElement !== canvasRef.value) return;
    const point = coordsFromEvent(event);
    lastPointer = point;
    send([
      {
        event: 'wheel',
        x: point.x,
        y: point.y,
        deltaX: wheelDelta(event.deltaX),
        deltaY: wheelDelta(event.deltaY),
      },
    ]);
  }

  function onBlur(): void {
    releaseAll(inputAllowed());
  }

  function focusStage(): void {
    canvasRef.value?.focus({ preventScroll: true });
  }

  function onWindowBlur(): void {
    releaseAll(inputAllowed());
  }

  function onVisibilityChange(): void {
    if (document.visibilityState === 'hidden') releaseAll(inputAllowed());
  }

  watch(
    () => state.client?.phase === 'active' && state.client?.permissions?.control === true,
    (allowed) => {
      if (!allowed) releaseAll(false);
    },
  );

  watch(
    () => state.activeTab,
    (tab) => {
      if (tab === 'session') return;
      releaseAll(inputAllowed());
      canvasRef.value?.blur();
    },
  );

  onMounted(() => {
    window.addEventListener('blur', onWindowBlur);
    document.addEventListener('visibilitychange', onVisibilityChange);
  });

  onBeforeUnmount(() => {
    releaseAll(inputAllowed());
    window.removeEventListener('blur', onWindowBlur);
    document.removeEventListener('visibilitychange', onVisibilityChange);
  });

  return {
    onPointerMove,
    onPointerDown,
    onPointerUp,
    onPointerCancel,
    onKeyDown,
    onKeyUp,
    onWheel,
    onBlur,
    focusStage,
    releaseAll,
  };
}
