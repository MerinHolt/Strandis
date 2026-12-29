package dev.strandis.controller.updater

import java.util.Locale

/** Pure helpers for SHA-256 digest strings and release checksum sidecars. */
object Checksums {
    private val HEX64 = Regex("^[0-9a-fA-F]{64}$")
    private val SIDECAR_LINE = Regex("^([0-9a-fA-F]{64})[ \\t]+\\*?(.*)$")
    private const val MAX_SIDECAR_CHARS = 4096

    fun normalizeSha256Hex(raw: String): String? {
        val trimmed = raw.trim()
        if (!HEX64.matches(trimmed)) return null
        return trimmed.lowercase(Locale.ROOT)
    }

    /**
     * Parses a GitHub release asset digest. Returns null when the asset has no
     * usable sha256 digest so the caller can fall back to a sidecar asset.
     * A digest that announces sha256 but has a malformed value fails closed.
     */
    fun parseDigest(digest: String?): String? {
        if (digest.isNullOrBlank()) return null
        val trimmed = digest.trim()
        if (!trimmed.startsWith("sha256:", ignoreCase = true)) return null
        val hex = trimmed.substring("sha256:".length)
        return normalizeSha256Hex(hex)
            ?: throw UpdateException(UpdateFailureReason.ChecksumFormat)
    }

    /**
     * Parses a sha256sum-style sidecar strictly: a single line with a 64-hex
     * digest, whitespace, an optional "*" binary marker and the exact APK
     * asset filename. Extra lines, garbage tokens or a mismatched filename
     * fail closed.
     */
    fun parseSidecar(text: String, apkName: String): String {
        if (text.length > MAX_SIDECAR_CHARS) {
            throw UpdateException(UpdateFailureReason.ChecksumFormat)
        }
        val line = stripSingleTrailingNewline(text)
        if (line.contains('\n') || line.contains('\r')) {
            throw UpdateException(UpdateFailureReason.ChecksumFormat)
        }
        val match = SIDECAR_LINE.matchEntire(line)
            ?: throw UpdateException(UpdateFailureReason.ChecksumFormat)
        val digest = match.groupValues[1].lowercase(Locale.ROOT)
        val fileName = match.groupValues[2].trim()
        if (fileName.isEmpty() || fileName != apkName) {
            throw UpdateException(UpdateFailureReason.ChecksumFormat)
        }
        return digest
    }

    private fun stripSingleTrailingNewline(text: String): String = when {
        text.endsWith("\r\n") -> text.dropLast(2)
        text.endsWith("\n") || text.endsWith("\r") -> text.dropLast(1)
        else -> text
    }
}
