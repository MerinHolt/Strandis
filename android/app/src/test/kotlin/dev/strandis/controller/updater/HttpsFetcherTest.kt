package dev.strandis.controller.updater

import java.net.URL
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class HttpsFetcherTest {
    @Test
    fun acceptsAllowlistedHttpsHosts() {
        val parsed = HttpsFetcher.parseHttpsUrl("https://api.github.com/repos/MerinHolt/Strandis/releases/latest")
        assertEquals("api.github.com", parsed.host)
        val uppercase = HttpsFetcher.parseHttpsUrl("HTTPS://API.GITHUB.COM/repos")
        assertTrue(uppercase.protocol.equals("https", ignoreCase = true))
        assertTrue(uppercase.host.equals("api.github.com", ignoreCase = true))
        assertEquals(443, HttpsFetcher.parseHttpsUrl("https://github.com:443/asset.apk").port)
        assertEquals("release-assets.githubusercontent.com", HttpsFetcher.parseHttpsUrl(
            "https://release-assets.githubusercontent.com/file",
        ).host)
    }

    @Test
    fun rejectsCleartextAndNonAllowlistedHosts() {
        reject("http://api.github.com/repos")
        reject("https://evil.example/repos")
        reject("https://api.github.com.evil.example/repos")
        reject("https://api.github.com./repos")
        reject("https://sub.api.github.com/repos")
        reject("https://127.0.0.1/repos")
        reject("https://[::1]/repos")
        reject("https://api.github.com@evil.example/repos")
    }

    @Test
    fun rejectsMalformedUrls() {
        val allowedReasons = setOf(
            UpdateFailureReason.InvalidResponse,
            UpdateFailureReason.DisallowedHost,
        )
        for (raw in listOf("not a url", "", "https://")) {
            try {
                HttpsFetcher.parseHttpsUrl(raw)
            } catch (expected: UpdateException) {
                assertTrue(expected.reason in allowedReasons)
                continue
            }
            throw AssertionError("Expected rejection for '$raw'")
        }
    }

    @Test
    fun rejectsNonDefaultPorts() {
        reject("https://api.github.com:8443/repos")
        reject("https://github.com:80/asset.apk")
    }

    @Test
    fun validatesEveryRedirectHop() {
        val base = URL("https://github.com/MerinHolt/Strandis/releases/download/v0.2.0/Strandis-0.2.0.apk")
        val relative = URL(base, "/other/path").toString()
        assertEquals("github.com", HttpsFetcher.parseHttpsUrl(relative).host)
        val schemeRelative = URL(base, "//evil.example/asset.apk").toString()
        reject(schemeRelative)
        val downgrade = URL(base, "http://github.com/asset.apk").toString()
        reject(downgrade)
        val hostChange = URL(base, "https://objects.githubusercontent.com/asset.apk").toString()
        assertTrue(HttpsFetcher.parseHttpsUrl(hostChange).host == "objects.githubusercontent.com")
    }

    private fun reject(url: String) {
        try {
            HttpsFetcher.parseHttpsUrl(url)
        } catch (expected: UpdateException) {
            assertEquals(UpdateFailureReason.DisallowedHost, expected.reason)
            return
        }
        throw AssertionError("Expected rejection for '$url'")
    }
}
