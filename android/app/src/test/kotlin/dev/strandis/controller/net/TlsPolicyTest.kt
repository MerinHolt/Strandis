package dev.strandis.controller.net

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class TlsPolicyTest {
    @Test
    fun protocolFilterKeepsOnlyTls12And13() {
        val filtered = TlsPolicy.filterProtocols(
            arrayOf("TLSv1", "TLSv1.1", "TLSv1.2", "TLSv1.3", "SSLv3"),
        )
        assertEquals(listOf("TLSv1.3", "TLSv1.2"), filtered.toList())
        assertEquals(0, TlsPolicy.filterProtocols(arrayOf("TLSv1.1")).size)
    }

    @Test
    fun cipherFilterKeepsEcdheAeadOnly() {
        assertTrue(TlsPolicy.isAllowedCipherSuite("TLS_AES_128_GCM_SHA256"))
        assertTrue(TlsPolicy.isAllowedCipherSuite("TLS_AES_256_GCM_SHA384"))
        assertTrue(TlsPolicy.isAllowedCipherSuite("TLS_CHACHA20_POLY1305_SHA256"))
        assertTrue(TlsPolicy.isAllowedCipherSuite("TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256"))
        assertTrue(TlsPolicy.isAllowedCipherSuite("TLS_ECDHE_ECDSA_WITH_AES_256_GCM_SHA384"))
        assertTrue(TlsPolicy.isAllowedCipherSuite("TLS_ECDHE_ECDSA_WITH_CHACHA20_POLY1305_SHA256"))
        assertFalse(TlsPolicy.isAllowedCipherSuite("TLS_ECDHE_ECDSA_WITH_AES_128_CBC_SHA"))
        assertFalse(TlsPolicy.isAllowedCipherSuite("TLS_ECDHE_RSA_WITH_AES_128_CBC_SHA"))
        assertFalse(TlsPolicy.isAllowedCipherSuite("TLS_RSA_WITH_AES_128_GCM_SHA256"))
        assertFalse(TlsPolicy.isAllowedCipherSuite("TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256"))
        assertFalse(TlsPolicy.isAllowedCipherSuite("TLS_DHE_RSA_WITH_AES_128_GCM_SHA256"))
        assertFalse(TlsPolicy.isAllowedCipherSuite("TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256_EXPORT"))
        assertFalse(TlsPolicy.isAllowedCipherSuite("TLS_ECDH_RSA_WITH_AES_128_CBC_SHA"))
        assertFalse(TlsPolicy.isAllowedCipherSuite("TLS_ECDHE_ECDSA_WITH_NULL_SHA"))
        assertFalse(TlsPolicy.isAllowedCipherSuite("SSL_RSA_WITH_3DES_EDE_CBC_SHA"))
        assertFalse(TlsPolicy.isAllowedCipherSuite("TLS_ECDHE_ECDSA_WITH_CHACHA20_POLY1305_SHA256".replace("ECDHE", "DHE")))
        val filtered = TlsPolicy.filterCipherSuites(
            listOf(
                "TLS_AES_128_GCM_SHA256",
                "TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256",
                "TLS_ECDHE_ECDSA_WITH_AES_128_CBC_SHA",
                "TLS_RSA_WITH_AES_128_GCM_SHA256",
            ),
        )
        assertEquals(2, filtered.size)
        assertArrayEquals(
            arrayOf("TLS_AES_128_GCM_SHA256", "TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256"),
            filtered,
        )
    }
}
