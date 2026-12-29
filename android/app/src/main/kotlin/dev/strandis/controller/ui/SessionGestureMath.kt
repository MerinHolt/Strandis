package dev.strandis.controller.ui

import kotlin.math.abs
import kotlin.math.hypot

internal enum class TwoFingerMode {
    UNDECIDED,
    PINCH,
    PAN,
    WHEEL,
    NONE,
}

internal data class TwoFingerFrame(
    val mode: TwoFingerMode,
    val targetScale: Float? = null,
    val panDx: Float = 0f,
    val panDy: Float = 0f,
    val wheelDeltaX: Int = 0,
    val wheelDeltaY: Int = 0,
)

/**
 * Keeps the two pointer ids that own the current two-finger gesture.
 * Centroid and span must always come from the same two pressed pointers; when a
 * finger lifts or the tracked pair changes, the caller starts a fresh gesture.
 */
internal class TwoFingerPointerTracker {
    data class Selection(val firstId: Long, val secondId: Long, val fresh: Boolean)

    private var firstId = NO_POINTER
    private var secondId = NO_POINTER

    val isTracking: Boolean
        get() = firstId != NO_POINTER && secondId != NO_POINTER

    fun reset() {
        firstId = NO_POINTER
        secondId = NO_POINTER
    }

    /**
     * [pressedIds] are the currently pressed pointer ids in event order.
     * Returns null (and clears the tracked pair) when fewer than two pointers are pressed.
     * [Selection.fresh] is true when the caller must start a new gesture because the
     * tracked pair was just established or one of its pointers was replaced.
     */
    fun select(pressedIds: List<Long>): Selection? {
        if (pressedIds.size < 2) {
            reset()
            return null
        }
        val keepsPair = isTracking &&
            firstId != secondId &&
            pressedIds.contains(firstId) &&
            pressedIds.contains(secondId)
        if (keepsPair) return Selection(firstId, secondId, fresh = false)
        val nextFirst = pressedIds[0]
        val nextSecond = pressedIds[1]
        if (nextFirst == nextSecond) {
            reset()
            return null
        }
        firstId = nextFirst
        secondId = nextSecond
        return Selection(firstId, secondId, fresh = true)
    }

    companion object {
        private const val NO_POINTER = Long.MIN_VALUE
    }
}

/**
 * Pure two-finger gesture arbitration and transform math for [SessionVideo].
 * Mode is decided once per gesture. While UNDECIDED a span change over
 * [PINCH_SPAN_THRESHOLD] enters PINCH; otherwise centroid travel of
 * [DECISION_TRAVEL_PX] picks PAN when zoomed, WHEEL at 1x with control, or NONE.
 * Only a failed pinch-in at 1x can fall back to wheel once the fingers settle and
 * start translating again.
 */
