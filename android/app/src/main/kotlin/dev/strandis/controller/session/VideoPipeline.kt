package dev.strandis.controller.session

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import dev.strandis.controller.protocol.ChunkAssembler
import dev.strandis.controller.protocol.ProtocolException
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

data class VideoStatsSnapshot(
    val framesReceived: Long,
    val framesDropped: Long,
    val bytesReceived: Long,
    val decodeMsAvg: Long,
)

/**
 * Single-slot video pipeline: one in-flight frame assembly and one background BitmapFactory worker.
 * A frame completing while decode is busy (or failing decode) is dropped and counted.
 */
class VideoPipeline {
    private val executor = Executors.newSingleThreadExecutor { runnable ->
        Thread(runnable, "strandis-video-decode").apply { isDaemon = true }
    }
    private val _frame = MutableStateFlow<Bitmap?>(null)
    val frame: StateFlow<Bitmap?> = _frame.asStateFlow()
    private val assembler = ChunkAssembler()
    private val lock = Any()
    private val decodeBusy = AtomicBoolean(false)
    @Volatile private var sessionGeneration: Long = 0
    private var framesReceived = 0L
    private var framesDropped = 0L
    private var bytesReceived = 0L
    private var decodeMsSum = 0L
    private var decodeCount = 0L

    fun resetSession() {
        synchronized(lock) {
            sessionGeneration += 1
            assembler.reset()
            framesReceived = 0L
            framesDropped = 0L
            bytesReceived = 0L
            decodeMsSum = 0L
            decodeCount = 0L
        }
        _frame.value = null
    }

    /** Discards an incomplete frame when stream state leaves running. */
    fun onStreamStopped() {
        synchronized(lock) {
            val dropped = assembler.reset()
            if (dropped != null) framesDropped += 1
        }
    }

    fun endSession() {
        synchronized(lock) {
            sessionGeneration += 1
            assembler.reset()
        }
        _frame.value = null
    }

    /** Feeds one validated VIDEO_CHUNK payload from the server. Throws ProtocolException on framing errors. */
    fun onChunk(payload: ByteArray) {
        synchronized(lock) {
            val outcome = assembler.accept(payload)
            bytesReceived += payload.size - 13
            if (outcome.droppedFrameId != null) framesDropped += 1
            val completed = outcome.completed ?: return
            framesReceived += 1
            submitDecode(completed.jpeg, sessionGeneration)
        }
    }

    fun takeSnapshot(): VideoStatsSnapshot = synchronized(lock) {
        val avg = if (decodeCount > 0) decodeMsSum / decodeCount else 0L
        val snapshot = VideoStatsSnapshot(
            framesReceived = framesReceived,
            framesDropped = framesDropped,
            bytesReceived = bytesReceived,
            decodeMsAvg = avg.coerceIn(0, 4_294_967_295L),
        )
        decodeMsSum = 0L
        decodeCount = 0L
        snapshot
    }

    fun shutdown() {
        executor.shutdownNow()
        _frame.value = null
    }

    private fun submitDecode(jpeg: ByteArray, generation: Long) {
        if (!decodeBusy.compareAndSet(false, true)) {
            framesDropped += 1
            return
        }
        try {
            executor.execute {
                val startedNs = System.nanoTime()
                val bitmap = try {
                    BitmapFactory.decodeByteArray(jpeg, 0, jpeg.size)
                } catch (error: Exception) {
                    null
                }
                val elapsedMs = ((System.nanoTime() - startedNs) / 1_000_000L).coerceAtLeast(0L)
                decodeBusy.set(false)
                if (bitmap == null || generation != sessionGeneration) {
                    synchronized(lock) {
                        if (generation == sessionGeneration) framesDropped += 1
                    }
                    if (bitmap != null && generation != sessionGeneration) {
                        // Stale frame from a previous session: drop without touching current stats.
                    }
                    return@execute
                }
                synchronized(lock) {
                    if (generation != sessionGeneration) return@synchronized
                    decodeMsSum += elapsedMs
                    decodeCount += 1
                }
                _frame.value = bitmap
            }
        } catch (error: Exception) {
            decodeBusy.set(false)
            synchronized(lock) { framesDropped += 1 }
        }
    }
}
