package dev.strandis.controller.protocol

/** Strict UTF-8 + RFC 8259 JSON object validation with protocol-specific number rules. */
internal object StrictJson {
    fun decodeObject(payload: ByteArray): kotlinx.serialization.json.JsonObject {
        val text = decodeUtf8(payload)
        Validator(text).validate()
        val element = try {
            JsonCodec.json.parseToJsonElement(text)
        } catch (e: Exception) {
            throw ProtocolException(ProtocolErrorReason.MalformedJson, "invalid json")
        }
        return element as? kotlinx.serialization.json.JsonObject
            ?: throw ProtocolException(ProtocolErrorReason.MalformedJson, "json root must be object")
    }

    private fun decodeUtf8(payload: ByteArray): String {
        if (payload.size >= 3 &&
            payload[0] == 0xEF.toByte() && payload[1] == 0xBB.toByte() && payload[2] == 0xBF.toByte()
        ) {
            throw ProtocolException(ProtocolErrorReason.MalformedJson, "utf-8 bom is not allowed")
        }
        val decoder = Charsets.UTF_8.newDecoder()
            .onMalformedInput(java.nio.charset.CodingErrorAction.REPORT)
            .onUnmappableCharacter(java.nio.charset.CodingErrorAction.REPORT)
        return try {
            decoder.decode(java.nio.ByteBuffer.wrap(payload)).toString()
        } catch (e: Exception) {
            throw ProtocolException(ProtocolErrorReason.MalformedJson, "invalid utf-8")
        }
    }

    /** Single-pass scanner: duplicate keys, number grammar, trailing bytes, depth. */
    private class Validator(private val s: String) {
        private var i = 0

        fun validate() {
            skipWs()
            if (i >= s.length || s[i] != '{') fail("root must be object")
            parseObject(0)
            skipWs()
            if (i != s.length) fail("trailing data")
        }

        private fun fail(msg: String): Nothing =
            throw ProtocolException(ProtocolErrorReason.MalformedJson, msg)

        private fun skipWs() {
            while (i < s.length && (s[i] == ' ' || s[i] == '\t' || s[i] == '\n' || s[i] == '\r')) i++
        }

        private fun parseObject(depth: Int) {
            if (depth > 32) fail("nesting too deep")
            expect('{')
            skipWs()
            val keys = HashSet<String>()
            if (peek('}')) {
                i++
                return
            }
            while (true) {
                skipWs()
                if (!peek('"')) fail("expected key")
                val key = parseString()
                if (!keys.add(key)) fail("duplicate key")
                skipWs()
                expect(':')
                parseValue(depth + 1)
                skipWs()
                if (peek(',')) {
                    i++
                    continue
                }
                expect('}')
                return
            }
        }

        private fun parseValue(depth: Int) {
            skipWs()
            if (i >= s.length) fail("unexpected end")
            when (s[i]) {
                '{' -> parseObject(depth)
                '[' -> parseArray(depth)
                '"' -> parseString()
                't' -> literal("true")
                'f' -> literal("false")
                'n' -> literal("null")
                else -> parseNumber()
            }
        }

        private fun parseArray(depth: Int) {
            if (depth > 32) fail("nesting too deep")
            expect('[')
            skipWs()
            if (peek(']')) {
                i++
                return
            }
            while (true) {
                parseValue(depth + 1)
                skipWs()
                if (peek(',')) {
                    i++
                    continue
                }
                expect(']')
                return
            }
        }

        private fun parseString(): String {
            expect('"')
            val sb = StringBuilder()
            while (i < s.length) {
                val c = s[i++]
                when {
                    c == '"' -> return sb.toString()
                    c == '\\' -> {
                        if (i >= s.length) fail("bad escape")
                        val e = s[i++]
                        when (e) {
                            '"' -> sb.append('"')
                            '\\' -> sb.append('\\')
                            '/' -> sb.append('/')
                            'b' -> sb.append('\b')
                            'f' -> sb.append('\u000C')
                            'n' -> sb.append('\n')
                            'r' -> sb.append('\r')
                            't' -> sb.append('\t')
                            'u' -> {
                                if (i + 4 > s.length) fail("bad unicode escape")
                                val hex = s.substring(i, i + 4)
                                if (!hex.all { it in '0'..'9' || it in 'a'..'f' || it in 'A'..'F' }) {
                                    fail("bad unicode escape")
                                }
                                sb.append(hex.toInt(16).toChar())
                                i += 4
                            }
                            else -> fail("bad escape")
                        }
                    }
                    c.code < 0x20 -> fail("control char in string")
                    else -> sb.append(c)
                }
            }
            fail("unterminated string")
        }

        private fun parseNumber() {
            val start = i
            if (i < s.length && s[i] == '-') i++
            if (i >= s.length) fail("bad number")
            if (s[i] == '0') {
                i++
            } else if (s[i] in '1'..'9') {
                while (i < s.length && s[i] in '0'..'9') i++
            } else {
                fail("bad number")
            }
            if (i < s.length && (s[i] == '.' || s[i] == 'e' || s[i] == 'E')) fail("floats are forbidden")
            val token = s.substring(start, i)
            if (token == "-0") fail("negative zero is forbidden")
        }

        private fun literal(word: String) {
            if (!s.startsWith(word, i)) fail("bad literal")
            i += word.length
        }

        private fun expect(ch: Char) {
            if (i >= s.length || s[i] != ch) fail("expected $ch")
            i++
        }

        private fun peek(ch: Char): Boolean = i < s.length && s[i] == ch
    }
}
