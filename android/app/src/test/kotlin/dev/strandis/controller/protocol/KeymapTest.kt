package dev.strandis.controller.protocol

import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class KeymapTest {
    private val doc = Fixtures.jsonObject("keymap.json")

    @Test
    fun keymapMatchesGoldenTable() {
        val keys = doc["keys"] as JsonArray
        assertEquals(87, keys.size)
        assertEquals(87, doc["count"]!!.jsonPrimitive.int)
        assertEquals(87, Keymap.CODES.size)
        val fixtureCodes = keys.map { it.jsonObject["code"]!!.jsonPrimitive.content }.toSet()
        assertEquals("fixture keymap set", fixtureCodes, Keymap.CODE_SET)
        assertEquals("keymap ordering duplicates", 87, Keymap.CODES.toSet().size)
    }

    @Test
    fun modifierAndSupportedChecks() {
        assertTrue(Keymap.isSupported("KeyA"))
        assertTrue(Keymap.isSupported("Pause"))
        assertTrue(Keymap.isSupported("PrintScreen"))
        assertTrue(Keymap.isSupported("MetaRight"))
        assertTrue(!Keymap.isSupported("KeyAB"))
        assertTrue(!Keymap.isSupported("Unidentified"))
        assertTrue(Keymap.isModifier("ControlLeft"))
        assertTrue(Keymap.isModifier("ShiftRight"))
        assertTrue(Keymap.isModifier("AltLeft"))
        assertTrue(Keymap.isModifier("MetaRight"))
        assertTrue(!Keymap.isModifier("KeyA"))
        assertTrue("ControlLeft" in Keymap.TEXT_BLOCKING_CODES)
        assertTrue("AltRight" in Keymap.TEXT_BLOCKING_CODES)
        assertTrue("MetaLeft" in Keymap.TEXT_BLOCKING_CODES)
        assertTrue("ShiftLeft" !in Keymap.TEXT_BLOCKING_CODES)
    }
}
