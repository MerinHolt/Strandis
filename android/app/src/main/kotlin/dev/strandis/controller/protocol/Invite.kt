package dev.strandis.controller.protocol

data class Invite(
    val host: String,
    val port: Int,
    val pin: String,
) {
    val safetyCode: String get() = SafetyCode.fromFingerprintHex(pin)
}

enum class InviteErrorReason(val label: String) {
    TOO_LONG("tooLong"),
    INVALID_CHARACTER("invalidCharacter"),
    WRONG_SCHEME("wrongScheme"),
    FRAGMENT("fragment"),
    INVALID_PATH("invalidPath"),
    USER_INFO("userInfo"),
    INVALID_HOST("invalidHost"),
    MISSING_PORT("missingPort"),
    INVALID_PORT("invalidPort"),
    MISSING_FINGERPRINT("missingFingerprint"),
    MALFORMED_QUERY("malformedQuery"),
    UNKNOWN_PARAMETER("unknownParameter"),
    DUPLICATE_PARAMETER("duplicateParameter"),
    INVALID_FINGERPRINT("invalidFingerprint"),
}

sealed interface InviteParseResult {
    data class Success(val invite: Invite) : InviteParseResult
    data class Failure(val reason: InviteErrorReason) : InviteParseResult
}

object InviteParser {
    private const val SCHEME = "strandis://"
    private val FP_REGEX = Regex("^[0-9a-f]{64}$")

    fun parse(raw: String): InviteParseResult = try {
        InviteParseResult.Success(parseOrThrow(raw))
    } catch (failure: InviteFailure) {
        InviteParseResult.Failure(failure.reason)
    }

    fun format(invite: Invite): String {
        require(SafetyCode.isValidPin(invite.pin)) { "invalid pin" }
        require(invite.port in 1..65535) { "invalid port" }
        val host = if (':' in invite.host) "[${invite.host}]" else invite.host
        return "$SCHEME$host:${invite.port}?fp=${invite.pin}"
    }

    private fun parseOrThrow(raw: String): Invite {
        if (utf8Size(raw) > Limits.MAX_INVITE_BYTES) fail(InviteErrorReason.TOO_LONG)
        for (ch in raw) {
            if (ch.code !in 0x21..0x7E) fail(InviteErrorReason.INVALID_CHARACTER)
        }
        if (!raw.startsWith(SCHEME)) fail(InviteErrorReason.WRONG_SCHEME)
        if ('#' in raw) fail(InviteErrorReason.FRAGMENT)
        val rest = raw.substring(SCHEME.length)
        val queryIndex = rest.indexOf('?')
        val slashIndex = rest.indexOf('/')
        if (slashIndex >= 0 && (queryIndex < 0 || slashIndex < queryIndex)) {
            fail(InviteErrorReason.INVALID_PATH)
        }
        val authority = if (queryIndex >= 0) rest.substring(0, queryIndex) else rest
        val query = if (queryIndex >= 0) rest.substring(queryIndex + 1) else null
        if ('@' in authority) fail(InviteErrorReason.USER_INFO)
        val (host, port) = parseAuthority(authority)
        val pin = parseQuery(query)
        return Invite(host, port, pin)
    }

    private fun parseAuthority(authority: String): Pair<String, Int> {
        if (authority.isEmpty()) fail(InviteErrorReason.INVALID_HOST)
        val hostRaw: String
        val portRaw: String
        if (authority.startsWith("[")) {
            val close = authority.indexOf(']')
            if (close < 0) fail(InviteErrorReason.INVALID_HOST)
            hostRaw = authority.substring(1, close)
            if (hostRaw.isEmpty()) fail(InviteErrorReason.INVALID_HOST)
            val after = authority.substring(close + 1)
            if (!after.startsWith(":")) {
                if (after.isEmpty()) fail(InviteErrorReason.MISSING_PORT) else fail(InviteErrorReason.INVALID_HOST)
            }
            portRaw = after.substring(1)
        } else {
            val firstColon = authority.indexOf(':')
            if (firstColon < 0) fail(InviteErrorReason.MISSING_PORT)
            if (authority.indexOf(':', firstColon + 1) >= 0) fail(InviteErrorReason.INVALID_HOST)
            hostRaw = authority.substring(0, firstColon)
            portRaw = authority.substring(firstColon + 1)
        }
        if (hostRaw.isEmpty()) fail(InviteErrorReason.INVALID_HOST)
        val port = parsePort(portRaw)
        val host = normalizeHost(hostRaw)
        return host to port
    }

    private fun parsePort(raw: String): Int {
        if (raw.isEmpty() || raw.length > 5) fail(InviteErrorReason.INVALID_PORT)
        if (!raw.all { it in '0'..'9' }) fail(InviteErrorReason.INVALID_PORT)
        if (raw.length > 1 && raw[0] == '0') fail(InviteErrorReason.INVALID_PORT)
        val value = raw.toIntOrNull() ?: fail(InviteErrorReason.INVALID_PORT)
        if (value !in 1..65535) fail(InviteErrorReason.INVALID_PORT)
        return value
    }

    private fun normalizeHost(raw: String): String {
        if (raw.startsWith("[") || raw.endsWith("]")) fail(InviteErrorReason.INVALID_HOST)
        if (raw.all { it in '0'..'9' || it == '.' }) return parseIpv4(raw)
        if (':' in raw) return Ipv6.canonicalize(raw) ?: fail(InviteErrorReason.INVALID_HOST)
        return normalizeHostname(raw)
    }

