package dev.strandis.controller.net

/** TLS protocol and cipher-suite policy for Strandis v1 (TLS 1.2/1.3, ECDHE + AEAD only). */
object TlsPolicy {
    const val ALPN = "strandis/1"
    const val PREFERRED_PROTOCOL = "TLSv1.3"
    const val FALLBACK_PROTOCOL = "TLSv1.2"
    val ALLOWED_PROTOCOLS: List<String> = listOf(PREFERRED_PROTOCOL, FALLBACK_PROTOCOL)

    private val TLS13_SUITES = setOf(
        "TLS_AES_128_GCM_SHA256",
        "TLS_AES_256_GCM_SHA384",
        "TLS_CHACHA20_POLY1305_SHA256",
    )

    fun filterProtocols(supported: Array<String>): Array<String> =
        ALLOWED_PROTOCOLS.filter { it in supported }.toTypedArray()

    fun isAllowedCipherSuite(name: String): Boolean {
        val upper = name.uppercase()
        if (upper in TLS13_SUITES) return true
        if (upper.contains("CBC") || upper.contains("_NULL_") || upper.contains("_ANON_")) return false
        if (upper.contains("_EXPORT") || upper.contains("_RC4_") || upper.contains("3DES") || upper.contains("DES_")) return false
        val aead = upper.contains("_GCM_") || upper.contains("CHACHA20")
        if (!aead) return false
        return upper.startsWith("TLS_ECDHE_ECDSA_")
    }

    fun filterCipherSuites(supported: Collection<String>): Array<String> =
        supported.filter { isAllowedCipherSuite(it) }.toTypedArray()
}
