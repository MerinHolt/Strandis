package dev.strandis.controller.updater

/**
 * Reads the latest GitHub release of the configured repository, selects the
 * APK asset and resolves its SHA-256 checksum before reporting an update.
 */
class GitHubReleaseClient(
    private val repoSlug: String,
    private val appVersionName: String,
) {
    fun fetchLatest(current: SemVer): LatestRelease {
        val apiUrl = "https://api.github.com/repos/$repoSlug/releases/latest"
        val headers = mapOf(
            "Accept" to "application/vnd.github+json",
            "X-GitHub-Api-Version" to "2022-11-28",
            "User-Agent" to userAgent(),
        )
        val payload = HttpsFetcher.getText(
            url = apiUrl,
            headers = headers,
            connectTimeoutMs = CONNECT_TIMEOUT_MS,
            readTimeoutMs = READ_TIMEOUT_MS,
            maxBytes = MAX_RELEASE_JSON_BYTES,
        )
        val release = ReleaseParser.parseRelease(payload)
        if (release.version <= current) {
            return LatestRelease.UpToDate(release.version)
        }
        val asset = ReleaseParser.selectApkAsset(release)
        val sha256 = resolveSha256(release, asset)
        val versionCode = versionCodeFrom(release.version)
            ?: throw UpdateException(UpdateFailureReason.VersionMalformed)
        val info = UpdateInfo(
            versionName = release.version.toString(),
            versionCode = versionCode,
            notes = release.notes.trim(),
            publishedAt = release.publishedAt,
            apkUrl = asset.downloadUrl,
            apkName = asset.name,
            sha256 = sha256,
            sizeBytes = asset.sizeBytes,
        )
        return LatestRelease.Update(info)
    }

    private fun resolveSha256(release: ParsedRelease, asset: ReleaseAsset): String {
        Checksums.parseDigest(asset.digest)?.let { return it }
        val sidecar = ReleaseParser.findSidecar(release, asset)
            ?: throw UpdateException(UpdateFailureReason.NoChecksum)
        val text = HttpsFetcher.getText(
            url = sidecar.downloadUrl,
            headers = mapOf("User-Agent" to userAgent()),
            connectTimeoutMs = CONNECT_TIMEOUT_MS,
            readTimeoutMs = READ_TIMEOUT_MS,
            maxBytes = MAX_SIDECAR_BYTES,
        )
        return Checksums.parseSidecar(text, asset.name)
    }

    private fun userAgent(): String = "Strandis-Android/$appVersionName"

    private companion object {
        const val CONNECT_TIMEOUT_MS = 10_000
        const val READ_TIMEOUT_MS = 20_000
        const val MAX_RELEASE_JSON_BYTES = 1024 * 1024
        const val MAX_SIDECAR_BYTES = 4 * 1024
    }
}
