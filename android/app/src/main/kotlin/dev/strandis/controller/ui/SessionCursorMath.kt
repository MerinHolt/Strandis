package dev.strandis.controller.ui

import dev.strandis.controller.data.ControlSettings
import kotlin.math.roundToInt

/** Continuous relative cursor position in desktop normalized coordinates. */
data class CursorAccumulator(
    val x: Float = SessionCursorMath.CENTER,
    val y: Float = SessionCursorMath.CENTER,
)

/** Pure cursor math shared by touchpad and absolute control modes. */
object SessionCursorMath {
    const val MAX_POINTER = 65535f
    const val CENTER = 32767f

    fun touchpadMove(
        cursor: CursorAccumulator,
        dxPx: Float,
        dyPx: Float,
        viewportWidthPx: Float,
        viewportHeightPx: Float,
        sensitivityX: Float,
        sensitivityY: Float,
    ): CursorAccumulator {
        if (viewportWidthPx <= 0f || viewportHeightPx <= 0f) return cursor
        val baseX = if (cursor.x.isFinite()) cursor.x else CENTER
        val baseY = if (cursor.y.isFinite()) cursor.y else CENTER
        val dx = if (dxPx.isFinite()) dxPx else 0f
        val dy = if (dyPx.isFinite()) dyPx else 0f
        val scaleX = ControlSettings.sanitizeSensitivity(sensitivityX)
        val scaleY = ControlSettings.sanitizeSensitivity(sensitivityY)
        val nextX = (baseX + dx / viewportWidthPx * MAX_POINTER * scaleX).coerceIn(0f, MAX_POINTER)
        val nextY = (baseY + dy / viewportHeightPx * MAX_POINTER * scaleY).coerceIn(0f, MAX_POINTER)
        return CursorAccumulator(nextX, nextY)
    }

    fun toPoint(cursor: CursorAccumulator): NormalizedPoint {
        val x = if (cursor.x.isFinite()) cursor.x else CENTER
        val y = if (cursor.y.isFinite()) cursor.y else CENTER
        return NormalizedPoint(
            x.roundToInt().coerceIn(0, 65535),
            y.roundToInt().coerceIn(0, 65535),
        )
    }

    /** Syncs the touchpad accumulator with a desktop point (used after absolute input). */
    fun fromPoint(point: NormalizedPoint): CursorAccumulator = CursorAccumulator(
        point.x.toFloat().coerceIn(0f, MAX_POINTER),
        point.y.toFloat().coerceIn(0f, MAX_POINTER),
    )

    fun absolutePoint(
        fit: FitRect,
        viewWidth: Float,
        viewHeight: Float,
        viewport: ViewportState,
        screenX: Float,
        screenY: Float,
    ): NormalizedPoint = SessionViewport.inverseNormalize(
        fit,
        viewWidth,
        viewHeight,
        viewport,
        screenX,
        screenY,
    )
}
