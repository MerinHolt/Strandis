package dev.strandis.controller.updater

import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.net.SocketTimeoutException
import java.security.MessageDigest

/**
 * Streams the release APK into the app cache, verifies its SHA-256 digest and
 * only then promotes the partial file to its final name. Network-supplied
 * values never influence the destination file name.
 */
class UpdateDownloader(private val updatesDir: File) {
    fun download(info: UpdateInfo, onProgress: (Long, Long) -> Unit): File {
        val expected = Checksums.normalizeSha256Hex(info.sha256)
            ?: throw UpdateException(UpdateFailureReason.ChecksumFormat)
        if (info.sizeBytes > MAX_BYTES) throw UpdateException(UpdateFailureReason.TooLarge)
        prepareDirectory()
        val part = File(updatesDir, PART_FILE_NAME)
        val target = File(updatesDir, APK_FILE_NAME)
        part.delete()
        target.delete()
        val connection = HttpsFetcher.open(
            url = info.apkUrl,
            headers = mapOf("User-Agent" to "Strandis-Android/${info.versionName}"),
            connectTimeoutMs = CONNECT_TIMEOUT_MS,
            readTimeoutMs = READ_TIMEOUT_MS,
        )
        try {
            val code = connection.responseCode
            if (code != 200) {
                throw UpdateException(UpdateFailureReason.HttpStatus, code.toString())
            }
            val declaredLength = connection.contentLengthLong
            if (declaredLength > MAX_BYTES) throw UpdateException(UpdateFailureReason.TooLarge)
            val totalBytes = when {
                declaredLength > 0L -> declaredLength
                info.sizeBytes > 0L -> info.sizeBytes
                else -> 0L
            }
            val digest = MessageDigest.getInstance("SHA-256")
            var downloaded = 0L
            var lastReported = -1L
            try {
                connection.inputStream.use { input ->
                    FileOutputStream(part).use { fileOut ->
                        val buffer = ByteArray(BUFFER_SIZE)
                        while (true) {
                            val read = input.read(buffer)
                            if (read < 0) break
                            downloaded += read
                            if (downloaded > MAX_BYTES) throw UpdateException(UpdateFailureReason.TooLarge)
                            digest.update(buffer, 0, read)
                            fileOut.write(buffer, 0, read)
                            if (lastReported < 0L || downloaded - lastReported >= PROGRESS_STEP) {
                                lastReported = downloaded
                                onProgress(downloaded, totalBytes)
                            }
                        }
                        fileOut.flush()
                    }
                }
                onProgress(downloaded, totalBytes)
                val actual = hex(digest.digest())
                if (!actual.equals(expected, ignoreCase = true)) {
                    throw UpdateException(UpdateFailureReason.ChecksumMismatch)
                }
                if (!part.isFile) throw UpdateException(UpdateFailureReason.Storage)
                if (target.exists() && !target.delete()) {
                    throw UpdateException(UpdateFailureReason.Storage)
                }
                if (!part.renameTo(target)) {
                    throw UpdateException(UpdateFailureReason.Storage)
                }
                return target
            } catch (error: Throwable) {
                part.delete()
                if (error is UpdateException) throw error
                if (error is IOException) throw mapDownloadIo(error)
                throw error
            }
        } catch (error: IOException) {
            part.delete()
            throw mapDownloadIo(error)
        } finally {
            connection.disconnect()
        }
    }

    private fun prepareDirectory() {
        if (!updatesDir.exists() && !updatesDir.mkdirs() && !updatesDir.isDirectory) {
            throw UpdateException(UpdateFailureReason.Storage)
        }
        if (!updatesDir.isDirectory) {
            throw UpdateException(UpdateFailureReason.Storage)
        }
    }

    private fun hex(bytes: ByteArray): String {
        val builder = StringBuilder(bytes.size * 2)
        for (byte in bytes) {
            val value = byte.toInt() and 0xFF
            builder.append(HEX_CHARS[value ushr 4])
            builder.append(HEX_CHARS[value and 0x0F])
        }
        return builder.toString()
    }

    private fun mapDownloadIo(error: IOException): UpdateException = when (error) {
        is SocketTimeoutException -> UpdateException(UpdateFailureReason.Timeout)
        else -> UpdateException(UpdateFailureReason.DownloadFailed)
    }

    companion object {
        const val UPDATES_DIR_NAME = "updates"
        const val APK_FILE_NAME = "strandis-update.apk"
        const val PART_FILE_NAME = "strandis-update.apk.part"
        private const val CONNECT_TIMEOUT_MS = 15_000
        private const val READ_TIMEOUT_MS = 30_000
        private const val MAX_BYTES = 200L * 1024L * 1024L
        private const val BUFFER_SIZE = 64 * 1024
        private const val PROGRESS_STEP = 128L * 1024L
        private const val HEX_CHARS = "0123456789abcdef"

        fun updatesDirectory(cacheDir: File): File = File(cacheDir, UPDATES_DIR_NAME)
    }
}
