package dev.strandis.controller.ui

import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

/** Fit rectangle in view pixels. */
data class FitRect(
    val left: Float,
    val top: Float,
    val width: Float,
    val height: Float,
)

/** Normalized pointer position in the desktop range 0..65535. */
data class NormalizedPoint(val x: Int, val y: Int)

/** Viewport transform: scale plus pan in pixels relative to the view center. */
data class ViewportState(
    val scale: Float = MIN_VIEWPORT_SCALE,
    val panX: Float = 0f,
    val panY: Float = 0f,
)

const val MIN_VIEWPORT_SCALE = 1f
const val MAX_VIEWPORT_SCALE = 5f
const val CENTER_POINTER = 32767

/** Pure viewport math for pinch zoom, pan and touch-to-desktop mapping. */
object SessionViewport {
    fun fitRect(imageWidth: Int, imageHeight: Int, viewWidth: Float, viewHeight: Float): FitRect? {
        if (imageWidth <= 0 || imageHeight <= 0 || viewWidth <= 0f || viewHeight <= 0f) return null
        val scale = min(viewWidth / imageWidth, viewHeight / imageHeight)
        val width = imageWidth * scale
        val height = imageHeight * scale
        return FitRect((viewWidth - width) / 2f, (viewHeight - height) / 2f, width, height)
    }

    fun clampScale(scale: Float): Float =
        if (!scale.isFinite()) MIN_VIEWPORT_SCALE else scale.coerceIn(MIN_VIEWPORT_SCALE, MAX_VIEWPORT_SCALE)

    fun clampViewport(
        state: ViewportState,
        fit: FitRect?,
        viewWidth: Float,
        viewHeight: Float,
    ): ViewportState {
        val scale = clampScale(state.scale)
        if (fit == null || viewWidth <= 0f || viewHeight <= 0f || fit.width <= 0f || fit.height <= 0f) {
            return ViewportState(scale, 0f, 0f)
        }
        val maxPanX = max(0f, (fit.width * scale - viewWidth) / 2f)
        val maxPanY = max(0f, (fit.height * scale - viewHeight) / 2f)
        val panX = if (state.panX.isFinite()) state.panX.coerceIn(-maxPanX, maxPanX) else 0f
        val panY = if (state.panY.isFinite()) state.panY.coerceIn(-maxPanY, maxPanY) else 0f
        return ViewportState(scale, panX, panY)
    }

    fun displayRect(fit: FitRect, viewWidth: Float, viewHeight: Float, state: ViewportState): FitRect {
        val current = clampViewport(state, fit, viewWidth, viewHeight)
        val width = fit.width * current.scale
        val height = fit.height * current.scale
        val left = (viewWidth - width) / 2f + current.panX
        val top = (viewHeight - height) / 2f + current.panY
        return FitRect(left, top, width, height)
    }

    /** Zooms to [newScale] while keeping the image point under the focal point stable. */
    fun zoom(
        fit: FitRect?,
        viewWidth: Float,
        viewHeight: Float,
        state: ViewportState,
        newScale: Float,
        focalX: Float,
        focalY: Float,
    ): ViewportState {
        val target = clampScale(newScale)
        if (fit == null || viewWidth <= 0f || viewHeight <= 0f) {
            return ViewportState(target, 0f, 0f)
        }
        val current = clampViewport(state, fit, viewWidth, viewHeight)
        val ratio = target / current.scale
        val cx = viewWidth / 2f
        val cy = viewHeight / 2f
        val focal = if (focalX.isFinite() && focalY.isFinite()) {
            Pair(focalX, focalY)
        } else {
            Pair(cx, cy)
        }
        val panX = focal.first - cx - (focal.first - cx - current.panX) * ratio
        val panY = focal.second - cy - (focal.second - cy - current.panY) * ratio
        return clampViewport(ViewportState(target, panX, panY), fit, viewWidth, viewHeight)
    }

    fun pan(
        fit: FitRect?,
        viewWidth: Float,
        viewHeight: Float,
        state: ViewportState,
        dx: Float,
        dy: Float,
    ): ViewportState {
        val current = clampViewport(state, fit, viewWidth, viewHeight)
        val deltaX = if (dx.isFinite()) dx else 0f
        val deltaY = if (dy.isFinite()) dy else 0f
        return clampViewport(
            ViewportState(current.scale, current.panX + deltaX, current.panY + deltaY),
            fit,
            viewWidth,
            viewHeight,
        )
    }

    fun inverseNormalize(
        fit: FitRect,
        viewWidth: Float,
        viewHeight: Float,
        state: ViewportState,
        screenX: Float,
        screenY: Float,
    ): NormalizedPoint {
        if (viewWidth <= 0f || viewHeight <= 0f) return NormalizedPoint(CENTER_POINTER, CENTER_POINTER)
        val rect = displayRect(fit, viewWidth, viewHeight, state)
        if (rect.width <= 0f || rect.height <= 0f) return NormalizedPoint(CENTER_POINTER, CENTER_POINTER)
        val nx = if (screenX.isFinite()) {
            ((screenX - rect.left) / rect.width * 65535f).roundToInt().coerceIn(0, 65535)
        } else {
            CENTER_POINTER
        }
        val ny = if (screenY.isFinite()) {
            ((screenY - rect.top) / rect.height * 65535f).roundToInt().coerceIn(0, 65535)
        } else {
            CENTER_POINTER
        }
        return NormalizedPoint(nx, ny)
    }

    fun reset(): ViewportState = ViewportState()
}
