package dev.strandis.controller.ui

import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy
import com.google.zxing.BarcodeFormat
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.MultiFormatReader
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.common.HybridBinarizer
import java.util.EnumMap

/**
 * Decodes QR codes from CameraX YUV frames using zxing core.
 * Runs on a single background executor and closes every frame exactly once.
 */
internal class QrImageAnalyzer(
    private val onDecodedText: (String) -> Unit,
) : ImageAnalysis.Analyzer {
    private val reader = MultiFormatReader().apply {
        val hints = EnumMap<DecodeHintType, Any>(DecodeHintType::class.java)
        hints[DecodeHintType.POSSIBLE_FORMATS] = listOf(BarcodeFormat.QR_CODE)
        hints[DecodeHintType.TRY_HARDER] = true
        setHints(hints)
    }

    override fun analyze(image: ImageProxy) {
        try {
            val text = decode(image)
            if (text != null) onDecodedText(text)
        } catch (_: Exception) {
            // A frame can be malformed while the camera rotates or unbinds; skip it.
        } finally {
            image.close()
        }
    }

    private fun decode(image: ImageProxy): String? {
        val plane = image.planes.firstOrNull() ?: return null
        val width = image.width
        val height = image.height
        val rowStride = plane.rowStride
        if (width <= 0 || height <= 0 || rowStride < width) return null
        val buffer = plane.buffer
        val data = ByteArray(rowStride * height)
        buffer.rewind()
        val copyBytes = minOf(buffer.remaining(), data.size)
        if (copyBytes <= 0) return null
        buffer.get(data, 0, copyBytes)
        val upright = makeUprightLuma(
            data = data,
            rowStride = rowStride,
            width = width,
            height = height,
            rotationDegrees = image.imageInfo.rotationDegrees,
        )
        val source = PlanarYUVLuminanceSource(
            upright.bytes,
            upright.width,
            upright.height,
            0,
            0,
            upright.width,
            upright.height,
            false,
        )
        val binary = BinaryBitmap(HybridBinarizer(source))
        return reader.decodeWithState(binary)?.text
    }
}
