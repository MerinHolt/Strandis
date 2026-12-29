package dev.strandis.controller.session

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class InputPipelineTest {
    private fun utf8Size(text: String): Int = text.toByteArray(Charsets.UTF_8).size

    @Test
    fun emptyTextProducesNoParts() {
        assertEquals(emptyList<String>(), InputPipeline.splitText(""))
    }

    @Test
    fun shortTextStaysSinglePart() {
        val text = "hello world"
        assertEquals(listOf(text), InputPipeline.splitText(text))
    }

    @Test
    fun exactLimitStaysSinglePart() {
        val text = "a".repeat(1024)
        assertEquals(listOf(text), InputPipeline.splitText(text))
    }

    @Test
    fun asciiSplitsAtByteBoundary() {
        val text = "a".repeat(1500)
        val parts = InputPipeline.splitText(text)
        assertEquals(2, parts.size)
        assertEquals(1024, utf8Size(parts[0]))
        assertEquals(476, utf8Size(parts[1]))
        assertEquals(text, parts.joinToString(""))
    }

    @Test
    fun cyrillicSplitsOnScalarBoundary() {
        val text = "\u0436".repeat(600)
        val parts = InputPipeline.splitText(text)
        assertEquals(1024, utf8Size(parts[0]))
        assertTrue(parts.all { utf8Size(it) <= 1024 })
        assertEquals(text, parts.joinToString(""))
    }

    @Test
    fun surrogatePairsAreNeverSplit() {
        val emoji = "\uD83D\uDE00"
        val text = emoji.repeat(300)
        val parts = InputPipeline.splitText(text)
        assertTrue(parts.size >= 2)
        for (part in parts) {
            assertTrue(utf8Size(part) <= 1024)
            assertEquals(0, part.toByteArray(Charsets.UTF_8).size % 4)
            for (index in part.indices) {
                val ch = part[index]
                if (Character.isHighSurrogate(ch)) {
                    assertTrue(index + 1 < part.length)
                    assertTrue(Character.isLowSurrogate(part[index + 1]))
                }
                if (Character.isLowSurrogate(ch)) {
                    assertTrue(index > 0)
                    assertTrue(Character.isHighSurrogate(part[index - 1]))
                }
            }
        }
        assertEquals(text, parts.joinToString(""))
    }

    @Test
    fun longMixedTextRoundTrips() {
        val text = "\u041F\u0440\u0438\u0432\u0435\u0442, \u043C\u0438\u0440! 12345 \u2014 \u0442\u0435\u0441\u0442 \u044D\u043A\u0440\u0430\u043D\u0430. ".repeat(120)
        val parts = InputPipeline.splitText(text)
        assertTrue(parts.isNotEmpty())
        assertTrue(parts.all { it.isNotEmpty() && utf8Size(it) <= 1024 })
        assertEquals(text, parts.joinToString(""))
    }
}
