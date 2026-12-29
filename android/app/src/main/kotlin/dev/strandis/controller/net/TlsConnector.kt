package dev.strandis.controller.net

import dev.strandis.controller.protocol.SafetyCode
import java.io.IOException
import java.net.InetSocketAddress
import java.security.GeneralSecurityException
import java.security.SecureRandom
import java.security.cert.CertificateException
import java.security.cert.X509Certificate
import javax.net.ssl.SSLContext
import javax.net.ssl.SSLHandshakeException
import javax.net.ssl.SSLSocket
import org.conscrypt.Conscrypt

enum class TlsFailureKind {
    Network,
    Timeout,
    Handshake,
    PinMismatch,
    Alpn,
    Protocol,
    Cipher,
    Internal,
}

class TlsException(
    val kind: TlsFailureKind,
    message: String,
    cause: Throwable? = null,
) : Exception(message, cause)

data class TlsConnectionResult(
    val socket: SSLSocket,
    val pinHex: String,
    val pinBytes: ByteArray,
    val safetyCode: String,
    val tlsProtocol: String,
)

object TlsConnector {
    private const val CONNECT_TIMEOUT_MS = 5000
    private const val HANDSHAKE_TIMEOUT_MS = 5000
    const val SOCKET_READ_TIMEOUT_MS = 15000

    fun connect(
        host: String,
        port: Int,
        expectedPinHex: String?,
        forceUnknownPin: Boolean = false,
    ): TlsConnectionResult {
        val expectedPinBytes = if (forceUnknownPin) {
            null
        } else {
            expectedPinHex?.let {
                SafetyCode.parsePin(it) ?: throw TlsException(TlsFailureKind.Internal, "invalid expected pin")
            }
        }
        val trustManager = PinningTrustManager(expectedPinBytes)
        val socket = createSocket(trustManager)
        try {
            socket.useClientMode = true
            socket.soTimeout = CONNECT_TIMEOUT_MS
            socket.connect(InetSocketAddress(host, port), CONNECT_TIMEOUT_MS)
            configureTls(socket)
            socket.soTimeout = HANDSHAKE_TIMEOUT_MS
            socket.startHandshake()
            var negotiatedAlpn: String? = null
            try {
                negotiatedAlpn = Conscrypt.getApplicationProtocol(socket)
            } catch (e: Exception) {
                throw TlsException(TlsFailureKind.Alpn, "unable to read ALPN", e)
            }
            if (negotiatedAlpn != TlsPolicy.ALPN) {
                throw TlsException(TlsFailureKind.Alpn, "ALPN negotiation failed")
            }
            val protocol = socket.session.protocol
            if (protocol != TlsPolicy.PREFERRED_PROTOCOL && protocol != TlsPolicy.FALLBACK_PROTOCOL) {
                throw TlsException(TlsFailureKind.Protocol, "unexpected TLS protocol: $protocol")
            }
            val peer = socket.session.peerCertificates.firstOrNull() as? X509Certificate
                ?: throw TlsException(TlsFailureKind.Handshake, "missing peer certificate")
            val der = peer.encoded ?: throw TlsException(TlsFailureKind.Handshake, "missing peer DER")
            val observedPin = SafetyCode.sha256(der)
            val capturedPin = trustManager.capturedPin
                ?: throw TlsException(TlsFailureKind.Handshake, "missing captured pin")
            if (!SafetyCode.constantTimeEquals(capturedPin, observedPin)) {
                throw TlsException(TlsFailureKind.PinMismatch, "certificate changed after handshake")
            }
            if (expectedPinBytes != null &&
                !SafetyCode.constantTimeEquals(expectedPinBytes, observedPin)
            ) {
                throw TlsException(TlsFailureKind.PinMismatch, "leaf pin mismatch after handshake")
            }
            socket.soTimeout = SOCKET_READ_TIMEOUT_MS
            return TlsConnectionResult(
                socket = socket,
                pinHex = SafetyCode.fingerprintHex(observedPin),
                pinBytes = observedPin,
                safetyCode = SafetyCode.fromFingerprintBytes(observedPin),
                tlsProtocol = protocol,
            )
        } catch (e: Exception) {
            closeQuietly(socket)
            throw mapFailure(e)
        }
    }

    private fun createSocket(trustManager: PinningTrustManager): SSLSocket {
        return try {
            val provider = Conscrypt.newProvider()
            val context = SSLContext.getInstance("TLS", provider)
            context.init(null, arrayOf(trustManager), SecureRandom())
            val socket = context.socketFactory.createSocket() as SSLSocket
            if (!Conscrypt.isConscrypt(socket)) {
                closeQuietly(socket)
                throw TlsException(TlsFailureKind.Internal, "Conscrypt socket required for ALPN")
            }
            socket
        } catch (e: TlsException) {
            throw e
        } catch (e: Exception) {
            throw TlsException(TlsFailureKind.Internal, "TLS provider initialization failed", e)
        }
    }

    private fun configureTls(socket: SSLSocket) {
        val protocols = TlsPolicy.filterProtocols(socket.supportedProtocols)
        if (protocols.isEmpty() || TlsPolicy.FALLBACK_PROTOCOL !in protocols) {
            throw TlsException(TlsFailureKind.Protocol, "TLS 1.2 support required")
        }
        socket.enabledProtocols = protocols
        val ciphers = TlsPolicy.filterCipherSuites(socket.supportedCipherSuites.toList())
        if (ciphers.isEmpty()) {
            throw TlsException(TlsFailureKind.Cipher, "no allowed cipher suites")
        }
        socket.enabledCipherSuites = ciphers
        val params = socket.sslParameters
        params.endpointIdentificationAlgorithm = null
        socket.sslParameters = params
        Conscrypt.setApplicationProtocols(socket, arrayOf(TlsPolicy.ALPN))
    }

    private fun mapFailure(error: Exception): TlsException {
        if (error is TlsException) return error
        if (hasCause<PinMismatchException>(error)) {
            return TlsException(TlsFailureKind.PinMismatch, "pinned certificate mismatch", error)
        }
        if (hasCause<CertificateIntegrityException>(error)) {
            return TlsException(TlsFailureKind.Handshake, "certificate integrity check failed", error)
        }
        if (error is SSLHandshakeException) {
            return TlsException(TlsFailureKind.Handshake, "TLS handshake failed", error)
        }
        if (error is java.net.SocketTimeoutException) {
            return TlsException(TlsFailureKind.Timeout, "TLS timeout", error)
        }
        if (error is IOException) {
            return TlsException(TlsFailureKind.Network, "network error", error)
        }
        if (error is GeneralSecurityException || error is CertificateException) {
            return TlsException(TlsFailureKind.Handshake, "TLS security error", error)
        }
        return TlsException(TlsFailureKind.Internal, "TLS failure", error)
    }

    private inline fun <reified T : Throwable> hasCause(error: Throwable): Boolean {
        var current: Throwable? = error
        var depth = 0
        while (current != null && depth < 16) {
            if (current is T) return true
            current = current.cause
            depth++
        }
        return false
    }

    fun closeQuietly(socket: SSLSocket?) {
        try {
            socket?.close()
        } catch (e: Exception) {
            // Socket is already unusable; ignore close error.
        }
    }
}
