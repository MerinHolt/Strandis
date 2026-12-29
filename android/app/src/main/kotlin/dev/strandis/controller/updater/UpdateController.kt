package dev.strandis.controller.updater

import android.content.Context
import dev.strandis.controller.BuildConfig
import dev.strandis.controller.R
import java.io.File
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * State machine for GitHub Releases self-update. Lives in the application
 * scope so a check or download keeps running while screens recompose.
 */
class UpdateController(
    context: Context,
    private val scope: CoroutineScope,
    private val currentVersion: SemVer = SemVer.parse(BuildConfig.VERSION_NAME)
        ?: SemVer(0, 1, 0),
    private val client: GitHubReleaseClient = GitHubReleaseClient(
        repoSlug = BuildConfig.GITHUB_REPO,
        appVersionName = BuildConfig.VERSION_NAME,
    ),
    private val downloader: UpdateDownloader = UpdateDownloader(
        UpdateDownloader.updatesDirectory(context.cacheDir),
    ),
    private val installer: UpdateInstaller = UpdateInstaller(),
) {
    private val appContext = context.applicationContext
    private val _state = MutableStateFlow<UpdateUiState>(UpdateUiState.Idle)
    val state: StateFlow<UpdateUiState> = _state.asStateFlow()
    private val lock = Any()
    private var checkJob: Job? = null
    private var downloadJob: Job? = null
    private var installJob: Job? = null

    fun check(silent: Boolean = false) {
        synchronized(lock) {
            if (_state.value is UpdateUiState.Downloading) return
            if (checkJob?.isActive == true) return
            _state.value = UpdateUiState.Checking
            checkJob = scope.launch(Dispatchers.IO) {
                val next = try {
                    when (val latest = client.fetchLatest(currentVersion)) {
                        is LatestRelease.UpToDate -> UpdateUiState.UpToDate(currentVersion.toString())
                        is LatestRelease.Update -> UpdateUiState.Available(latest.info)
                    }
                } catch (error: CancellationException) {
                    throw error
                } catch (error: Throwable) {
                    val template = if (silent) {
                        R.string.update_check_error_silent
                    } else {
                        R.string.update_check_error
                    }
                    UpdateUiState.CheckError(describeError(error, template), silent)
                }
                synchronized(lock) {
                    if (_state.value is UpdateUiState.Checking) {
                        _state.value = next
                    }
                }
            }
        }
    }

    fun download() {
        synchronized(lock) {
            val info = when (val snapshot = _state.value) {
                is UpdateUiState.Available -> snapshot.info
                is UpdateUiState.DownloadError -> snapshot.info
                else -> return
            }
            if (downloadJob?.isActive == true) return
            _state.value = UpdateUiState.Downloading(
                info = info,
                downloadedBytes = 0L,
                totalBytes = info.sizeBytes.coerceAtLeast(0L),
                percent = if (info.sizeBytes > 0L) 0 else null,
            )
            downloadJob = scope.launch(Dispatchers.IO) {
                try {
                    val file = downloader.download(info) { downloaded, total ->
                        val percent = if (total > 0L) {
                            ((downloaded * 100L) / total).coerceIn(0L, 100L).toInt()
                        } else {
                            null
                        }
                        _state.value = UpdateUiState.Downloading(info, downloaded, total, percent)
                    }
                    _state.value = UpdateUiState.ReadyToInstall(info, file.absolutePath)
                } catch (error: CancellationException) {
                    throw error
                } catch (error: Throwable) {
                    _state.value = UpdateUiState.DownloadError(
                        info,
                        describeError(error, R.string.update_download_error),
                    )
                }
            }
        }
    }

    /**
     * Opens the system installer for a downloaded APK. When the install
     * permission is missing the settings screen is opened instead. File access,
     * SHA-256 re-verification and APK archive parsing run on Dispatchers.IO;
     * state updates are applied on the main dispatcher.
     */
    fun install(context: Context) {
        val ready = _state.value as? UpdateUiState.ReadyToInstall ?: return
        if (!installer.canRequestPackageInstalls(context)) {
            installer.openInstallPermissionSettings(context)
            return
        }
        val appContext = context.applicationContext
        synchronized(lock) {
            if (installJob?.isActive == true) return
            installJob = scope.launch {
                val outcome = withContext(Dispatchers.IO) {
                    installer.install(
                        appContext,
                        File(ready.apkPath),
                        ready.info.versionCode,
                        ready.info.sha256,
                    )
                }
                withContext(Dispatchers.Main) {
                    applyInstallOutcome(ready, outcome)
                }
            }
        }
    }

    private fun applyInstallOutcome(ready: UpdateUiState.ReadyToInstall, outcome: InstallOutcome) {
        val current = _state.value
        if (current !is UpdateUiState.ReadyToInstall || current.apkPath != ready.apkPath) return
        when (outcome) {
            InstallOutcome.Launched -> {
                if (ready.installError != null) {
                    _state.value = UpdateUiState.ReadyToInstall(ready.info, ready.apkPath)
                }
            }
            InstallOutcome.InvalidApk -> {
                _state.value = UpdateUiState.ReadyToInstall(
                    ready.info,
                    ready.apkPath,
                    appContext.getString(R.string.update_install_invalid_apk),
                )
            }
            InstallOutcome.InvalidChecksum -> {
                val message = appContext.getString(
                    R.string.update_install_error,
                    appContext.getString(R.string.update_error_checksum_mismatch),
                )
                _state.value = UpdateUiState.ReadyToInstall(ready.info, ready.apkPath, message)
            }
            InstallOutcome.LaunchFailed -> {
                val message = describeError(
                    UpdateException(UpdateFailureReason.InstallUnavailable),
                    R.string.update_install_error,
                )
                _state.value = UpdateUiState.ReadyToInstall(
                    ready.info,
                    ready.apkPath,
                    message,
                )
            }
        }
    }

    fun canInstall(context: Context): Boolean = installer.canRequestPackageInstalls(context)

    fun startupCheck() {
        scope.launch { check(silent = true) }
    }

    private fun describeError(error: Throwable, templateRes: Int): String {
        val failure = error as? UpdateException
        val reason = failure?.reason
        val reasonText = when (reason) {
            UpdateFailureReason.Network -> appContext.getString(R.string.update_error_network)
            UpdateFailureReason.Timeout -> appContext.getString(R.string.update_error_timeout)
            UpdateFailureReason.HttpStatus -> appContext.getString(
                R.string.update_error_http,
                failure.detail ?: "?",
            )
            UpdateFailureReason.InvalidResponse -> appContext.getString(R.string.update_error_response)
            UpdateFailureReason.VersionMalformed -> appContext.getString(R.string.update_error_version)
            UpdateFailureReason.NoApkAsset -> appContext.getString(R.string.update_error_no_apk)
            UpdateFailureReason.NoChecksum -> appContext.getString(R.string.update_error_no_checksum)
            UpdateFailureReason.ChecksumFormat -> appContext.getString(R.string.update_error_checksum_format)
            UpdateFailureReason.DownloadFailed -> appContext.getString(R.string.update_error_download)
            UpdateFailureReason.ChecksumMismatch -> appContext.getString(R.string.update_error_checksum_mismatch)
            UpdateFailureReason.TooLarge -> appContext.getString(R.string.update_error_too_large)
            UpdateFailureReason.Storage -> appContext.getString(R.string.update_error_storage)
            UpdateFailureReason.DisallowedHost -> appContext.getString(R.string.update_error_host)
            UpdateFailureReason.InstallUnavailable -> appContext.getString(R.string.update_error_installer)
            null -> appContext.getString(R.string.update_error_unexpected)
        }
        return appContext.getString(templateRes, reasonText)
    }
}
