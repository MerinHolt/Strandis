package dev.strandis.controller.updater

import java.io.File
import java.io.FileOutputStream
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Test

class ChecksumsTest {
    private val hash = "a".repeat(64)
    private val hashUpper = "A".repeat(64)
    private val apkName = "Strandis-0.2.0.apk"

    @Test
    fun normalizesValidHex() {
        assertEquals(hash, Checksums.normalizeSha256Hex(hashUpper))
        assertEquals(hash, Checksums.normalizeSha256Hex("  $hash  "))
    }

    @Test
    fun rejectsInvalidHex() {
        assertNull(Checksums.normalizeSha256Hex("a".repeat(63)))
        assertNull(Checksums.normalizeSha256Hex("a".repeat(65)))
        assertNull(Checksums.normalizeSha256Hex("g".repeat(64)))
        assertNull(Checksums.normalizeSha256Hex(""))
    }

    @Test
    fun parseDigestUsesSha256Prefix() {
        assertEquals(hash, Checksums.parseDigest("sha256:$hashUpper"))
        assertEquals(hash, Checksums.parseDigest("SHA256:$hash"))
    }

    @Test
    fun parseDigestIgnoresAbsentOrOtherAlgorithms() {
        assertNull(Checksums.parseDigest(null))
        assertNull(Checksums.parseDigest(""))
        assertNull(Checksums.parseDigest("sha512:$hash"))
    }

    @Test
    fun parseDigestFailsClosedOnMalformedSha256() {
        assertFailure(UpdateFailureReason.ChecksumFormat) {
            Checksums.parseDigest("sha256:abc")
        }
    }

    @Test
    fun parsesStandardSidecar() {
        assertEquals(hash, Checksums.parseSidecar("$hash  $apkName\n", apkName))
        assertEquals(hash, Checksums.parseSidecar("$hash  $apkName", apkName))
        assertEquals(hash, Checksums.parseSidecar("$hash  $apkName\r\n", apkName))
        assertEquals(hash, Checksums.parseSidecar("$hash\t$apkName", apkName))
    }

    @Test
    fun parsesBinaryMarkerSidecar() {
        assertEquals(hash, Checksums.parseSidecar("$hash *$apkName", apkName))
        assertEquals(hash, Checksums.parseSidecar("$hash *$apkName\r\n", apkName))
        assertEquals(hash, Checksums.parseSidecar("$hash  *$apkName\n", apkName))
    }

    @Test
    fun normalizesUppercaseDigestAndTrimsFilename() {
        assertEquals(hash, Checksums.parseSidecar("$hashUpper  $apkName  ", apkName))
    }

    @Test
    fun rejectsWrongFilename() {
        assertFailure(UpdateFailureReason.ChecksumFormat) {
            Checksums.parseSidecar("$hash  Strandis-0.3.0.apk", apkName)
        }
        assertFailure(UpdateFailureReason.ChecksumFormat) {
            Checksums.parseSidecar("$hash  Strandis-0.2.0-debug.apk", apkName)
        }
        assertFailure(UpdateFailureReason.ChecksumFormat) {
            Checksums.parseSidecar("$hash  $apkName extra", apkName)
        }
    }

    @Test
    fun rejectsExtraLines() {
        val twoLines = "$hash  $apkName\n$hash  $apkName\n"
        assertFailure(UpdateFailureReason.ChecksumFormat) {
            Checksums.parseSidecar(twoLines, apkName)
        }
        assertFailure(UpdateFailureReason.ChecksumFormat) {
            Checksums.parseSidecar("$hash  $apkName\n\n", apkName)
        }
        assertFailure(UpdateFailureReason.ChecksumFormat) {
            Checksums.parseSidecar("\n$hash  $apkName\n", apkName)
        }
    }

    @Test
    fun rejectsHashOnlyLine() {
        assertFailure(UpdateFailureReason.ChecksumFormat) {
            Checksums.parseSidecar(hash, apkName)
        }
        assertFailure(UpdateFailureReason.ChecksumFormat) {
            Checksums.parseSidecar("$hash\n", apkName)
        }
        assertFailure(UpdateFailureReason.ChecksumFormat) {
            Checksums.parseSidecar("$hash  ", apkName)
        }
    }

    @Test
    fun rejectsGarbageAndReorderedTokens() {
        assertFailure(UpdateFailureReason.ChecksumFormat) {
            Checksums.parseSidecar("garbage $hash  $apkName", apkName)
        }
        assertFailure(UpdateFailureReason.ChecksumFormat) {
            Checksums.parseSidecar("$apkName $hash", apkName)
        }
        assertFailure(UpdateFailureReason.ChecksumFormat) {
            Checksums.parseSidecar("${hash}foo  $apkName", apkName)
        }
        assertFailure(UpdateFailureReason.ChecksumFormat) {
            Checksums.parseSidecar("", apkName)
        }
        assertFailure(UpdateFailureReason.ChecksumFormat) {
            Checksums.parseSidecar("$hash  ", apkName)
        }
    }

    @Test
    fun rejectsShortHashAndOversizedPayload() {
        assertFailure(UpdateFailureReason.ChecksumFormat) {
            Checksums.parseSidecar("${"a".repeat(63)}  $apkName", apkName)
        }
        val oversized = "$hash  $apkName" + " ".repeat(5000)
        assertFailure(UpdateFailureReason.ChecksumFormat) {
            Checksums.parseSidecar(oversized, apkName)
        }
    }

    @Test
    fun hashesFileSha256AndDetectsMismatch() {
        val file = File.createTempFile("strandis-sha256", ".bin")
        try {
            FileOutputStream(file).use { output -> output.write("abc".toByteArray()) }
            val actual = Checksums.sha256HexFile(file)
            assertEquals(
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
                actual,
            )
            assertNotEquals(actual, "b".repeat(64))
            assertNull(Checksums.normalizeSha256Hex("not-a-hash"))
        } finally {
            file.delete()
        }
    }

    private fun assertFailure(expected: UpdateFailureReason, block: () -> Unit) {
        try {
            block()
        } catch (error: UpdateException) {
            assertEquals(expected, error.reason)
            return
        }
        throw AssertionError("Expected UpdateException with $expected")
    }
}
