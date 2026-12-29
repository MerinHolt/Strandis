package dev.strandis.controller.protocol

import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SafetyCodeTest {
    private val doc = Fixtures.jsonObject("golden/safety_codes.json")

    @Test
    fun safetyCodesMatchGoldenVectors() {
        val vectors = doc["vectors"] as JsonArray
        assertEquals(4, vectors.size)
        for (element in vectors) {
            val entry = element.jsonObject
            val fingerprint = entry["fingerprint"]!!.jsonPrimitive.content
            val safetyCode = entry["safetyCode"]!!.jsonPrimitive.content
            assertEquals("${entry["name"]}: valid pin", SafetyCode.isValidPin(fingerprint), true)
            assertEquals("${entry["name"]}: safety code", safetyCode, SafetyCode.fromFingerprintHex(fingerprint))
            val pinBytes = SafetyCode.parsePin(fingerprint)!!
            assertEquals(32, pinBytes.size)
            assertEquals(
                "${entry["name"]}: fingerprint roundtrip",
                fingerprint,
                SafetyCode.fingerprintHex(pinBytes),
            )
        }
    }

    @Test
    fun invalidPinsRejected() {
        assertFalse(SafetyCode.isValidPin(""))
        assertFalse(SafetyCode.isValidPin("a".repeat(63)))
        assertFalse(SafetyCode.isValidPin("a".repeat(65)))
        assertFalse(SafetyCode.isValidPin("A".repeat(64)))
        assertFalse(SafetyCode.isValidPin("g".repeat(64)))
        assertEquals(null, SafetyCode.parsePin("0123"))
    }

    @Test
    fun constantTimeCompare() {
        val a = ByteArray(32) { it.toByte() }
        val b = a.copyOf()
        assertTrue(SafetyCode.constantTimeEquals(a, b))
        b[31] = (b[31].toInt() xor 1).toByte()
        assertFalse(SafetyCode.constantTimeEquals(a, b))
        assertFalse(SafetyCode.constantTimeEquals(a, ByteArray(31)))
        val der = "leaf-der".toByteArray(Charsets.UTF_8)
        val pin = SafetyCode.sha256(der)
        assertTrue(SafetyCode.pinMatches(pin, der))
        assertFalse(SafetyCode.pinMatches(ByteArray(32), der))
    }
}