internal class TwoFingerGesture(
    private val minZoom: Float = MIN_VIEWPORT_SCALE,
    private val maxZoom: Float = MAX_VIEWPORT_SCALE,
    private val wheelStepPx: Float = DEFAULT_WHEEL_STEP_PX,
) {
    private var initialized = false
    private var mode = TwoFingerMode.UNDECIDED
    private var baseSpan = 0f
    private var prevSpan = 0f
    private var prevCx = 0f
    private var prevCy = 0f
    private var startCx = 0f
    private var startCy = 0f
    private var targetScale = MIN_VIEWPORT_SCALE
    private var zoomApplied = false
    private var accumX = 0f
    private var accumY = 0f

    fun onFrame(
        cx: Float,
        cy: Float,
        rawSpan: Float,
        currentScale: Float,
        canControl: Boolean,
    ): TwoFingerFrame {
        val span = if (rawSpan.isFinite()) rawSpan.coerceAtLeast(1f) else 1f
        if (!initialized) {
            initialized = true
            mode = TwoFingerMode.UNDECIDED
            baseSpan = span
            prevSpan = span
            prevCx = cx
            prevCy = cy
            startCx = cx
            startCy = cy
            targetScale = currentScale.coerceIn(minZoom, maxZoom)
            return TwoFingerFrame(mode = mode)
        }
        val dx = cx - prevCx
        val dy = cy - prevCy
        return when (mode) {
            TwoFingerMode.UNDECIDED -> undecided(cx, cy, span, currentScale, canControl)
            TwoFingerMode.PINCH -> pinch(cx, cy, span, currentScale, canControl, dx, dy)
            TwoFingerMode.PAN -> {
                prevCx = cx
                prevCy = cy
                TwoFingerFrame(mode = TwoFingerMode.PAN, panDx = dx, panDy = dy)
            }
            TwoFingerMode.WHEEL -> wheel(cx, cy, canControl, dx, dy)
            TwoFingerMode.NONE -> {
                prevCx = cx
                prevCy = cy
                TwoFingerFrame(mode = TwoFingerMode.NONE)
            }
        }
    }

    private fun undecided(
        cx: Float,
        cy: Float,
        span: Float,
        currentScale: Float,
        canControl: Boolean,
    ): TwoFingerFrame {
        if (span < MIN_BASE_SPAN || baseSpan < MIN_BASE_SPAN) {
            baseSpan = span
            prevSpan = span
            prevCx = cx
            prevCy = cy
            startCx = cx
            startCy = cy
            return TwoFingerFrame(mode = mode)
        }
        val ratio = span / baseSpan
        if (abs(ratio - 1f) > PINCH_SPAN_THRESHOLD) {
            mode = TwoFingerMode.PINCH
            prevSpan = span
            prevCx = cx
            prevCy = cy
            targetScale = (currentScale * ratio).coerceIn(minZoom, maxZoom)
            zoomApplied = abs(targetScale - currentScale) > 0.0001f
            return TwoFingerFrame(mode = mode, targetScale = targetScale)
        }
        // Never pick PAN from currentScale alone: a slow pinch-out/in while zoomed
        // must stay able to cross the span threshold and enter PINCH.
        if (hypot(cx - startCx, cy - startCy) >= DECISION_TRAVEL_PX) {
            val zoomed = currentScale > ZOOM_ACTIVE_THRESHOLD
            mode = when {
                zoomed -> TwoFingerMode.PAN
                !canControl -> TwoFingerMode.NONE
                else -> TwoFingerMode.WHEEL
            }
            prevCx = cx
            prevCy = cy
            accumX = 0f
            accumY = 0f
            return TwoFingerFrame(mode = mode)
        }
        prevCx = cx
        prevCy = cy
        return TwoFingerFrame(mode = mode)
    }

    private fun pinch(
        cx: Float,
        cy: Float,
        span: Float,
        currentScale: Float,
        canControl: Boolean,
        dx: Float,
        dy: Float,
    ): TwoFingerFrame {
        val prev = prevSpan.coerceAtLeast(1f)
        val rawRatio = span / prev
        val step = rawRatio.coerceIn(MIN_STEP_RATIO, MAX_STEP_RATIO)
        val rawNext = targetScale * step
        val nextScale = rawNext.coerceIn(minZoom, maxZoom)
        val changed = abs(nextScale - targetScale) > 0.0001f
        if (changed) zoomApplied = true
        targetScale = nextScale
        prevSpan = span
        prevCx = cx
        prevCy = cy
        val atMinNoZoom = nextScale <= minZoom + 0.0001f && !zoomApplied
        if (atMinNoZoom) {
            // Pinch-in at minimum zoom: keep rebaselining so a later drag can turn into wheel.
            baseSpan = span
        }
        val stableSpan = abs(rawRatio - 1f) <= PINCH_STABLE_SPAN
        if (atMinNoZoom && stableSpan && canControl && currentScale <= ZOOM_ACTIVE_THRESHOLD) {
            mode = TwoFingerMode.WHEEL
            accumX = 0f
            accumY = 0f
            return TwoFingerFrame(mode = mode)
        }
        return TwoFingerFrame(
            mode = TwoFingerMode.PINCH,
            targetScale = targetScale,
            panDx = dx,
            panDy = dy,
        )
    }

    private fun wheel(
        cx: Float,
        cy: Float,
        canControl: Boolean,
        dx: Float,
        dy: Float,
    ): TwoFingerFrame {
        prevCx = cx
        prevCy = cy
        if (!canControl) return TwoFingerFrame(mode = mode)
        accumX += dx
        accumY -= dy
        val stepsX = (accumX / wheelStepPx).toInt()
        val stepsY = (accumY / wheelStepPx).toInt()
        if (stepsX == 0 && stepsY == 0) return TwoFingerFrame(mode = mode)
        accumX -= stepsX * wheelStepPx
        accumY -= stepsY * wheelStepPx
        val deltaX = (stepsX * WHEEL_DELTA_UNIT).coerceIn(-MAX_WHEEL_DELTA, MAX_WHEEL_DELTA)
        val deltaY = (stepsY * WHEEL_DELTA_UNIT).coerceIn(-MAX_WHEEL_DELTA, MAX_WHEEL_DELTA)
        return TwoFingerFrame(mode = mode, wheelDeltaX = deltaX, wheelDeltaY = deltaY)
    }

    companion object {
        const val MIN_BASE_SPAN = 24f
        const val PINCH_SPAN_THRESHOLD = 0.08f
        const val PINCH_STABLE_SPAN = 0.02f
        const val ZOOM_ACTIVE_THRESHOLD = 1.01f
        const val MIN_STEP_RATIO = 0.5f
        const val MAX_STEP_RATIO = 2f
        const val DECISION_TRAVEL_PX = 12f
        const val DEFAULT_WHEEL_STEP_PX = 36f
        private const val WHEEL_DELTA_UNIT = 120
        private const val MAX_WHEEL_DELTA = 1200
    }
}
