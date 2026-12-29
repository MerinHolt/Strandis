package dev.strandis.controller.updater

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.core.content.FileProvider
import java.io.File
import java.io.IOException

/** Result of a single install attempt. */
enum class InstallOutcome {
    Launched,
    InvalidApk,
    InvalidChecksum,
    LaunchFailed,
}

/**
 * Hands a checksum-verified APK to the system installer through a FileProvider URI.
 * Before launching, the file's SHA-256 is recomputed and the archive itself must
 * declare this app's package name and the expected release version code. The
 * app does not verify the APK signature itself: the system installer enforces
 * signature continuity and always shows its own confirmation dialog; the app
 * never installs silently.
 */
class UpdateInstaller {
    fun canRequestPackageInstalls(context: Context): Boolean {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return false
        return context.packageManager.canRequestPackageInstalls()
    }

    fun openInstallPermissionSettings(context: Context): Boolean {
        val intent = Intent(
            Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
            Uri.parse("package:${context.packageName}"),
        ).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        return try {
            context.startActivity(intent)
            true
        } catch (error: ActivityNotFoundException) {
            false
        } catch (error: SecurityException) {
            false
        }
    }

    fun install(
        context: Context,
        apkFile: File,
        expectedVersionCode: Int,
        expectedSha256: String,
    ): InstallOutcome {
        val updatesDir = UpdateDownloader.updatesDirectory(context.cacheDir).canonicalFile
        val canonical = try {
            apkFile.canonicalFile
        } catch (error: IOException) {
            return InstallOutcome.InvalidApk
        }
        if (!canonical.isFile) return InstallOutcome.InvalidApk
        if (canonical.name != UpdateDownloader.APK_FILE_NAME) return InstallOutcome.InvalidApk
        if (canonical.parentFile != updatesDir) return InstallOutcome.InvalidApk
        if (!archiveMatches(context, canonical, expectedVersionCode)) {
            return InstallOutcome.InvalidApk
        }
        if (!checksumMatches(canonical, expectedSha256)) {
            return InstallOutcome.InvalidChecksum
        }
        return try {
            val uri = FileProvider.getUriForFile(context, "${context.packageName}.updates", canonical)
            val intent = Intent(Intent.ACTION_VIEW).apply {
                setDataAndType(uri, APK_MIME_TYPE)
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            context.startActivity(intent)
            InstallOutcome.Launched
        } catch (error: ActivityNotFoundException) {
            InstallOutcome.LaunchFailed
        } catch (error: IllegalArgumentException) {
            InstallOutcome.LaunchFailed
        } catch (error: SecurityException) {
            InstallOutcome.LaunchFailed
        }
    }

    /** Re-hashes the file immediately before handoff; any error fails closed. */
    private fun checksumMatches(apkFile: File, expectedSha256: String): Boolean {
        val expected = Checksums.normalizeSha256Hex(expectedSha256) ?: return false
        val actual = try {
            Checksums.sha256HexFile(apkFile)
        } catch (error: IOException) {
            return false
        }
        return actual == expected
    }

    private fun archiveMatches(context: Context, apkFile: File, expectedVersionCode: Int): Boolean {
        if (expectedVersionCode <= 0) return false
        val archive = readArchiveInfo(context, apkFile) ?: return false
        if (archive.packageName != context.packageName) return false
        return archive.versionCode == expectedVersionCode.toLong()
    }

    @Suppress("DEPRECATION")
    private fun readArchiveInfo(context: Context, apkFile: File): ArchiveInfo? {
        val packageManager = context.packageManager
        val info = try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                packageManager.getPackageArchiveInfo(
                    apkFile.absolutePath,
                    PackageManager.PackageInfoFlags.of(0L),
                )
            } else {
                packageManager.getPackageArchiveInfo(apkFile.absolutePath, 0)
            }
        } catch (error: RuntimeException) {
            null
        } ?: return null
        val packageName = info.packageName ?: return null
        val versionCode = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            info.longVersionCode
        } else {
            info.versionCode.toLong()
        }
        return ArchiveInfo(packageName, versionCode)
    }

    private data class ArchiveInfo(val packageName: String, val versionCode: Long)

    private companion object {
        const val APK_MIME_TYPE = "application/vnd.android.package-archive"
    }
}
