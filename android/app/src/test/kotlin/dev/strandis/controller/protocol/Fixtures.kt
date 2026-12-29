package dev.strandis.controller.protocol

import java.io.File
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject

object Fixtures {
    val json: Json = Json { ignoreUnknownKeys = true }

    fun text(relative: String): String {
        val resource = Fixtures::class.java.classLoader?.getResourceAsStream(relative)
        if (resource != null) {
            return resource.use { it.readBytes().toString(Charsets.UTF_8) }
        }
        var dir: File? = File(System.getProperty("user.dir")).absoluteFile
        while (dir != null) {
            val candidate = File(dir, "protocol/$relative")
            if (candidate.isFile) return candidate.readText(Charsets.UTF_8)
            dir = dir.parentFile
        }
        error("fixture not found: $relative")
    }

    fun jsonObject(relative: String): JsonObject =
        json.parseToJsonElement(text(relative)) as JsonObject

    fun hex(hex: String): ByteArray {
        if (hex.isEmpty()) return ByteArray(0)
        require(hex.length % 2 == 0) { "odd hex length" }
        val out = ByteArray(hex.length / 2)
        for (i in out.indices) {
            out[i] = hex.substring(i * 2, i * 2 + 2).toInt(16).toByte()
        }
        return out
    }

    fun toHex(bytes: ByteArray): String = SafetyCode.toHexLower(bytes)
}
