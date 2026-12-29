package dev.strandis.controller.ui

import com.google.zxing.BarcodeFormat
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.MultiFormatReader
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.common.HybridBinarizer
import com.google.zxing.qrcode.QRCodeWriter
import dev.strandis.controller.protocol.InviteErrorReason
import java.util.EnumMap
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class QrScanLogicTest {
    private val pin = "ab".repeat(32)
    private val inviteText = "strandis://192.168.1.10:7443?fp=$pin"

    @Test
    fun parsePayloadAcceptsValidInvite() {
        val result = QrScanLogic.parsePayload(inviteText)
        assertTrue(result is QrScanResult.Valid)
        val invite = (result as QrScanResult.Valid).invite
        assertEquals("192.168.1.10", invite.host)
        assertEquals(7443, invite.port)
        assertEquals(pin, invite.pin)
    }

    @Test
    fun parsePayloadTrimsSurroundingWhitespace() {
        val result = QrScanLogic.parsePayload(" \t$inviteText\n ")
        assertTrue(result is QrScanResult.Valid)
    }

    @Test
    fun parsePayloadRejectsNonStrandisAndBrokenInvites() {
        val other = QrScanLogic.parsePayload("https://example.com/")
        assertEquals(InviteErrorReason.WRONG_SCHEME, (other as QrScanResult.Invalid).reason)
        val broken = QrScanLogic.parsePayload("strandis://host:99999?fp=$pin")
        assertEquals(InviteErrorReason.INVALID_PORT, (broken as QrScanResult.Invalid).reason)
    }

    @Test
    fun uprightLumaStripsRowPadding() {
        // Two rows of width 3 stored with rowStride 4: padding bytes are 0x7F.
        val raw = byteArrayOf(1, 2, 3, 0x7F, 4, 5, 6, 0x7F)
        val frame = makeUprightLuma(raw, rowStride = 4, width = 3, height = 2, rotationDegrees = 0)
        assertEquals(3, frame.width)
        assertEquals(2, frame.height)
        assertTrue(frame.bytes.contentEquals(byteArrayOf(1, 2, 3, 4, 5, 6)))
    }

    @Test
    fun uprightLumaRotatesQuarterTurns() {
        // 2x2 matrix: 1 2 / 3 4.
        val raw = byteArrayOf(1, 2, 3, 4)
        val clockwise = makeUprightLuma(raw, 2, 2, 2, rotationDegrees = 90)
        assertEquals(2, clockwise.width)
        assertEquals(2, clockwise.height)
        // Clockwise: 3 1 / 4 2.
        assertTrue(clockwise.bytes.contentEquals(byteArrayOf(3, 1, 4, 2)))
        val half = makeUprightLuma(raw, 2, 2, 2, rotationDegrees = 180)
        // 180: 4 3 / 2 1.
        assertTrue(half.bytes.contentEquals(byteArrayOf(4, 3, 2, 1)))
        val counter = makeUprightLuma(raw, 2, 2, 2, rotationDegrees = 270)
        // Counter-clockwise: 2 4 / 1 3.
        assertTrue(counter.bytes.contentEquals(byteArrayOf(2, 4, 1, 3)))
    }

    @Test
    fun qrDecodesThroughYuvPipelineAtAllRotations() {
        val size = 420
        val matrix = QRCodeWriter().encode(inviteText, BarcodeFormat.QR_CODE, size, size)
        val pixels = ByteArray(size * size)
        for (y in 0 until size) {
            for (x in 0 until size) {
                pixels[y * size + x] = if (matrix[x, y]) 0.toByte() else 255.toByte()
            }
        }
        for (degrees in intArrayOf(0, 90, 180, 270)) {
            val frame = makeUprightLuma(pixels, size, size, size, degrees)
            val source = PlanarYUVLuminanceSource(
                frame.bytes,
                frame.width,
                frame.height,
                0,
                0,
                frame.width,
                frame.height,
                false,
            )
            val binary = BinaryBitmap(HybridBinarizer(source))
            val reader = MultiFormatReader().apply {
                val hints = EnumMap<DecodeHintType, Any>(DecodeHintType::class.java)
                hints[DecodeHintType.POSSIBLE_FORMATS] = listOf(BarcodeFormat.QR_CODE)
                hints[DecodeHintType.TRY_HARDER] = true
                setHints(hints)
            }
            val decoded = reader.decodeWithState(binary)
            assertEquals("rotation $degrees", inviteText, decoded.text)
        }
    }
}
