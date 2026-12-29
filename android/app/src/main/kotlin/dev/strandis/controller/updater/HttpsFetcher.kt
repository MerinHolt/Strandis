package dev.strandis.controller.updater

import java.io.ByteArrayOutputStream
import java.io.IOException
import java.net.HttpURLConnection
import java.net.SocketTimeoutException
import java.net.URL
import java.net.UnknownHostException
import java.util.Locale
import javax.net.ssl.HttpsURLConnection

/**
 * Minimal HTTPS-only HTTP client on top of HttpURLConnection with manual
 * redirect handling. Cleartext HTTP is rejected at every hop.
 */
internal object HttpsFetcher {
    private const val MAX_REDIRECTS = 5
    private const val HTTPS_PORT = 443
    private val REDIRECT_CODES = setOf(301, 302, 303, 307, 308)
    private val ALLOWED_HOSTS = setOf(
        "api.github.com",
        "github.com",
        "objects.githubusercontent.com",
        "release-assets.githubusercontent.com",
        "codeload.github.com",
    )

    /** Opens a GET connection, following up to 5 HTTPS redirects. Caller disconnects. */
    fun open(
        url: String,
        headers: Map<String, String>,
        connectTimeoutMs: Int,
        readTimeoutMs: Int,
    ): HttpURLConnection {
        var current = url
        var redirects = 0
        while (true) {
            val parsed = parseHttpsUrl(current)
            val connection = try {
                parsed.openConnection() as? HttpsURLConnection
            } catch (error: IOException) {
                throw mapIo(error)
            } ?: throw UpdateException(UpdateFailureReason.InvalidResponse)
            connection.instanceFollowRedirects = false
            connection.connectTimeout = connectTimeoutMs
            connection.readTimeout = readTimeoutMs
            connection.requestMethod = "GET"
            connection.useCaches = false
            for ((name, value) in headers) {
                connection.setRequestProperty(name, value)
            }
            try {
                val code = connection.responseCode
                if (code in REDIRECT_CODES) {
                    val location = connection.getHeaderField("Location")
                    connection.disconnect()
                    if (location.isNullOrBlank()) {
                        throw UpdateException(UpdateFailureReason.InvalidResponse)
                    }
                    redirects++
                    if (redirects > MAX_REDIRECTS) {
                        throw UpdateException(UpdateFailureReason.Network)
                    }
                    current = URL(parsed, location).toString()
                    continue
                }
                return connection
            } catch (error: IOException) {
                connection.disconnect()
                throw mapIo(error)
            } catch (error: Throwable) {
                connection.disconnect()
                throw error
            }
        }
    }

    /** Fetches a UTF-8 text document with a hard byte cap before returning it. */
    fun getText(
        url: String,
        headers: Map<String, String>,
        connectTimeoutMs: Int,
        readTimeoutMs: Int,
        maxBytes: Int,
    ): String {
        val connection = open(url, headers, connectTimeoutMs, readTimeoutMs)
        try {
            val code = connection.responseCode
            if (code != 200) {
                throw UpdateException(UpdateFailureReason.HttpStatus, code.toString())
            }
            val output = ByteArrayOutputStream()
            connection.inputStream.use { input ->
                val buffer = ByteArray(8192)
                var total = 0
                while (true) {
                    val read = input.read(buffer)
                    if (read < 0) break
                    total += read
                    if (total > maxBytes) {
                        throw UpdateException(UpdateFailureReason.InvalidResponse)
                    }
                    output.write(buffer, 0, read)
                }
            }
            return output.toString("UTF-8")
        } catch (error: IOException) {
            throw mapIo(error)
        } finally {
            connection.disconnect()
        }
    }

    internal fun parseHttpsUrl(url: String): URL {
        val parsed = try {
            URL(url)
        } catch (error: IOException) {
            throw UpdateException(UpdateFailureReason.InvalidResponse)
        } ?: throw UpdateException(UpdateFailureReason.InvalidResponse)
        if (!parsed.protocol.equals("https", ignoreCase = true)) {
            throw UpdateException(UpdateFailureReason.DisallowedHost)
        }
        val host = parsed.host?.lowercase(Locale.ROOT)
        if (host.isNullOrBlank() || host !in ALLOWED_HOSTS) {
            throw UpdateException(UpdateFailureReason.DisallowedHost)
        }
        if (parsed.port != -1 && parsed.port != HTTPS_PORT) {
            throw UpdateException(UpdateFailureReason.DisallowedHost)
        }
        return parsed
    }

    private fun mapIo(error: IOException): UpdateException = when (error) {
        is SocketTimeoutException -> UpdateException(UpdateFailureReason.Timeout)
        is UnknownHostException -> UpdateException(UpdateFailureReason.Network)
        else -> UpdateException(UpdateFailureReason.Network)
    }
}
