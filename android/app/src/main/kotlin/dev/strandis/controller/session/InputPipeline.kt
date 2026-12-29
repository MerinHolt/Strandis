package dev.strandis.controller.session

import dev.strandis.controller.protocol.InputBatchCodec
import dev.strandis.controller.protocol.InputEvent
import dev.strandis.controller.protocol.KeyAction
import dev.strandis.controller.protocol.Keymap
import dev.strandis.controller.protocol.Limits
import dev.strandis.controller.protocol.MouseButton
import dev.strandis.controller.protocol.utf8Size
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/**
 * Input scheduler: 60 Hz pointerMove coalescing, move-before-button flush, 64-event/4096-byte
 * batches, held key/button tracking, and text splitting at scalar boundaries.
 */
class InputPipeline(
    private val scope: CoroutineScope,
    private val canSend: () -> Boolean,
    private val sender: (List<InputEvent>) -> Boolean,
) {
    private val lock = Any()
    private val queue = ArrayDeque<InputEvent>()
    private val heldKeys = LinkedHashSet<String>()
    private val heldButtons = LinkedHashSet<MouseButton>()
    private var flushJob: Job? = null
    private var lastMoveTxMs = 0L
    private var lastX = 0
    private var lastY = 0
    private var closed = false

    fun pointerMove(x: Int, y: Int) {
        synchronized(lock) {
            if (!canSendLocked()) return
            val event = InputEvent.PointerMove(x.coerceIn(0, 65535), y.coerceIn(0, 65535))
            val last = queue.lastOrNull()
            if (last is InputEvent.PointerMove) {
                queue.removeLast()
            }
            queue.addLast(event)
            lastX = event.x
            lastY = event.y
            val now = nowMs()
            val wait = (lastMoveTxMs + MOVE_INTERVAL_MS - now).coerceAtLeast(0L)
            scheduleFlushLocked(wait)
        }
    }

    fun pointerButton(x: Int, y: Int, button: MouseButton, pressed: Boolean) {
        synchronized(lock) {
            if (!canSendLocked()) return
            val event = InputEvent.PointerButton(
                x.coerceIn(0, 65535),
                y.coerceIn(0, 65535),
                button,
                pressed,
            )
            if (pressed) heldButtons.add(button) else heldButtons.remove(button)
            queue.addLast(event)
            lastX = event.x
            lastY = event.y
            scheduleFlushLocked(0L)
        }
    }

    fun wheel(x: Int, y: Int, deltaX: Int, deltaY: Int) {
        val dx = deltaX.coerceIn(-1200, 1200)
        val dy = deltaY.coerceIn(-1200, 1200)
        if (dx == 0 && dy == 0) return
        synchronized(lock) {
            if (!canSendLocked()) return
            queue.addLast(
                InputEvent.Wheel(
                    x.coerceIn(0, 65535),
                    y.coerceIn(0, 65535),
                    dx,
                    dy,
                ),
            )
            lastX = x.coerceIn(0, 65535)
            lastY = y.coerceIn(0, 65535)
            scheduleFlushLocked(0L)
        }
    }

    fun key(code: String, down: Boolean) {
        if (!Keymap.isSupported(code)) return
        synchronized(lock) {
            if (!canSendLocked()) return
            if (down) {
                if (!heldKeys.add(code)) return
            } else {
                if (!heldKeys.remove(code)) return
            }
            queue.addLast(InputEvent.Key(code, if (down) KeyAction.DOWN else KeyAction.UP))
            scheduleFlushLocked(0L)
        }
    }

    fun text(text: String) {
        if (text.isEmpty()) return
        synchronized(lock) {
            if (!canSendLocked()) return
            if (heldKeys.any { it in Keymap.TEXT_BLOCKING_CODES }) return
            val parts = ArrayList<String>()
            appendFittingText(text, parts)
            for (part in parts) {
                queue.addLast(InputEvent.Text(part))
            }
            scheduleFlushLocked(0L)
        }
    }

    private fun appendFittingText(text: String, out: MutableList<String>) {
        for (part in splitText(text)) {
            if (textEventFits(part)) {
                out.add(part)
                continue
            }
            val count = part.codePointCount(0, part.length)
            if (count <= 1) {
                out.add(part)
                continue
            }
            val boundary = part.offsetByCodePoints(0, count / 2)
            if (boundary <= 0 || boundary >= part.length) {
                out.add(part)
                continue
            }
            appendFittingText(part.substring(0, boundary), out)
            appendFittingText(part.substring(boundary), out)
        }
    }

    private fun textEventFits(part: String): Boolean {
        if (part.isEmpty() || utf8Size(part) > Limits.MAX_TEXT_UTF8) return false
        return try {
            InputBatchCodec.encode(listOf(InputEvent.Text(part))).size <= Limits.INPUT_JSON_MAX
        } catch (error: Exception) {
            false
        }
    }

    fun isHeld(code: String): Boolean = synchronized(lock) { code in heldKeys }

    fun isTextBlocked(): Boolean = synchronized(lock) {
        heldKeys.any { it in Keymap.TEXT_BLOCKING_CODES }
    }

    /** Revocation: stop sending, discard unsent input, clear local held state without transmitting. */
    fun clearForRevoke() {
        synchronized(lock) {
            queue.clear()
            heldKeys.clear()
            heldButtons.clear()
            cancelFlushLocked()
        }
    }

    fun resetSession() = clearForRevoke()

    /** Sends key-up/button-up for locally held inputs synchronously (used before bye/background). */
    fun releaseAllNow(force: Boolean) {
        synchronized(lock) {
            val events = ArrayList<InputEvent>()
            for (code in heldKeys) events.add(InputEvent.Key(code, KeyAction.UP))
            for (button in heldButtons) {
                events.add(InputEvent.PointerButton(lastX, lastY, button, false))
            }
            heldKeys.clear()
            heldButtons.clear()
            queue.clear()
            cancelFlushLocked()
            if (!events.isEmpty() && force) {
                sender(events.take(Limits.MAX_INPUT_EVENTS))
            }
        }
    }

    fun flushImmediately() {
        synchronized(lock) {
            cancelFlushLocked()
            flushLocked()
        }
    }

    private fun canSendLocked(): Boolean = !closed && canSend()

    private fun scheduleFlushLocked(delayMs: Long) {
        if (delayMs <= 0L) {
            cancelFlushLocked()
            val job = scope.launch {
                delay(0L)
                synchronized(lock) {
                    if (flushJob === coroutineContext[Job]) flushJob = null
                    flushLocked()
                }
            }
            flushJob = job
        } else if (flushJob == null) {
            val waitMs = delayMs.coerceAtMost(MOVE_INTERVAL_MS)
            val job = scope.launch {
                delay(waitMs)
                synchronized(lock) {
                    if (flushJob === coroutineContext[Job]) flushJob = null
                    flushLocked()
                }
            }
            flushJob = job
        }
    }

    private fun cancelFlushLocked() {
        flushJob?.cancel()
        flushJob = null
    }

    private fun flushLocked() {
        if (!canSendLocked()) {
            queue.clear()
            return
        }
        while (queue.isNotEmpty()) {
            val batch = ArrayList<InputEvent>(Limits.MAX_INPUT_EVENTS)
            while (batch.size < Limits.MAX_INPUT_EVENTS && queue.isNotEmpty()) {
                val candidate = queue.first()
                batch.add(candidate)
                val tooBig = try {
                    InputBatchCodec.encode(batch).size > Limits.INPUT_JSON_MAX
                } catch (error: Exception) {
                    true
                }
                if (tooBig) {
                    batch.removeAt(batch.size - 1)
                    if (batch.isEmpty()) {
                        queue.removeFirst()
                    }
                    break
                }
                queue.removeFirst()
            }
            if (batch.isEmpty()) continue
            if (!canSendLocked()) {
                queue.clear()
                return
            }
            val sent = try {
                sender(batch)
            } catch (error: Exception) {
                false
            }
            if (!sent) {
                queue.clear()
                return
            }
            if (batch.any { it is InputEvent.PointerMove }) {
                lastMoveTxMs = nowMs()
            }
        }
    }

    private fun nowMs(): Long = System.nanoTime() / 1_000_000L

    companion object {
        private const val MOVE_INTERVAL_MS = 16L

        fun splitText(text: String, maxBytes: Int = Limits.MAX_TEXT_UTF8): List<String> {
            if (text.isEmpty()) return emptyList()
            val parts = ArrayList<String>()
            var start = 0
            var bytes = 0
            var index = 0
            while (index < text.length) {
                val codePoint = text.codePointAt(index)
                val step = Character.charCount(codePoint)
                val cpBytes = utf8CodePointBytes(codePoint)
                if (bytes + cpBytes > maxBytes && index > start) {
                    parts.add(text.substring(start, index))
                    start = index
                    bytes = 0
                }
                bytes += cpBytes
                index += step
            }
            if (start < text.length) parts.add(text.substring(start))
            return parts
        }

        private fun utf8CodePointBytes(cp: Int): Int = when {
            cp <= 0x7F -> 1
            cp <= 0x7FF -> 2
            cp <= 0xFFFF -> 3
            else -> 4
        }
    }
}
