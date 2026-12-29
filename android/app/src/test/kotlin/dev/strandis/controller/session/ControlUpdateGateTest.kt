package dev.strandis.controller.session

import dev.strandis.controller.data.ControlMode
import dev.strandis.controller.data.ControlSettings
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ControlUpdateGateTest {
    private val stored = ControlSettings(
        mode = ControlMode.ABSOLUTE,
        sensitivityX = 2f,
        sensitivityY = 0.5f,
    )

    @Test
    fun documentIsAdoptedBeforeAnyLocalEdit() {
        val gate = ControlUpdateGate()
        val adopted = gate.onDocument(stored)
        assertEquals(stored, adopted)
        assertEquals(stored, gate.current)
        assertFalse(gate.hasPendingWrite)
    }

    @Test
    fun staleDocumentIsIgnoredWhileLocalSaveIsPending() {
        val gate = ControlUpdateGate()
        gate.onDocument(stored)
        val local = ControlSettings(mode = ControlMode.TOUCHPAD, sensitivityX = 1.5f, sensitivityY = 1.5f)
        val write = gate.localUpdate(local)
        assertEquals(local, gate.current)
        assertTrue(gate.hasPendingWrite)

        assertNull(gate.onDocument(stored))
        assertEquals(local, gate.current)

        gate.onPersisted(write.version)
        assertFalse(gate.hasPendingWrite)
        assertNull(gate.onDocument(local))
        assertEquals(local, gate.current)
    }

    @Test
    fun rapidUpdatesDoNotAdoptIntermediateDocuments() {
        val gate = ControlUpdateGate()
        val first = ControlSettings(mode = ControlMode.TOUCHPAD, sensitivityX = 1.2f, sensitivityY = 1.2f)
        val second = ControlSettings(mode = ControlMode.TOUCHPAD, sensitivityX = 2.4f, sensitivityY = 2.4f)
        val writeOne = gate.localUpdate(first)
        val writeTwo = gate.localUpdate(second)

        gate.onPersisted(writeOne.version)
        assertNull(gate.onDocument(first))
        assertEquals(second, gate.current)

        gate.onPersisted(writeTwo.version)
        assertFalse(gate.hasPendingWrite)
        assertNull(gate.onDocument(second))
        assertEquals(second, gate.current)
    }

    @Test
    fun staleDocumentAfterSaveCompletesIsIgnored() {
        val gate = ControlUpdateGate()
        gate.onDocument(stored)
        val local = ControlSettings(mode = ControlMode.TOUCHPAD, sensitivityX = 1.4f, sensitivityY = 2.2f)
        val write = gate.localUpdate(local)
        gate.onPersisted(write.version)
        assertFalse(gate.hasPendingWrite)

        // A pre-save document emission queued before the save landed must not revert settings.
        assertNull(gate.onDocument(stored))
        assertEquals(local, gate.current)
    }

    @Test
    fun failedSaveKeepsLocalValueAgainstStaleDocuments() {
        val gate = ControlUpdateGate()
        gate.onDocument(stored)
        val local = ControlSettings(mode = ControlMode.ABSOLUTE, sensitivityX = 0.4f, sensitivityY = 2.8f)
        gate.localUpdate(local)

        assertNull(gate.onDocument(stored))
        assertEquals(local, gate.current)
        assertTrue(gate.hasPendingWrite)
    }

    @Test
    fun localUpdateIsSanitized() {
        val gate = ControlUpdateGate()
        val write = gate.localUpdate(
            ControlSettings(mode = ControlMode.ABSOLUTE, sensitivityX = 99f, sensitivityY = 0.01f),
        )
        assertEquals(ControlSettings.MIN_SENSITIVITY, write.settings.sensitivityY, 0f)
        assertEquals(3f, write.settings.sensitivityX, 0f)
        assertEquals(ControlMode.ABSOLUTE, write.settings.mode)
    }
}
