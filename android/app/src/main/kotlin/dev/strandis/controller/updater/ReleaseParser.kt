package dev.strandis.controller.updater

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive

/** A release asset as reported by the GitHub releases API. */
data class ReleaseAsset(
    val name: String,
    val downloadUrl: String,
    val sizeBytes: Long,
    val digest: String?,
)

/** Parsed fields of the latest release. */
data class ParsedRelease(
    val version: SemVer,
    val notes: String,
    val publishedAt: String,
    val assets: List<ReleaseAsset>,
)

/** Pure parser and asset selector for GitHub release JSON payloads. */
object ReleaseParser {
    private val json = Json {
        isLenient = false
        ignoreUnknownKeys = true
    }
    fun parseRelease(payload: String): ParsedRelease {
        val root = try {
            json.parseToJsonElement(payload)
        } catch (error: Exception) {
            throw UpdateException(UpdateFailureReason.InvalidResponse)
        }
        val obj = root as? JsonObject ?: throw UpdateException(UpdateFailureReason.InvalidResponse)
        val tagElement = obj["tag_name"]
        if (tagElement != null && tagElement !is JsonNull) {
            val primitive = tagElement as? JsonPrimitive
            if (primitive == null || !primitive.isString) {
                throw UpdateException(UpdateFailureReason.InvalidResponse)
            }
        }
        val tag = obj.stringOrNull("tag_name")
        if (tag.isNullOrBlank()) throw UpdateException(UpdateFailureReason.VersionMalformed)
        val version = SemVer.parse(tag) ?: throw UpdateException(UpdateFailureReason.VersionMalformed)
        val notes = obj.stringOrNull("body").orEmpty()
        val publishedAt = obj.stringOrNull("published_at").orEmpty()
        val assets = parseAssets(obj["assets"])
        return ParsedRelease(version, notes, publishedAt, assets)
    }

    fun preferredApkName(version: SemVer): String = "Strandis-$version.apk"

    /**
     * Selects the release APK strictly by its canonical asset name. Any other
     * APK asset name (different version, debug, unsigned, wave builds) is
     * rejected instead of being used as a fallback.
     */
    fun selectApkAsset(release: ParsedRelease): ReleaseAsset {
        val expectedName = preferredApkName(release.version)
        val asset = release.assets.firstOrNull { it.name == expectedName }
            ?: throw UpdateException(UpdateFailureReason.NoApkAsset)
        if (!isHttps(asset.downloadUrl)) {
            throw UpdateException(UpdateFailureReason.NoApkAsset)
        }
        return asset
    }

    fun findSidecar(release: ParsedRelease, apk: ReleaseAsset): ReleaseAsset? {
        val expectedName = apk.name + ".sha256"
        return release.assets.firstOrNull { asset ->
            asset.name == expectedName && isHttps(asset.downloadUrl)
        }
    }

    private fun parseAssets(element: JsonElement?): List<ReleaseAsset> {
        val array = element as? JsonArray ?: return emptyList()
        return array.mapNotNull { entry ->
            val obj = entry as? JsonObject ?: return@mapNotNull null
            val name = obj.stringOrNull("name")?.takeIf { it.isNotBlank() } ?: return@mapNotNull null
            val url = obj.stringOrNull("browser_download_url")?.takeIf { it.isNotBlank() }
                ?: return@mapNotNull null
            val size = obj.longOrNull("size") ?: 0L
            val digest = obj.stringOrNull("digest")
            ReleaseAsset(name, url, size, digest)
        }
    }

    internal fun isHttps(url: String): Boolean =
        url.startsWith("https://", ignoreCase = true) && url.length > "https://".length

    private fun JsonObject.stringOrNull(name: String): String? {
        val element = this[name] ?: return null
        if (element is JsonNull) return null
        val primitive = element as? JsonPrimitive ?: return null
        if (!primitive.isString) return null
        return primitive.content
    }

    private fun JsonObject.longOrNull(name: String): Long? {
        val element = this[name] ?: return null
        if (element is JsonNull) return null
        val primitive = element as? JsonPrimitive ?: return null
        if (primitive.isString) return null
        return primitive.content.toLongOrNull()
    }
}
