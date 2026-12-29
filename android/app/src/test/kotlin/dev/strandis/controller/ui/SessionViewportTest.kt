package dev.strandis.controller.ui

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

class SessionViewportTest {
    private val fit500 = FitRect(0f, 0f, 500f, 500f)

    @Test
    fun fitRectCentersLetterboxedImage() {
        val rect = SessionViewport.fitRect(1920, 1080, 1000f, 600f)
        assertNotNull(rect)
        val value = rect!!
        assertEquals(0f, value.left, 0.01f)
        assertEquals(18.75f, value.top, 0.01f)
        assertEquals(1000f, value.width, 0.01f)
        assertEquals(562.5f, value.height, 0.01f)
    }

    @Test
    fun fitRectRejectsInvalidSizes() {
        assertNull(SessionViewport.fitRect(0, 1080, 1000f, 600f))
        assertNull(SessionViewport.fitRect(1920, 1080, 0f, 600f))
        assertNull(SessionViewport.fitRect(1920, 1080, 1000f, -1f))
    }

    @Test
    fun clampScaleEnforcesRangeAndFinite() {
        assertEquals(1f, SessionViewport.clampScale(0.25f), 0f)
        assertEquals(5f, SessionViewport.clampScale(12f), 0f)
        assertEquals(1f, SessionViewport.clampScale(Float.NaN), 0f)
        assertEquals(2.5f, SessionViewport.clampScale(2.5f), 0f)
    }

    @Test
    fun zoomKeepsFocalPointStable() {
        val start = ViewportState()
        val zoomed = SessionViewport.zoom(fit500, 500f, 500f, start, 2f, 100f, 100f)
        assertEquals(2f, zoomed.scale, 0.001f)
        assertEquals(150f, zoomed.panX, 0.01f)
        assertEquals(150f, zoomed.panY, 0.01f)

        val before = SessionViewport.inverseNormalize(fit500, 500f, 500f, start, 100f, 100f)
        val after = SessionViewport.inverseNormalize(fit500, 500f, 500f, zoomed, 100f, 100f)
        assertEquals(13107, before.x)
        assertEquals(13107, before.y)
        assertEquals(before, after)
    }

    @Test
    fun zoomClampsToMinAndMaxScale() {
        val maxed = SessionViewport.zoom(fit500, 500f, 500f, ViewportState(), 10f, 250f, 250f)
        assertEquals(5f, maxed.scale, 0f)

        val minned = SessionViewport.zoom(fit500, 500f, 500f, maxed, 0.1f, 250f, 250f)
        assertEquals(1f, minned.scale, 0f)
        assertEquals(0f, minned.panX, 0f)
        assertEquals(0f, minned.panY, 0f)
    }

    @Test
    fun panClampsToImageBounds() {
        val state = ViewportState(2f, 150f, 150f)
        val far = SessionViewport.pan(fit500, 500f, 500f, state, 1000f, 1000f)
        assertEquals(250f, far.panX, 0.01f)
        assertEquals(250f, far.panY, 0.01f)

        val back = SessionViewport.pan(fit500, 500f, 500f, far, -5000f, -5000f)
        assertEquals(-250f, back.panX, 0.01f)
        assertEquals(-250f, back.panY, 0.01f)
    }

    @Test
    fun panIsIgnoredAtScaleOne() {
        val state = SessionViewport.pan(fit500, 500f, 500f, ViewportState(), 120f, -80f)
        assertEquals(1f, state.scale, 0f)
        assertEquals(0f, state.panX, 0f)
        assertEquals(0f, state.panY, 0f)
    }

    @Test
    fun displayRectAppliesZoomAndPan() {
        val rect = SessionViewport.displayRect(fit500, 500f, 500f, ViewportState(2f, 150f, 150f))
        assertEquals(-100f, rect.left, 0.01f)
        assertEquals(-100f, rect.top, 0.01f)
        assertEquals(1000f, rect.width, 0.01f)
        assertEquals(1000f, rect.height, 0.01f)

        val identity = SessionViewport.displayRect(fit500, 500f, 500f, ViewportState())
        assertEquals(0f, identity.left, 0f)
        assertEquals(0f, identity.top, 0f)
        assertEquals(500f, identity.width, 0f)
        assertEquals(500f, identity.height, 0f)
    }

    @Test
    fun inverseNormalizeMapsThroughZoomAndPan() {
        val state = ViewportState(2f, 150f, 150f)
        val center = SessionViewport.inverseNormalize(fit500, 500f, 500f, state, 100f, 100f)
        assertEquals(13107, center.x)
        assertEquals(13107, center.y)

        val shifted = SessionViewport.inverseNormalize(fit500, 500f, 500f, state, 500f, 500f)
        assertEquals(39321, shifted.x)
        assertEquals(39321, shifted.y)
    }

    @Test
    fun inverseNormalizeClampsOutsideAndHandlesNonFinite() {
        val state = ViewportState(2f, 150f, 150f)
        assertEquals(NormalizedPoint(0, 0), SessionViewport.inverseNormalize(fit500, 500f, 500f, state, -500f, -500f))
        assertEquals(
            NormalizedPoint(65535, 65535),
            SessionViewport.inverseNormalize(fit500, 500f, 500f, state, 3000f, 3000f),
        )
        val partial = SessionViewport.inverseNormalize(fit500, 500f, 500f, state, Float.NaN, 250f)
        assertEquals(CENTER_POINTER, partial.x)
        assertEquals(22937, partial.y)
    }

    @Test
    fun clampViewportHandlesNonFiniteAndMissingFit() {
        val cleaned = SessionViewport.clampViewport(
            ViewportState(2f, Float.NaN, Float.POSITIVE_INFINITY),
            fit500,
            500f,
            500f,
        )
        assertEquals(ViewportState(2f, 0f, 0f), cleaned)

        val noFit = SessionViewport.clampViewport(ViewportState(9f, 20f, 30f), null, 500f, 500f)
        assertEquals(ViewportState(5f, 0f, 0f), noFit)
    }

    @Test
    fun resetReturnsIdentityViewport() {
        assertEquals(ViewportState(1f, 0f, 0f), SessionViewport.reset())
    }
}
