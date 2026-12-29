package dev.strandis.controller.protocol

import java.security.MessageDigest

/** SHA-256 leaf fingerprint and safety-code helpers. */
object SafetyCode {
    const val PIN_HEX_LENGTH = 64
    const val PIN_BYTES = 32

    fun sha256(data: ByteArray): ByteArray = MessageDigest.getInstance("SHA-256").digest(data)

    fun fingerprintHex(pin: ByteArray): String = toHexLower(pin)

    fun toHexLower(bytes: ByteArray): String {
        val out = CharArray(bytes.size * 2)
        for (i in bytes.indices) {
            val v = bytes[i].toInt() and 0xFF
            out[i * 2] = HEX_LOWER[v ushr 4]
            out[i * 2 + 1] = HEX_LOWER[v and 0x0F]
        }
        return String(out)
    }

    @Suppress("unused")
    fun fingerprintOfDer(der: ByteArray): String = toHexLower(sha256(der))

    fun parsePin(hex: String): ByteArray? {
        if (hex.length != PIN_HEX_LENGTH) return null
        for (ch in hex) {
            if (ch !in '0'..'9' && ch !in 'a'..'f') return null
        }
        val out = ByteArray(PIN_BYTES)
        for (i in 0 until PIN_BYTES) {
            val hi = Character.digit(hex[i * 2], 16)
            val lo = Character.digit(hex[i * 2 + 1], 16)
            out[i] = ((hi shl 4) or lo).toByte()
        }
        return out
    }

    fun isValidPin(hex: String): Boolean = parsePin(hex) != null

    /** First 8 bytes of the fingerprint, uppercase, grouped XXXX-XXXX-XXXX-XXXX. */
    fun fromFingerprintHex(hex: String): String {
        require(isValidPin(hex)) { "fingerprint must be 64 lowercase hex characters" }
        return fromFingerprintBytes(parsePin(hex)!!)
    }

    fun fromFingerprintBytes(pin: ByteArray): String {
        require(pin.size == PIN_BYTES) { "fingerprint must be 32 bytes" }
        val hex = toHexLower(pin.copyOfRange(0, 8)).uppercase()
        return "${hex.substring(0, 4)}-${hex.substring(4, 8)}-${hex.substring(8, 12)}-${hex.substring(12, 16)}"
    }

    fun constantTimeEquals(a: ByteArray, b: ByteArray): Boolean {
        if (a.size != b.size) return false
        return MessageDigest.isEqual(a, b)
    }

    fun pinMatches(expectedPinBytes: ByteArray, leafDer: ByteArray): Boolean {
        if (expectedPinBytes.size != PIN_BYTES) return false
        return constantTimeEquals(expectedPinBytes, sha256(leafDer))
    }

    private const val HEX_LOWER = "0123456789abcdef"
}