    private fun parseIpv4(raw: String): String {
        val parts = raw.split('.')
        if (parts.size != 4) fail(InviteErrorReason.INVALID_HOST)
        for (part in parts) {
            if (part.isEmpty() || part.length > 3) fail(InviteErrorReason.INVALID_HOST)
            if (!part.all { it in '0'..'9' }) fail(InviteErrorReason.INVALID_HOST)
            if (part.length > 1 && part[0] == '0') fail(InviteErrorReason.INVALID_HOST)
            val value = part.toIntOrNull() ?: fail(InviteErrorReason.INVALID_HOST)
            if (value !in 0..255) fail(InviteErrorReason.INVALID_HOST)
        }
        return raw
    }

    private fun normalizeHostname(raw: String): String {
        if (raw.length > Limits.MAX_HOSTNAME_LENGTH) fail(InviteErrorReason.INVALID_HOST)
        if (raw.endsWith(".")) fail(InviteErrorReason.INVALID_HOST)
        val labels = raw.split('.')
        for (label in labels) {
            if (label.isEmpty() || label.length > 63) fail(InviteErrorReason.INVALID_HOST)
            if (label.startsWith("-") || label.endsWith("-")) fail(InviteErrorReason.INVALID_HOST)
            for (ch in label) {
                val ok = ch in 'a'..'z' || ch in 'A'..'Z' || ch in '0'..'9' || ch == '-'
                if (!ok) fail(InviteErrorReason.INVALID_HOST)
            }
        }
        return raw.lowercase()
    }

    private fun parseQuery(query: String?): String {
        if (query == null || query.isEmpty()) fail(InviteErrorReason.MISSING_FINGERPRINT)
        val params = query.split('&')
        var fpValue: String? = null
        var fpCount = 0
        var hasUnknown = false
        for (param in params) {
            if (param.isEmpty()) fail(InviteErrorReason.MALFORMED_QUERY)
            val eq = param.indexOf('=')
            if (eq <= 0) fail(InviteErrorReason.MALFORMED_QUERY)
            val name = param.substring(0, eq)
            val value = param.substring(eq + 1)
            if (name == "fp") {
                fpCount++
                fpValue = value
            } else {
                hasUnknown = true
            }
        }
        if (fpCount == 0) fail(InviteErrorReason.MISSING_FINGERPRINT)
        if (fpCount > 1) fail(InviteErrorReason.DUPLICATE_PARAMETER)
        if (hasUnknown) fail(InviteErrorReason.UNKNOWN_PARAMETER)
        val fp = fpValue ?: fail(InviteErrorReason.MISSING_FINGERPRINT)
        if (!FP_REGEX.matches(fp)) fail(InviteErrorReason.INVALID_FINGERPRINT)
        return fp
    }

    private fun fail(reason: InviteErrorReason): Nothing = throw InviteFailure(reason)

    private class InviteFailure(val reason: InviteErrorReason) : Exception(reason.label)
}

/** RFC 5952 canonicalization for bracket-free IPv6 literals. */
internal object Ipv6 {
    fun canonicalize(raw: String): String? {
        if (raw.isEmpty() || raw.length > 45) return null
        if (!raw.all { it in '0'..'9' || it in 'a'..'f' || it in 'A'..'F' || it == ':' }) return null
        val doubleColon = raw.indexOf("::")
        val groups: List<Int>
        val compressed: Boolean
        if (doubleColon >= 0) {
            if (raw.indexOf("::", doubleColon + 1) >= 0) return null
            compressed = true
            val left = if (doubleColon == 0) emptyList() else parseGroups(raw.substring(0, doubleColon)) ?: return null
            val rightPart = raw.substring(doubleColon + 2)
            val right = if (rightPart.isEmpty()) emptyList() else parseGroups(rightPart) ?: return null
            val missing = 8 - left.size - right.size
            if (missing < 1) return null
            groups = left + List(missing) { 0 } + right
        } else {
            compressed = false
            groups = parseGroups(raw) ?: return null
            if (groups.size != 8) return null
        }
        if (groups.size != 8) return null
        return format(groups, compressed)
    }

    private fun parseGroups(part: String): List<Int>? {
        if (part.isEmpty()) return null
        val pieces = part.split(':')
        val out = ArrayList<Int>(pieces.size)
        for (piece in pieces) {
            if (piece.isEmpty() || piece.length > 4) return null
            val value = piece.toIntOrNull(16) ?: return null
            out.add(value)
        }
        return out
    }

    private fun format(groups: List<Int>, compressed: Boolean): String {
        var bestStart = -1
        var bestLen = 0
        if (compressed) {
            var i = 0
            while (i < 8) {
                if (groups[i] == 0) {
                    var j = i
                    while (j < 8 && groups[j] == 0) j++
                    if (j - i > bestLen) {
                        bestLen = j - i
                        bestStart = i
                    }
                    i = j
                } else {
                    i++
                }
            }
            if (bestLen < 2) {
                bestStart = -1
                bestLen = 0
            }
        }
        val hex = groups.map { it.toString(16) }
        if (bestStart < 0) return hex.joinToString(":")
        val left = hex.subList(0, bestStart).joinToString(":")
        val right = hex.subList(bestStart + bestLen, 8).joinToString(":")
        return "$left::$right"
    }
}
