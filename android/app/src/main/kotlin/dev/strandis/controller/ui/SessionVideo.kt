package dev.strandis.controller.ui

import android.graphics.Bitmap
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChanged
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import dev.strandis.controller.R
import dev.strandis.controller.protocol.MouseButton
import kotlin.math.min
import kotlin.math.roundToInt
import kotlinx.coroutines.Job
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

private const val WHEEL_STEP_PX = 36f

private fun computeFitRect(imageWidth: Int, imageHeight: Int, canvas: IntSize): Rect? {
    if (imageWidth <= 0 || imageHeight <= 0 || canvas.width <= 0 || canvas.height <= 0) return null
    val scale = min(canvas.width.toFloat() / imageWidth, canvas.height.toFloat() / imageHeight)
    val width = imageWidth * scale
    val height = imageHeight * scale
    val left = (canvas.width - width) / 2f
    val top = (canvas.height - height) / 2f
    return Rect(left, top, left + width, top + height)
}

private fun normalizePoint(rect: Rect, position: Offset): Pair<Int, Int> {
    val nx = ((position.x - rect.left) / rect.width * 65535f).roundToInt().coerceIn(0, 65535)
    val ny = ((position.y - rect.top) / rect.height * 65535f).roundToInt().coerceIn(0, 65535)
    return nx to ny
}

@Composable
fun SessionVideo(
    frame: Bitmap?,
    control: Boolean,
    onMove: (Int, Int) -> Unit,
    onButton: (Int, Int, MouseButton, Boolean) -> Unit,
    onWheel: (Int, Int, Int, Int) -> Unit,
) {
    var canvasSize by remember { mutableStateOf(IntSize.Zero) }
    val fitRect = remember(frame?.width, frame?.height, canvasSize) {
        if (frame == null) null else computeFitRect(frame.width, frame.height, canvasSize)
    }
    val image = remember(frame) { frame?.asImageBitmap() }
    val rectState = rememberUpdatedState(fitRect)
    val controlState = rememberUpdatedState(control)
    val moveState = rememberUpdatedState(onMove)
    val buttonState = rememberUpdatedState(onButton)
    val wheelState = rememberUpdatedState(onWheel)
    val density = LocalDensity.current
    val slop = with(density) { 18f }

    Box(modifier = Modifier.fillMaxSize().background(Color.Black)) {
        if (frame == null) {
            Text(
                text = stringResource(R.string.session_waiting_video),
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.align(Alignment.Center),
            )
        }
        Canvas(
            modifier = Modifier
                .fillMaxSize()
                .onSizeChanged { canvasSize = it }
                .pointerInput(Unit) {
                    val touchSlop = slop
                    val longPressMs = viewConfiguration.longPressTimeoutMillis
                    coroutineScope {
                        val host = this
                        awaitEachGesture {
                            val down = awaitFirstDown(requireUnconsumed = false)
                            val rect = rectState.value
                            if (rect == null || !controlState.value) return@awaitEachGesture
                            val start = down.position
                            moveState.value.let { move ->
                                val p = normalizePoint(rect, start)
                                move(p.first, p.second)
                            }
                            var moved = false
                            var longPressFired = false
                            var wheelMode = false
                            var previousCentroid: Offset? = null
                            var accumulatorX = 0f
                            var accumulatorY = 0f
                            var longPressJob: Job? = host.launch {
                                delay(longPressMs)
                                if (!moved && !wheelMode && !longPressFired) {
                                    longPressFired = true
                                    val p = normalizePoint(rect, start)
                                    buttonState.value(p.first, p.second, MouseButton.RIGHT, true)
                                    buttonState.value(p.first, p.second, MouseButton.RIGHT, false)
                                }
                            }
                            try {
                                while (true) {
                                    val event = awaitPointerEvent()
                                    val pressed = event.changes.filter { it.pressed }
                                    if (pressed.isEmpty()) break
                                    if (pressed.size >= 2) {
                                        if (!wheelMode) {
                                            wheelMode = true
                                            longPressJob?.cancel()
                                            previousCentroid = centroidOf(pressed)
                                            accumulatorX = 0f
                                            accumulatorY = 0f
                                        }
                                        val current = centroidOf(pressed)
                                        val prev = previousCentroid ?: current
                                        previousCentroid = current
                                        accumulatorX += current.x - prev.x
                                        accumulatorY -= current.y - prev.y
                                        val stepsX = (accumulatorX / WHEEL_STEP_PX).toInt()
                                        val stepsY = (accumulatorY / WHEEL_STEP_PX).toInt()
                                        if (stepsX != 0 || stepsY != 0) {
                                            accumulatorX -= stepsX * WHEEL_STEP_PX
                                            accumulatorY -= stepsY * WHEEL_STEP_PX
                                            val deltaX = (stepsX * 120).coerceIn(-1200, 1200)
                                            val deltaY = (stepsY * 120).coerceIn(-1200, 1200)
                                            if (deltaX != 0 || deltaY != 0) {
                                                val center = centroidOf(pressed)
                                                val p = normalizePoint(rect, center)
                                                wheelState.value(p.first, p.second, deltaX, deltaY)
                                            }
                                        }
                                        continue
                                    }
                                    if (wheelMode) continue
                                    val change = pressed.first()
                                    if (change.positionChanged()) {
                                        val distance = (change.position - start).getDistance()
                                        if (distance > touchSlop && !moved) {
                                            moved = true
                                            longPressJob?.cancel()
                                            longPressJob = null
                                        }
                                        val p = normalizePoint(rect, change.position)
                                        moveState.value(p.first, p.second)
                                    }
                                }
                            } finally {
                                longPressJob?.cancel()
                            }
                            if (!wheelMode && !moved && !longPressFired) {
                                val p = normalizePoint(rect, start)
                                buttonState.value(p.first, p.second, MouseButton.LEFT, true)
                                buttonState.value(p.first, p.second, MouseButton.LEFT, false)
                            }
                        }
                    }
                },
        ) {
            val bitmap = image ?: return@Canvas
            val rect = fitRect ?: return@Canvas
            drawImage(
                image = bitmap,
                dstOffset = IntOffset(rect.left.roundToInt(), rect.top.roundToInt()),
                dstSize = IntSize(rect.width.roundToInt(), rect.height.roundToInt()),
            )
        }
    }
}

private fun centroidOf(changes: List<androidx.compose.ui.input.pointer.PointerInputChange>): Offset {
    var x = 0f
    var y = 0f
    for (change in changes) {
        x += change.position.x
        y += change.position.y
    }
    val count = changes.size.coerceAtLeast(1)
    return Offset(x / count, y / count)
}
