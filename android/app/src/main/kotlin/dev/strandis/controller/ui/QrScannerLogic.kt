package dev.strandis.controller.ui

import dev.strandis.controller.protocol.Invite
import dev.strandis.controller.protocol.InviteErrorReason
import dev.strandis.controller.protocol.InviteParseResult
import dev.strandis.controller.protocol.InviteParser

/** Outcome of parsing one scanned QR payload. */
sealed interface QrScanResult {
    data class Valid(val invite: Invite) : QrScanResult
    data class Invalid(val reason: InviteErrorReason) : QrScanResult
}

/** Upright luminance frame ready for barcode decoding. */
internal class LumaFrame(
    val bytes: ByteArray,
    val width: Int,
    val height: Int,
)

/** Pure QR helpers shared by the analyzer and unit tests. */
object QrScanLogic {
    /** Trims surrounding whitespace and runs the frozen invite parser. */
    fun parsePayload(raw: String): QrScanResult {
        val trimmed = raw.trim { it <= ' ' }
        return when (val result = InviteParser.parse(trimmed)) {
            is InviteParseResult.Success -> QrScanResult.Valid(result.invite)
            is InviteParseResult.Failure -> QrScanResult.Invalid(result.reason)
        }
    }
}

/**
 * Copies a Y plane (with row padding) into a compact upright frame.
 * Degrees are the clockwise rotation reported by CameraX.
 */
internal fun makeUprightLuma(
    data: ByteArray,
    rowStride: Int,
    width: Int,
    height: Int,
    rotationDegrees: Int,
): LumaFrame {
    val compact = ByteArray(width * height)
    for (y in 0 until height) {
        System.arraycopy(data, y * rowStride, compact, y * width, width)
    }
    return when (rotationDegrees) {
        90 -> rotate90Clockwise(compact, width, height)
        180 -> rotate180(compact, width, height)
        270 -> rotate90CounterClockwise(compact, width, height)
        else -> LumaFrame(compact, width, height)
    }
}

private fun rotate90Clockwise(src: ByteArray, width: Int, height: Int): LumaFrame {
    val out = ByteArray(width * height)
    for (y in 0 until height) {
        for (x in 0 until width) {
            out[x * height + (height - 1 - y)] = src[y * width + x]
        }
    }
    return LumaFrame(out, height, width)
}

private fun rotate180(src: ByteArray, width: Int, height: Int): LumaFrame {
    val out = ByteArray(src.size)
    for (y in 0 until height) {
        for (x in 0 until width) {
            out[(height - 1 - y) * width + (width - 1 - x)] = src[y * width + x]
        }
    }
    return LumaFrame(out, width, height)
}

private fun rotate90CounterClockwise(src: ByteArray, width: Int, height: Int): LumaFrame {
    val out = ByteArray(width * height)
    for (y in 0 until height) {
        for (x in 0 until width) {
            out[(width - 1 - x) * height + y] = src[y * width + x]
        }
    }
    return LumaFrame(out, height, width)
}
