package dev.strandis.controller.net

import dev.strandis.controller.protocol.SafetyCode
import java.security.MessageDigest
import java.security.cert.CertificateException
import java.security.cert.X509Certificate
import javax.net.ssl.X509TrustManager

class PinMismatchException(message: String) : CertificateException(message)

class CertificateIntegrityException(message: String) : CertificateException(message)

/**
 * Pinning trust manager.
 * - Known pin: requires SHA-256(leaf DER) to equal the expected 32-byte pin during handshake.
 * - Unknown pin (first trust only): verifies the self-signed leaf integrity, captures its DER hash.
 * In both modes the leaf self-signature is verified and TLS handshake signatures are checked by the stack.
 */
class PinningTrustManager(expectedPin: ByteArray?) : X509TrustManager {
    private val expectedPin: ByteArray? = expectedPin?.copyOf()

    @Volatile
    var capturedDer: ByteArray? = null
        private set

    @Volatile
    var capturedPin: ByteArray? = null
        private set

    private fun verifyChain(chain: Array<out X509Certificate>?) {
        val leaf = chain?.firstOrNull() ?: throw CertificateException("missing leaf certificate")
        val der = leaf.encoded ?: throw CertificateException("missing leaf DER")
        if (der.isEmpty() || der.size > MAX_CERT_DER_BYTES) {
            throw CertificateException("unexpected certificate size")
        }
        try {
            leaf.verify(leaf.publicKey)
        } catch (e: Exception) {
            throw CertificateIntegrityException("leaf self-signature invalid")
        }
        val digest = SafetyCode.sha256(der)
        val pinned = expectedPin
        if (pinned != null) {
            if (pinned.size != SafetyCode.PIN_BYTES || !MessageDigest.isEqual(pinned, digest)) {
                throw PinMismatchException("leaf pin mismatch")
            }
        } else {
            val previous = capturedPin
            if (previous != null && !MessageDigest.isEqual(previous, digest)) {
                throw PinMismatchException("certificate changed during handshake")
            }
        }
        capturedDer = der.copyOf()
        capturedPin = digest
    }

    override fun checkServerTrusted(chain: Array<out X509Certificate>?, authType: String?) = verifyChain(chain)

    override fun checkClientTrusted(chain: Array<out X509Certificate>?, authType: String?) {
        throw CertificateException("client certificates are not used")
    }

    override fun getAcceptedIssuers(): Array<X509Certificate> = emptyArray()

    companion object {
        private const val MAX_CERT_DER_BYTES = 65536
    }
}
