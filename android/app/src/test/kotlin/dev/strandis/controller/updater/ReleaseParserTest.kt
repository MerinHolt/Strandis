package dev.strandis.controller.updater

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ReleaseParserTest {
    private val hash = "b".repeat(64)
    private val otherHash = "c".repeat(64)

    @Test
    fun parsesReleaseFields() {
        val payload = releaseJson(
            tag = "v0.2.0",
            assets = """
                {
                  "name": "Strandis-0.2.0.apk",
                  "browser_download_url": "https://github.com/MerinHolt/Strandis/releases/download/v0.2.0/Strandis-0.2.0.apk",
                  "size": 12345678,
                  "digest": "sha256:$hash"
                }
            """.trimIndent(),
        )
        val release = ReleaseParser.parseRelease(payload)
        assertEquals(SemVer(0, 2, 0), release.version)
        assertEquals("Bug fixes", release.notes)
        assertEquals("2026-12-29T10:00:00Z", release.publishedAt)
        assertEquals(1, release.assets.size)
        val asset = release.assets.single()
        assertEquals("Strandis-0.2.0.apk", asset.name)
        assertEquals(12_345_678L, asset.sizeBytes)
        assertEquals("sha256:$hash", asset.digest)
        assertTrue(asset.downloadUrl.startsWith("https://"))
    }

    @Test
    fun rejectsMalformedTag() {
        assertFailure(UpdateFailureReason.VersionMalformed) {
            ReleaseParser.parseRelease(releaseJson(tag = "latest", assets = ""))
        }
        assertFailure(UpdateFailureReason.VersionMalformed) {
            ReleaseParser.parseRelease(releaseJson(tag = "v0.2", assets = ""))
        }
    }

    @Test
    fun rejectsMissingTag() {
        val payload = """{"name":"Release","assets":[]}"""
        assertFailure(UpdateFailureReason.VersionMalformed) {
            ReleaseParser.parseRelease(payload)
        }
    }

    @Test
    fun rejectsInvalidJson() {
        assertFailure(UpdateFailureReason.InvalidResponse) {
            ReleaseParser.parseRelease("not json")
        }
        assertFailure(UpdateFailureReason.InvalidResponse) {
            ReleaseParser.parseRelease("[]")
        }
        assertFailure(UpdateFailureReason.InvalidResponse) {
            ReleaseParser.parseRelease("{\"tag_name\": 123}")
        }
    }

    @Test
    fun selectsExactVersionApkAmongOtherAssets() {
        val release = ReleaseParser.parseRelease(
            releaseJson(
                tag = "v0.2.0",
                assets = """
                    {"name":"other.apk","browser_download_url":"https://example.test/other.apk","size":10},
                    {"name":"Strandis-0.2.0.apk","browser_download_url":"https://example.test/Strandis-0.2.0.apk","size":20},
                    {"name":"Strandis-0.2.0.apk.sha256","browser_download_url":"https://example.test/Strandis-0.2.0.apk.sha256","size":70}
                """.trimIndent(),
            ),
        )
        val selected = ReleaseParser.selectApkAsset(release)
        assertEquals("Strandis-0.2.0.apk", selected.name)
    }

    @Test
    fun rejectsReleaseWithOnlyDebugUnsignedAndWaveAssets() {
        val release = ReleaseParser.parseRelease(
            releaseJson(
                tag = "v0.2.0",
                assets = """
                    {"name":"Strandis-0.2.0-debug.apk","browser_download_url":"https://example.test/debug.apk","size":1},
                    {"name":"Strandis-0.2.0-unsigned.apk","browser_download_url":"https://example.test/unsigned.apk","size":3},
                    {"name":"Strandis-0.2.0-wave1.apk","browser_download_url":"https://example.test/wave.apk","size":4}
                """.trimIndent(),
            ),
        )
        assertFailure(UpdateFailureReason.NoApkAsset) {
            ReleaseParser.selectApkAsset(release)
        }
    }

    @Test
    fun rejectsDifferentVersionApkAsset() {
        val release = ReleaseParser.parseRelease(
            releaseJson(
                tag = "v0.2.0",
                assets = """
                    {"name":"Strandis-0.3.0.apk","browser_download_url":"https://example.test/newer.apk","size":1},
                    {"name":"Strandis-build-42.apk","browser_download_url":"https://example.test/42.apk","size":2}
                """.trimIndent(),
            ),
        )
        assertFailure(UpdateFailureReason.NoApkAsset) {
            ReleaseParser.selectApkAsset(release)
        }
    }

    @Test
    fun rejectsWaveOnlyApkAsset() {
        val release = ReleaseParser.parseRelease(
            releaseJson(
                tag = "v0.2.0",
                assets = """{"name":"Strandis-0.2.0-wave1.apk","browser_download_url":"https://example.test/wave.apk","size":1}""",
            ),
        )
        assertFailure(UpdateFailureReason.NoApkAsset) {
            ReleaseParser.selectApkAsset(release)
        }
    }

    @Test
    fun rejectsExactVersionAssetWithPlainHttpUrl() {
        val release = ReleaseParser.parseRelease(
            releaseJson(
                tag = "v0.2.0",
                assets = """{"name":"Strandis-0.2.0.apk","browser_download_url":"http://example.test/app.apk","size":1}""",
            ),
        )
        assertFailure(UpdateFailureReason.NoApkAsset) {
            ReleaseParser.selectApkAsset(release)
        }
    }

    @Test
    fun rejectsMissingAssets() {
        val noAssets = ReleaseParser.parseRelease(releaseJson(tag = "v0.2.0", assets = ""))
        assertFailure(UpdateFailureReason.NoApkAsset) {
            ReleaseParser.selectApkAsset(noAssets)
        }
    }

    @Test
    fun ignoresNonMatchingCaseAssetName() {
        val release = ReleaseParser.parseRelease(
            releaseJson(
                tag = "v0.2.0",
                assets = """{"name":"strandis-0.2.0.apk","browser_download_url":"https://example.test/app.apk","size":1}""",
            ),
        )
        assertFailure(UpdateFailureReason.NoApkAsset) {
            ReleaseParser.selectApkAsset(release)
        }
    }

    @Test
    fun findsMatchingHttpsSidecar() {
        val release = ReleaseParser.parseRelease(
            releaseJson(
                tag = "v0.2.0",
                assets = """
                    {"name":"Strandis-0.2.0.apk","browser_download_url":"https://example.test/app.apk","size":1},
                    {"name":"Strandis-0.2.0.apk.sha256","browser_download_url":"https://example.test/app.apk.sha256","size":70},
                    {"name":"notes.txt","browser_download_url":"https://example.test/notes.txt","size":5}
                """.trimIndent(),
            ),
        )
        val apk = ReleaseParser.selectApkAsset(release)
        val sidecar = ReleaseParser.findSidecar(release, apk)
        assertEquals("Strandis-0.2.0.apk.sha256", sidecar?.name)
    }

    @Test
    fun ignoresSidecarWithDifferentCaseName() {
        val release = ReleaseParser.parseRelease(
            releaseJson(
                tag = "v0.2.0",
                assets = """
                    {"name":"Strandis-0.2.0.apk","browser_download_url":"https://example.test/app.apk","size":1},
                    {"name":"strandis-0.2.0.apk.sha256","browser_download_url":"https://example.test/app.apk.sha256","size":70}
                """.trimIndent(),
            ),
        )
        val apk = ReleaseParser.selectApkAsset(release)
        assertNull(ReleaseParser.findSidecar(release, apk))
    }

    @Test
    fun ignoresSidecarWithoutHttps() {
        val release = ReleaseParser.parseRelease(
            releaseJson(
                tag = "v0.2.0",
                assets = """
                    {"name":"Strandis-0.2.0.apk","browser_download_url":"https://example.test/app.apk","size":1},
                    {"name":"Strandis-0.2.0.apk.sha256","browser_download_url":"http://example.test/app.apk.sha256","size":70}
                """.trimIndent(),
            ),
        )
        val apk = ReleaseParser.selectApkAsset(release)
        assertNull(ReleaseParser.findSidecar(release, apk))
    }

    @Test
    fun digestAndSidecarYieldSameFormatHash() {
        val digestHash = Checksums.parseDigest("sha256:$hash")
        val sidecarHash = Checksums.parseSidecar("$otherHash  Strandis-0.2.0.apk", "Strandis-0.2.0.apk")
        assertEquals(hash, digestHash)
        assertEquals(otherHash, sidecarHash)
    }

    private fun releaseJson(tag: String, assets: String): String {
        val assetBlock = if (assets.isBlank()) "[]" else "[\n$assets\n]"
        return """
            {
              "tag_name": "$tag",
              "name": "Strandis $tag",
              "body": "Bug fixes",
              "published_at": "2026-12-29T10:00:00Z",
              "assets": $assetBlock
            }
        """.trimIndent()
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
