package dev.strandis.controller.protocol

/** Validation helpers for manual host/port/password fields (invite rules stay in InviteParser). */
object ManualInput {
    fun normalizeHost(raw: String): String? {
        val host = raw.trim()
        if (host.isEmpty() || host.length > Limits.MAX_HOSTNAME_LENGTH + 20) return null
        if (host.any { it.code !in 0x21..0x7E }) return null
        if (host.startsWith("[") || host.endsWith("]")) {
            if (!(host.startsWith("[") && host.endsWith("]"))) return null
            val inner = host.substring(1, host.length - 1)
            if (inner.isEmpty() || ':' !in inner) return null
            return Ipv6.canonicalize(inner)
        }
        if (':' in host) return Ipv6.canonicalize(host)
        if (host.all { it in '0'..'9' || it == '.' }) return validateIpv4(host)
        return validateHostname(host)?.lowercase()
    }

    fun parsePort(raw: String): Int? {
        val port = raw.trim()
        if (port.isEmpty() || port.length > 5) return null
        if (!port.all { it in '0'..'9' }) return null
        if (port.length > 1 && port[0] == '0') return null
        val value = port.toIntOrNull() ?: return null
        return value.takeIf { it in 1..65535 }
    }

    fun isValidPassword(password: String): Boolean = utf8Size(password) <= Limits.MAX_PASSWORD_UTF8

    private fun validateIpv4(raw: String): String? {
        val parts = raw.split('.')
        if (parts.size != 4) return null
        for (part in parts) {
            if (part.isEmpty() || part.length > 3) return null
            if (!part.all { it in '0'..'9' }) return null
            if (part.length > 1 && part[0] == '0') return null
            val value = part.toIntOrNull() ?: return null
            if (value !in 0..255) return null
        }
        return raw
    }

    private fun validateHostname(raw: String): String? {
        if (raw.length > Limits.MAX_HOSTNAME_LENGTH) return null
        if (raw.startsWith(".") || raw.endsWith(".")) return null
        val labels = raw.split('.')
        for (label in labels) {
            if (label.isEmpty() || label.length > 63) return null
            if (label.startsWith("-") || label.endsWith("-")) return null
            for (ch in label) {
                val ok = ch in 'a'..'z' || ch in 'A'..'Z' || ch in '0'..'9' || ch == '-'
                if (!ok) return null
            }
        }
        return raw
    }
}
