package dev.strandis.controller.ui

import org.junit.Assert.assertEquals
import org.junit.Test

class SessionCursorMathTest {
    @Test
    fun defaultAccumulatorStartsAtCenter() {
        val cursor = CursorAccumulator()
        assertEquals(32767f, cursor.x, 0f)
        assertEquals(32767f, cursor.y, 0f)
    }

    @Test
    fun horizontalDragUsesViewportWidth() {
        val moved = SessionCursorMath.touchpadMove(
            cursor = CursorAccumulator(),
            dxPx = 100f,
            dyPx = 0f,
            viewportWidthPx = 1000f,
            viewportHeightPx = 500f,
            sensitivityX = 1f,
            sensitivityY = 1f,
        )
        assertEquals(32767f + 100f / 1000f * 65535f, moved.x, 0.05f)
        assertEquals(32767f, moved.y, 0.05f)
    }

    @Test
    fun verticalDragUsesViewportHeightAndSensitivity() {
        val moved = SessionCursorMath.touchpadMove(
            cursor = CursorAccumulator(),
            dxPx = 0f,
            dyPx = 50f,
            viewportWidthPx = 1000f,
            viewportHeightPx = 500f,
            sensitivityX = 1f,
            sensitivityY = 2f,
        )
        assertEquals(32767f, moved.x, 0.05f)
        assertEquals(32767f + 50f / 500f * 65535f * 2f, moved.y, 0.05f)
    }

    @Test
    fun sensitivityIsSanitizedBeforeUse() {
        val low = SessionCursorMath.touchpadMove(
            cursor = CursorAccumulator(),
            dxPx = 100f,
            dyPx = 0f,
            viewportWidthPx = 1000f,
            viewportHeightPx = 500f,
            sensitivityX = 0f,
            sensitivityY = 1f,
        )
        assertEquals(32767f + 100f / 1000f * 65535f * 0.2f, low.x, 0.05f)

        val high = SessionCursorMath.touchpadMove(
            cursor = CursorAccumulator(),
            dxPx = 100f,
            dyPx = 0f,
            viewportWidthPx = 1000f,
            viewportHeightPx = 500f,
            sensitivityX = 50f,
            sensitivityY = 1f,
        )
        assertEquals(32767f + 100f / 1000f * 65535f * 3f, high.x, 0.05f)
    }

    @Test
    fun cursorAccumulatorClampsToPointerRange() {
        val right = SessionCursorMath.touchpadMove(
            cursor = CursorAccumulator(),
            dxPx = 1e9f,
            dyPx = 1e9f,
            viewportWidthPx = 1000f,
            viewportHeightPx = 500f,
            sensitivityX = 1f,
            sensitivityY = 1f,
        )
        assertEquals(65535f, right.x, 0f)
        assertEquals(65535f, right.y, 0f)

        val left = SessionCursorMath.touchpadMove(
            cursor = CursorAccumulator(),
            dxPx = -1e9f,
            dyPx = -1e9f,
            viewportWidthPx = 1000f,
            viewportHeightPx = 500f,
            sensitivityX = 1f,
            sensitivityY = 1f,
        )
        assertEquals(0f, left.x, 0f)
        assertEquals(0f, left.y, 0f)
    }

    @Test
    fun invalidViewportAndDeltasReturnSameCursor() {
        val cursor = CursorAccumulator(20000f, 30000f)
        val zeroView = SessionCursorMath.touchpadMove(cursor, 10f, 10f, 0f, 500f, 1f, 1f)
        assertEquals(cursor, zeroView)

        val invalidDelta = SessionCursorMath.touchpadMove(cursor, Float.NaN, Float.NaN, 1000f, 500f, 1f, 1f)
        assertEquals(cursor, invalidDelta)
    }

    @Test
    fun toPointRoundsAndClamps() {
        assertEquals(NormalizedPoint(11, 20), SessionCursorMath.toPoint(CursorAccumulator(10.6f, 20.4f)))
        assertEquals(NormalizedPoint(0, 65535), SessionCursorMath.toPoint(CursorAccumulator(-5f, 70000f)))
        assertEquals(
            NormalizedPoint(32767, 32767),
            SessionCursorMath.toPoint(CursorAccumulator(Float.NaN, Float.NaN)),
        )
    }

    @Test
    fun absolutePointMapsThroughZoomViewport() {
        val fit = FitRect(0f, 0f, 500f, 500f)
        val state = ViewportState(2f, 150f, 150f)
        val point = SessionCursorMath.absolutePoint(fit, 500f, 500f, state, 100f, 100f)
        assertEquals(NormalizedPoint(13107, 13107), point)

        val center = SessionCursorMath.absolutePoint(fit, 500f, 500f, state, 500f, 500f)
        assertEquals(NormalizedPoint(39321, 39321), center)
    }

    @Test
    fun fromPointSyncsTouchpadAccumulator() {
        val cursor = SessionCursorMath.fromPoint(NormalizedPoint(39321, 13107))
        assertEquals(39321f, cursor.x, 0f)
        assertEquals(13107f, cursor.y, 0f)

        val clamped = SessionCursorMath.fromPoint(NormalizedPoint(70000, -5))
        assertEquals(65535f, clamped.x, 0f)
        assertEquals(0f, clamped.y, 0f)

        val resumed = SessionCursorMath.touchpadMove(
            cursor = cursor,
            dxPx = 0f,
            dyPx = 0f,
            viewportWidthPx = 1000f,
            viewportHeightPx = 500f,
            sensitivityX = 1f,
            sensitivityY = 1f,
        )
        assertEquals(cursor, resumed)
    }

    @Test
    fun absolutePointUsesLetterboxedFitRect() {
        val fit = SessionViewport.fitRect(1920, 1080, 1000f, 600f)!!
        val point = SessionCursorMath.absolutePoint(fit, 1000f, 600f, ViewportState(), 250f, 300f)
        assertEquals(16384, point.x)
        assertEquals(32768, point.y)
    }
}
