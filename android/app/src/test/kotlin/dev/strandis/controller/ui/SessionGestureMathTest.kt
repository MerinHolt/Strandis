package dev.strandis.controller.ui

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SessionGestureMathTest {
    @Test
    fun closeStartSpanDoesNotJumpToMaxZoom() {
        val gesture = TwoFingerGesture()
        gesture.onFrame(100f, 100f, 2f, 1f, true)
        var last = gesture.onFrame(100f, 100f, 4f, 1f, true)
        assertNull(last.targetScale)
        for (span in listOf(8f, 16f, 24f)) {
            last = gesture.onFrame(100f, 100f, span, 1f, true)
            assertEquals(TwoFingerMode.UNDECIDED, last.mode)
            assertNull(last.targetScale)
        }
        val entry = gesture.onFrame(100f, 100f, 28f, 1f, true)
        assertEquals(TwoFingerMode.PINCH, entry.mode)
        assertEquals(28f / 24f, entry.targetScale!!, 0.001f)

        val next = gesture.onFrame(100f, 100f, 32f, 1f, true)
        assertEquals(TwoFingerMode.PINCH, next.mode)
        assertTrue(next.targetScale!! > entry.targetScale!!)
        assertEquals(32f / 24f, next.targetScale!!, 0.001f)
        assertTrue(next.targetScale!! < 1.5f)
        assertTrue(next.targetScale!! < MAX_VIEWPORT_SCALE)
    }

    @Test
    fun pinchScaleIsIncrementalAndClampedToRange() {
        val gesture = TwoFingerGesture()
        gesture.onFrame(100f, 100f, 200f, 1f, true)
        gesture.onFrame(100f, 100f, 220f, 1f, true)
        var frame = gesture.onFrame(100f, 100f, 240f, 1f, true)
        assertEquals(TwoFingerMode.PINCH, frame.mode)
        assertEquals(1.2f, frame.targetScale!!, 0.001f)
        frame = gesture.onFrame(100f, 100f, 260f, 1.2f, true)
        assertEquals(1.3f, frame.targetScale!!, 0.001f)

        repeat(20) {
            frame = gesture.onFrame(100f, 100f, 260f + (it + 1) * 40f, 5f, true)
        }
        assertEquals(MAX_VIEWPORT_SCALE, frame.targetScale!!, 0f)
        assertEquals(0, frame.wheelDeltaX)
        assertEquals(0, frame.wheelDeltaY)
    }

    @Test
    fun wheelAtOneXStartsAfterTranslationAndEmitsSteps() {
        val gesture = TwoFingerGesture()
        gesture.onFrame(100f, 100f, 300f, 1f, true)
        val decided = gesture.onFrame(112f, 100f, 300f, 1f, true)
        assertEquals(TwoFingerMode.WHEEL, decided.mode)
        assertEquals(0, decided.wheelDeltaX)
        val moveOne = gesture.onFrame(132f, 100f, 300f, 1f, true)
        assertEquals(0, moveOne.wheelDeltaX)
        val moveTwo = gesture.onFrame(152f, 100f, 300f, 1f, true)
        assertEquals(120, moveTwo.wheelDeltaX)
        assertEquals(0, moveTwo.wheelDeltaY)
        assertNull(moveTwo.targetScale)
        assertEquals(0f, moveTwo.panDx, 0f)
    }

    @Test
    fun pinchAtOneXNeverEmitsWheel() {
        val gesture = TwoFingerGesture()
        gesture.onFrame(200f, 200f, 300f, 1f, true)
        val entry = gesture.onFrame(205f, 200f, 330f, 1f, true)
        assertEquals(TwoFingerMode.PINCH, entry.mode)
        assertNotNull(entry.targetScale)
        assertEquals(0, entry.wheelDeltaX)
        val spread = gesture.onFrame(215f, 210f, 380f, 1f, true)
        assertEquals(TwoFingerMode.PINCH, spread.mode)
        assertTrue(spread.targetScale!! > 1f)
        assertEquals(0, spread.wheelDeltaX)
        assertEquals(0, spread.wheelDeltaY)
    }

    @Test
    fun zoomedGesturePansAndLocksModeAgainstMidPanPinch() {
        val gesture = TwoFingerGesture()
        gesture.onFrame(100f, 100f, 300f, 2f, true)
        val still = gesture.onFrame(100f, 100f, 310f, 2f, true)
        assertEquals(TwoFingerMode.UNDECIDED, still.mode)
        val decided = gesture.onFrame(112f, 100f, 310f, 2f, true)
        assertEquals(TwoFingerMode.PAN, decided.mode)
        assertEquals(0f, decided.panDx, 0f)

        val pan = gesture.onFrame(132f, 110f, 310f, 2f, true)
        assertEquals(TwoFingerMode.PAN, pan.mode)
        assertEquals(20f, pan.panDx, 0f)
        assertEquals(10f, pan.panDy, 0f)

        val spread = gesture.onFrame(142f, 110f, 400f, 2f, true)
        assertEquals(TwoFingerMode.PAN, spread.mode)
        assertNull(spread.targetScale)
        assertEquals(10f, spread.panDx, 0f)
    }

    @Test
    fun zoomedPinchOutWorksAfterSmallFirstSpanChange() {
        val gesture = TwoFingerGesture()
        gesture.onFrame(200f, 200f, 300f, 2f, true)
        val small = gesture.onFrame(200f, 200f, 315f, 2f, true)
        assertEquals(TwoFingerMode.UNDECIDED, small.mode)
        assertNull(small.targetScale)

        val cross = gesture.onFrame(200f, 200f, 330f, 2f, true)
        assertEquals(TwoFingerMode.PINCH, cross.mode)
        assertEquals(2.2f, cross.targetScale!!, 0.001f)
        assertTrue(cross.targetScale!! > 2f)

        val next = gesture.onFrame(200f, 200f, 360f, cross.targetScale!!, true)
        assertEquals(TwoFingerMode.PINCH, next.mode)
        assertEquals(2.4f, next.targetScale!!, 0.001f)
    }

    @Test
    fun zoomedPinchInWorksAfterSmallFirstSpanChange() {
        val gesture = TwoFingerGesture()
        gesture.onFrame(200f, 200f, 300f, 2f, true)
        val small = gesture.onFrame(200f, 200f, 285f, 2f, true)
        assertEquals(TwoFingerMode.UNDECIDED, small.mode)
        assertNull(small.targetScale)

        val cross = gesture.onFrame(200f, 200f, 270f, 2f, true)
        assertEquals(TwoFingerMode.PINCH, cross.mode)
        assertEquals(1.8f, cross.targetScale!!, 0.001f)
        assertTrue(cross.targetScale!! < 2f)

        val next = gesture.onFrame(200f, 200f, 240f, cross.targetScale!!, true)
        assertEquals(TwoFingerMode.PINCH, next.mode)
        assertEquals(1.6f, next.targetScale!!, 0.001f)
    }

    @Test
    fun pinchInAtOneXDoesNotDeadlockWheel() {
        val gesture = TwoFingerGesture()
        gesture.onFrame(200f, 200f, 300f, 1f, true)
        val pinching = gesture.onFrame(200f, 200f, 250f, 1f, true)
        assertEquals(TwoFingerMode.PINCH, pinching.mode)
        assertEquals(1f, pinching.targetScale!!, 0f)
        assertEquals(0, pinching.wheelDeltaX)

        val clamped = gesture.onFrame(200f, 200f, 200f, 1f, true)
        assertEquals(TwoFingerMode.PINCH, clamped.mode)
        assertEquals(1f, clamped.targetScale!!, 0f)
        assertEquals(0, clamped.wheelDeltaX)

        val settled = gesture.onFrame(200f, 200f, 200f, 1f, true)
        assertEquals(TwoFingerMode.WHEEL, settled.mode)
        assertEquals(0, settled.wheelDeltaX)

        gesture.onFrame(220f, 200f, 200f, 1f, true)
        val step = gesture.onFrame(240f, 200f, 200f, 1f, true)
        assertEquals(120, step.wheelDeltaX)
    }

    @Test
    fun viewOnlyAllowsPinchButNeverWheelOrPanAtOneX() {
        val drag = TwoFingerGesture()
        drag.onFrame(200f, 200f, 300f, 1f, false)
        val dragged = drag.onFrame(240f, 200f, 300f, 1f, false)
        assertEquals(TwoFingerMode.NONE, dragged.mode)
        assertEquals(0, dragged.wheelDeltaX)
        assertEquals(0, dragged.wheelDeltaY)
        assertNull(dragged.targetScale)

        val pinch = TwoFingerGesture()
        pinch.onFrame(200f, 200f, 300f, 1f, false)
        val entry = pinch.onFrame(200f, 200f, 340f, 1f, false)
        assertEquals(TwoFingerMode.PINCH, entry.mode)
        assertEquals(0, entry.wheelDeltaX)
        val zoomed = pinch.onFrame(200f, 200f, 380f, 1f, false)
        assertEquals(TwoFingerMode.PINCH, zoomed.mode)
        assertTrue(zoomed.targetScale!! > 1f)
        assertEquals(0, zoomed.wheelDeltaX)
    }

    @Test
    fun viewOnlyZoomedAllowsPinchAndTravelPan() {
        val pinch = TwoFingerGesture()
        pinch.onFrame(200f, 200f, 300f, 2f, false)
        val small = pinch.onFrame(200f, 200f, 312f, 2f, false)
        assertEquals(TwoFingerMode.UNDECIDED, small.mode)
        val entry = pinch.onFrame(200f, 200f, 340f, 2f, false)
        assertEquals(TwoFingerMode.PINCH, entry.mode)
        assertEquals(2f * 340f / 300f, entry.targetScale!!, 0.001f)

        val pan = TwoFingerGesture()
        pan.onFrame(200f, 200f, 300f, 2f, false)
        val decided = pan.onFrame(212f, 200f, 300f, 2f, false)
        assertEquals(TwoFingerMode.PAN, decided.mode)
        val move = pan.onFrame(232f, 205f, 300f, 2f, false)
        assertEquals(TwoFingerMode.PAN, move.mode)
        assertEquals(20f, move.panDx, 0f)
        assertEquals(5f, move.panDy, 0f)
    }

    @Test
    fun pointerTrackerStartsFreshWhenSecondFingerReturns() {
        val tracker = TwoFingerPointerTracker()
        assertNull(tracker.select(listOf(1L)))
        val first = tracker.select(listOf(1L, 2L))
        assertNotNull(first)
        assertEquals(1L, first!!.firstId)
        assertEquals(2L, first.secondId)
        assertTrue(first.fresh)

        val steady = tracker.select(listOf(2L, 1L, 3L))
        assertNotNull(steady)
        assertFalse(steady!!.fresh)
        assertEquals(1L, steady.firstId)
        assertEquals(2L, steady.secondId)

        assertNull(tracker.select(listOf(1L)))
        assertNull(tracker.select(listOf(1L)))
        val again = tracker.select(listOf(1L, 2L))
        assertNotNull(again)
        assertTrue(again!!.fresh)
        assertEquals(1L, again.firstId)
        assertEquals(2L, again.secondId)
    }

    @Test
    fun pointerTrackerReplacesPairWhenTrackedPointerLifts() {
        val tracker = TwoFingerPointerTracker()
        val initial = tracker.select(listOf(5L, 6L, 7L))
        assertNotNull(initial)
        assertEquals(5L, initial!!.firstId)
        assertEquals(6L, initial.secondId)
        assertTrue(initial.fresh)

        val replaced = tracker.select(listOf(6L, 7L))
        assertNotNull(replaced)
        assertTrue(replaced!!.fresh)
        assertEquals(6L, replaced.firstId)
        assertEquals(7L, replaced.secondId)

        val steady = tracker.select(listOf(7L, 6L))
        assertNotNull(steady)
        assertFalse(steady!!.fresh)
        assertEquals(6L, steady.firstId)
        assertEquals(7L, steady.secondId)
    }
}
