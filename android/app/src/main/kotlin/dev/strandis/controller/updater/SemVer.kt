package dev.strandis.controller.updater

/**
 * Strict semantic version of the form MAJOR.MINOR.PATCH with an optional leading "v".
 * Prerelease and build suffixes are rejected to keep update comparison deterministic.
 */
data class SemVer(val major: Int, val minor: Int, val patch: Int) : Comparable<SemVer> {
    override fun compareTo(other: SemVer): Int {
        if (major != other.major) return major.compareTo(other.major)
        if (minor != other.minor) return minor.compareTo(other.minor)
        return patch.compareTo(other.patch)
    }

    override fun toString(): String = "$major.$minor.$patch"

    companion object {
        private val PATTERN = Regex("^v?(\\d+)\\.(\\d+)\\.(\\d+)$")

        fun parse(raw: String): SemVer? {
            val trimmed = raw.trim()
            val match = PATTERN.matchEntire(trimmed) ?: return null
            val parts = match.groupValues.drop(1).map { group ->
                if (group.length > 9) return null
                group.toIntOrNull() ?: return null
            }
            if (parts.any { it < 0 }) return null
            return SemVer(parts[0], parts[1], parts[2])
        }
    }
}

/**
 * Monotonic version code formula shared with the release pipeline:
 * major * 1_000_000 + minor * 1_000 + patch. Returns null when out of range.
 */
fun versionCodeFrom(version: SemVer): Int? {
    if (version.major < 0 || version.minor !in 0..999 || version.patch !in 0..999) return null
    val value = version.major.toLong() * 1_000_000L +
        version.minor.toLong() * 1_000L +
        version.patch.toLong()
    if (value <= 0L || value > Int.MAX_VALUE.toLong()) return null
    return value.toInt()
}
