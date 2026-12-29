package dev.strandis.controller.updater

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SemVerTest {
    @Test
    fun parsesPlainVersion() {
        assertEquals(SemVer(1, 2, 3), SemVer.parse("1.2.3"))
    }

    @Test
    fun parsesTagWithLeadingV() {
        assertEquals(SemVer(0, 2, 0), SemVer.parse("v0.2.0"))
    }

    @Test
    fun trimsSurroundingWhitespace() {
        assertEquals(SemVer(0, 1, 0), SemVer.parse("  v0.1.0 \n"))
    }

    @Test
    fun rejectsMalformedVersions() {
        val malformed = listOf(
            "",
            "v",
            "1",
            "1.2",
            "1.2.3.4",
            "1.2.3-beta",
            "1.2.3+build",
            "v1.2",
            "a.b.c",
            "1.-2.3",
            "1.2.3 extra",
            "999999999999.1.1",
        )
        for (raw in malformed) {
            assertNull("expected rejection for '$raw'", SemVer.parse(raw))
        }
    }

    @Test
    fun comparesNumerically() {
        assertTrue(SemVer.parse("0.1.0")!! < SemVer.parse("0.2.0")!!)
        assertTrue(SemVer.parse("0.1.0")!! < SemVer.parse("0.1.1")!!)
        assertTrue(SemVer.parse("1.0.0")!! > SemVer.parse("0.999.999")!!)
        assertTrue(SemVer.parse("v0.2.0")!! > SemVer.parse("0.1.9")!!)
        assertEquals(0, SemVer.parse("0.1.0")!!.compareTo(SemVer.parse("v0.1.0")!!))
    }

    @Test
    fun rendersCanonicalString() {
        assertEquals("0.2.0", SemVer.parse("v0.2.0").toString())
    }

    @Test
    fun computesMonotonicVersionCode() {
        assertEquals(1000, versionCodeFrom(SemVer(0, 1, 0)))
        assertEquals(2000, versionCodeFrom(SemVer(0, 2, 0)))
        assertEquals(1_002_003, versionCodeFrom(SemVer(1, 2, 3)))
        assertTrue(versionCodeFrom(SemVer(0, 2, 0))!! > versionCodeFrom(SemVer(0, 1, 99))!!)
        assertTrue(versionCodeFrom(SemVer(1, 0, 0))!! > versionCodeFrom(SemVer(0, 999, 999))!!)
    }

    @Test
    fun rejectsVersionCodeOutOfRange() {
        assertNull(versionCodeFrom(SemVer(0, 0, 0)))
        assertNull(versionCodeFrom(SemVer(1, 1000, 0)))
        assertNull(versionCodeFrom(SemVer(0, 1, 1000)))
        assertNull(versionCodeFrom(SemVer(3000, 0, 0)))
    }
}
