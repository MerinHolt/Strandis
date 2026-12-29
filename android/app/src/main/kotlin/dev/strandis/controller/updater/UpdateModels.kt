package dev.strandis.controller.updater

/** Failure reasons mapped to Russian strings by the controller. */
enum class UpdateFailureReason {
    Network,
    Timeout,
    HttpStatus,
    InvalidResponse,
    VersionMalformed,
    NoApkAsset,
    NoChecksum,
    ChecksumFormat,
    DownloadFailed,
    ChecksumMismatch,
    TooLarge,
    Storage,
    DisallowedHost,
    InstallUnavailable,
}

/** Internal update failure; [detail] never contains credentials or secrets. */
class UpdateException(val reason: UpdateFailureReason, val detail: String? = null) :
    Exception(if (detail == null) reason.name else "${reason.name}: $detail")

/** Verified metadata of a newer release that is ready to download. */
data class UpdateInfo(
    val versionName: String,
    val versionCode: Int,
    val notes: String,
    val publishedAt: String,
    val apkUrl: String,
    val apkName: String,
    val sha256: String,
    val sizeBytes: Long,
)

/** Result of asking GitHub for the latest release. */
sealed interface LatestRelease {
    data class UpToDate(val version: SemVer) : LatestRelease
    data class Update(val info: UpdateInfo) : LatestRelease
}

/** Observable update state consumed by the banner and the settings card. */
sealed interface UpdateUiState {
    data object Idle : UpdateUiState
    data object Checking : UpdateUiState
    data class UpToDate(val currentVersion: String) : UpdateUiState
    data class Available(val info: UpdateInfo) : UpdateUiState
    data class Downloading(
        val info: UpdateInfo,
        val downloadedBytes: Long,
        val totalBytes: Long,
        val percent: Int?,
    ) : UpdateUiState
    data class ReadyToInstall(
        val info: UpdateInfo,
        val apkPath: String,
        val installError: String? = null,
    ) : UpdateUiState
    data class CheckError(val message: String, val silent: Boolean) : UpdateUiState
    data class DownloadError(val info: UpdateInfo, val message: String) : UpdateUiState
}
