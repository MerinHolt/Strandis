package dev.strandis.controller.ui

import dev.strandis.controller.data.ControlMode
import dev.strandis.controller.data.ControlSettings
import dev.strandis.controller.data.HistoryEntry
import dev.strandis.controller.data.SavedHost
import dev.strandis.controller.data.SavedHostsDocument
import dev.strandis.controller.data.withControl
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class ControlSettingsTest {
    private val json = Json {
        ignoreUnknownKeys = true
        encodeDefaults = true
    }

    @Test
    fun defaultsUseTouchpadAndUnitSensitivity() {
        val settings = ControlSettings()
        assertEquals(ControlMode.TOUCHPAD, settings.mode)
        assertEquals(1f, settings.sensitivityX, 0f)
        assertEquals(1f, settings.sensitivityY, 0f)
    }

    @Test
    fun sanitizeClampsBothAxesAndKeepsMode() {
        val raw = ControlSettings(
            mode = ControlMode.ABSOLUTE,
            sensitivityX = 0.01f,
            sensitivityY = 99f,
        )
        val clean = raw.sanitized()
        assertEquals(ControlMode.ABSOLUTE, clean.mode)
        assertEquals(ControlSettings.MIN_SENSITIVITY, clean.sensitivityX, 0f)
        assertEquals(ControlSettings.MAX_SENSITIVITY, clean.sensitivityY, 0f)
    }

    @Test
    fun sanitizeReplacesNonFiniteWithDefault() {
        assertEquals(1f, ControlSettings.sanitizeSensitivity(Float.NaN), 0f)
        assertEquals(1f, ControlSettings.sanitizeSensitivity(Float.POSITIVE_INFINITY), 0f)
        assertEquals(1f, ControlSettings.sanitizeSensitivity(Float.NEGATIVE_INFINITY), 0f)
    }

    @Test
    fun sanitizeKeepsValuesInsideRange() {
        assertEquals(0.2f, ControlSettings.sanitizeSensitivity(0.2f), 0f)
        assertEquals(3f, ControlSettings.sanitizeSensitivity(3f), 0f)
        assertEquals(1.75f, ControlSettings.sanitizeSensitivity(1.75f), 0f)
    }

    @Test
    fun legacyDocumentWithoutControlFieldDecodesDefaults() {
        val document = json.decodeFromString<SavedHostsDocument>("""{"hosts":[],"history":[]}""")
        assertTrue(document.hosts.isEmpty())
        assertTrue(document.history.isEmpty())
        assertEquals(ControlSettings(), document.control)
    }

    @Test
    fun legacyDocumentWithHostStillDecodesControlDefaults() {
        val raw = """
            {
              "hosts": [{
                "id": "host-1",
                "label": "PC",
                "host": "192.168.1.10",
                "port": 4747,
                "pin": "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
                "safetyCode": "ABCD-EFGH-IJKL-MNOP",
                "lastConnectedAt": 1000
              }],
              "history": [{
                "id": "h-1",
                "host": "192.168.1.10",
                "port": 4747,
                "at": 1000,
                "result": "connected"
              }]
            }
        """.trimIndent()
        val document = json.decodeFromString<SavedHostsDocument>(raw)
        assertEquals(1, document.hosts.size)
        assertEquals(1, document.history.size)
        assertEquals(ControlSettings(), document.control)
    }

    @Test
    fun documentWithControlRoundTrips() {
        val original = SavedHostsDocument(
            control = ControlSettings(
                mode = ControlMode.ABSOLUTE,
                sensitivityX = 2.5f,
                sensitivityY = 0.5f,
            ),
        )
        val encoded = json.encodeToString(original)
        val decoded = json.decodeFromString<SavedHostsDocument>(encoded)
        assertEquals(original.control, decoded.control)
    }

    @Test
    fun withControlPreservesHostsAndHistory() {
        val pin = "0123456789abcdef".repeat(4)
        val host = SavedHost(
            id = "host-1",
            label = "PC",
            host = "192.168.1.10",
            port = 4747,
            pin = pin,
            safetyCode = "ABCD-EFGH-IJKL-MNOP",
            lastConnectedAt = 1000,
        )
        val entry = HistoryEntry(
            id = "h-1",
            host = "192.168.1.10",
            port = 4747,
            at = 2000,
            result = "connected",
        )
        val document = SavedHostsDocument(hosts = listOf(host), history = listOf(entry))
        val updated = document.withControl(ControlSettings(mode = ControlMode.ABSOLUTE, sensitivityX = 9f))
        assertEquals(listOf(host), updated.hosts)
        assertEquals(listOf(entry), updated.history)
        assertEquals(ControlMode.ABSOLUTE, updated.control.mode)
        assertEquals(ControlSettings.MAX_SENSITIVITY, updated.control.sensitivityX, 0f)
    }

    @Test
    fun decodedControlValuesCanBeSanitized() {
        val raw = """
            {"hosts":[],"history":[],"control":{"mode":"ABSOLUTE","sensitivityX":99.0,"sensitivityY":0.01}}
        """.trimIndent()
        val document = json.decodeFromString<SavedHostsDocument>(raw)
        val clean = document.control.sanitized()
        assertEquals(ControlMode.ABSOLUTE, clean.mode)
        assertEquals(3f, clean.sensitivityX, 0f)
        assertEquals(0.2f, clean.sensitivityY, 0f)
    }
}
