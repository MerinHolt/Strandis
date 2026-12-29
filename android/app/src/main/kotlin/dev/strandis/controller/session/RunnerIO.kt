package dev.strandis.controller.session

import dev.strandis.controller.data.HistoryResult
import dev.strandis.controller.protocol.Limits
import dev.strandis.controller.protocol.ProtocolErrorReason
import dev.strandis.controller.protocol.ProtocolException
import dev.strandis.controller.protocol.SessionPhase
import dev.strandis.controller.protocol.FrameCodec
import dev.strandis.controller.protocol.FrameDirection
import dev.strandis.controller.protocol.ClientCodec
import dev.strandis.controller.protocol.PingMessage
import dev.strandis.controller.protocol.StreamStatsMessage
import java.io.BufferedInputStream
import java.io.BufferedOutputStream
import java.io.InputStream
import javax.net.ssl.SSLSocket
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch

internal fun ConnectionRunner.startWriter(sock: SSLSocket) {
    val channel = Channel<ByteArray>(capacity = CHANNEL_CAPACITY)
    writerChannel = channel
    writerJob = scope.launch(Dispatchers.IO) {
        val output = BufferedOutputStream(sock.outputStream, 32768)
        try {
            for (frame in channel) {
                if (terminated.get()) break
                var timedOut = false
                val watchdog = launch {
                    delay(WRITE_TIMEOUT_MS)
                    timedOut = true
                    fail(ErrorInfo(ConnectionErrorKind.WriteTimeout, target.host, target.port), HistoryResult.NETWORK_ERROR)
                }
                try {
                    output.write(frame)
                    output.flush()
                } catch (error: Exception) {
                    if (!terminated.get() && !closing) {
                        fail(ErrorInfo(ConnectionErrorKind.Network, target.host, target.port), HistoryResult.NETWORK_ERROR)
                    }
                    break
                } finally {
                    watchdog.cancel()
                }
                if (timedOut || terminated.get()) break
            }
        } finally {
            try {
                output.flush()
            } catch (error: Exception) {
                // Socket is closing; flush errors are expected.
            }
        }
    }
}

internal fun ConnectionRunner.startTimers() {
    timersJob?.cancel()
    timersJob = scope.launch {
        launch {
            while (isActive && !terminated.get()) {
                sendPing()
                delay(PING_INTERVAL_MS)
            }
        }
        launch {
            while (isActive && !terminated.get()) {
                delay(STATS_INTERVAL_MS)
                if (!terminated.get()) sendStats()
            }
        }
        launch {
            while (isActive && !terminated.get()) {
                delay(IDLE_TICK_MS)
                if (authenticated && !closing && nowMs() - lastRxMs > IDLE_TIMEOUT_MS) {
                    fail(ErrorInfo(ConnectionErrorKind.IdleTimeout, target.host, target.port), HistoryResult.NETWORK_ERROR)
                    break
                }
            }
        }
    }
}

private fun ConnectionRunner.sendPing() {
    if (terminated.get() || closing || writerChannel == null) return
    val id = (lastPingId + 1L) and 0xFFFFFFFFL
    val message = PingMessage(id, System.currentTimeMillis().toULong())
    if (enqueue(frameFor(ClientCodec.encode(message)))) {
        lastPingId = id
        lastPingSentNs = System.nanoTime()
    }
}

private fun ConnectionRunner.sendStats() {
    if (terminated.get() || closing || writerChannel == null) return
    val snapshot = video.takeSnapshot()
    val message = StreamStatsMessage(
        framesReceived = snapshot.framesReceived.toULong(),
        framesDropped = snapshot.framesDropped.toULong(),
        bytesReceived = snapshot.bytesReceived.toULong(),
        decodeMsAvg = snapshot.decodeMsAvg.coerceIn(0, 4_294_967_295L),
        rttMs = rttMs.coerceIn(0, 4_294_967_295L),
    )
    try {
        enqueue(frameFor(ClientCodec.encode(message)))
    } catch (error: Exception) {
        // Stats are best-effort; the next interval retries.
    }
}

internal fun ConnectionRunner.readLoop(sock: SSLSocket) {
    val input = BufferedInputStream(sock.inputStream, 32768)
    val header = ByteArray(Limits.FRAME_HEADER)
    while (!terminated.get() && !closing && isCurrent()) {
        val headerRead = readFully(input, header, Limits.FRAME_HEADER)
        if (headerRead <= 0 || headerRead < Limits.FRAME_HEADER) {
            if (!terminated.get() && !closing) {
                fail(ErrorInfo(ConnectionErrorKind.ConnectionClosed, target.host, target.port), HistoryResult.NETWORK_ERROR)
            }
            return
        }
        val phaseForHeader = if (authenticated) SessionPhase.POST_AUTH else SessionPhase.PRE_AUTH
        val parsed = FrameCodec.parseHeader(header, phaseForHeader, FrameDirection.SERVER_TO_CLIENT)
        val payload = ByteArray(parsed.length.toInt())
        val payloadRead = readFully(input, payload, payload.size)
        if (payloadRead < payload.size) {
            if (!terminated.get() && !closing) {
                fail(ErrorInfo(ConnectionErrorKind.ConnectionClosed, target.host, target.port), HistoryResult.NETWORK_ERROR)
            }
            return
        }
        try {
            when (parsed.kindCode) {
                1 -> handleJsonPayload(payload)
                2 -> handleVideoPayload(payload)
                else -> throw ProtocolException(ProtocolErrorReason.UnknownKind, "unexpected kind")
            }
        } catch (error: ProtocolException) {
            protocolViolation()
            return
        }
        lastRxMs = nowMs()
        if (terminated.get() || closing) return
    }
}

private fun ConnectionRunner.readFully(input: InputStream, buffer: ByteArray, length: Int): Int {
    var offset = 0
    while (offset < length) {
        val read = input.read(buffer, offset, length - offset)
        if (read < 0) return if (offset == 0) -1 else offset
        if (read == 0) continue
        offset += read
    }
    return offset
}

private const val PING_INTERVAL_MS = 5000L
private const val STATS_INTERVAL_MS = 500L
private const val IDLE_TIMEOUT_MS = 15000L
private const val WRITE_TIMEOUT_MS = 10000L
private const val IDLE_TICK_MS = 250L
private const val CHANNEL_CAPACITY = 256

internal fun nowMs(): Long = System.nanoTime() / 1_000_000L
