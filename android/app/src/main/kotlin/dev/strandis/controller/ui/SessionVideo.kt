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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.input.pointer.PointerInputChange
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChanged
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import dev.strandis.controller.R
import dev.strandis.controller.data.ControlMode
import dev.strandis.controller.data.ControlSettings
import dev.strandis.controller.protocol.MouseButton
import kotlin.math.roundToInt
import kotlinx.coroutines.Job
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

@Composable
fun SessionVideo(
    frame: Bitmap?,
    control: Boolean,
    settings: ControlSettings,
    sessionKey: String,
    viewport: ViewportState,
    onViewportChange: (ViewportState) -> Unit,
    onMove: (Int, Int) -> Unit,
    onButton: (Int, Int, MouseButton, Boolean) -> Unit,
    onWheel: (Int, Int, Int, Int) -> Unit,
    modifier: Modifier = Modifier,
) {
    var canvasSize by remember { mutableStateOf(IntSize.Zero) }
    val fitRect = remember(frame?.width, frame?.height, canvasSize) {
        if (frame == null) {
            null
        } else {
            SessionViewport.fitRect(frame.width, frame.height, canvasSize.width.toFloat(), canvasSize.height.toFloat())
        }
    }
    val image = remember(frame) { frame?.asImageBitmap() }
    val cursorHolder = remember(sessionKey) { mutableStateOf(CursorAccumulator()) }
    val fitState = rememberUpdatedState(fitRect)
    val canvasState = rememberUpdatedState(canvasSize)
    val viewportState = rememberUpdatedState(viewport)
    val setViewport = rememberUpdatedState(onViewportChange)
    val controlState = rememberUpdatedState(control)
    val settingsState = rememberUpdatedState(settings)
    val moveState = rememberUpdatedState(onMove)
    val buttonState = rememberUpdatedState(onButton)
    val wheelState = rememberUpdatedState(onWheel)

    Box(modifier = modifier.fillMaxSize().background(Color.Black)) {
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
                    val longPressMs = viewConfiguration.longPressTimeoutMillis
                    coroutineScope {
                        val host = this
                        awaitEachGesture {
                            val down = awaitFirstDown(requireUnconsumed = false)
                            val initialFit = fitState.value ?: return@awaitEachGesture
                            val start = down.position
                            val startSettings = settingsState.value
                            val startCanvas = canvasState.value
                            val slop = viewConfiguration.touchSlop
                            var fit = initialFit
                            var viewWidth = startCanvas.width.toFloat()
                            var viewHeight = startCanvas.height.toFloat()
                            var workingViewport = viewportState.value
                            var moved = false
                            var twoFinger = false
                            var multi: TwoFingerGesture? = null
                            val pointerTracker = TwoFingerPointerTracker()
                            var longPressFired = false

                            fun clickPoint(position: Offset): NormalizedPoint {
                                return if (settingsState.value.mode == ControlMode.TOUCHPAD) {
                                    SessionCursorMath.toPoint(cursorHolder.value)
                                } else {
                                    SessionCursorMath.absolutePoint(
                                        fit,
                                        viewWidth,
                                        viewHeight,
                                        workingViewport,
                                        position.x,
                                        position.y,
                                    )
                                }
                            }

                            fun syncAbsoluteCursor(point: NormalizedPoint) {
                                if (settingsState.value.mode == ControlMode.ABSOLUTE) {
                                    cursorHolder.value = SessionCursorMath.fromPoint(point)
                                }
                            }

                            fun emitClick(position: Offset) {
                                if (!controlState.value) return
                                val point = clickPoint(position)
                                syncAbsoluteCursor(point)
                                buttonState.value(point.x, point.y, MouseButton.LEFT, true)
                                buttonState.value(point.x, point.y, MouseButton.LEFT, false)
                            }

                            fun emitRightClick(position: Offset) {
                                if (!controlState.value) return
                                val point = clickPoint(position)
                                syncAbsoluteCursor(point)
                                buttonState.value(point.x, point.y, MouseButton.RIGHT, true)
                                buttonState.value(point.x, point.y, MouseButton.RIGHT, false)
                            }

                            if (controlState.value && startSettings.mode == ControlMode.ABSOLUTE) {
                                val point = SessionCursorMath.absolutePoint(
                                    fit,
                                    viewWidth,
                                    viewHeight,
                                    workingViewport,
                                    start.x,
                                    start.y,
                                )
                                cursorHolder.value = SessionCursorMath.fromPoint(point)
                                moveState.value(point.x, point.y)
                            }

                            val longPressJob: Job? = if (controlState.value) {
                                host.launch {
                                    delay(longPressMs)
                                    if (!moved && !twoFinger && !longPressFired) {
                                        longPressFired = true
                                        emitRightClick(start)
                                    }
                                }
                            } else {
                                null
                            }
                            try {
                                while (true) {
                                    val event = awaitPointerEvent()
                                    val pressed = event.changes.filter { it.pressed }
                                    if (pressed.isEmpty()) break
                                    val latestFit = fitState.value ?: break
                                    val latestCanvas = canvasState.value
                                    if (latestCanvas != startCanvas) {
                                        moved = true
                                        break
                                    }
                                    fit = latestFit
                                    viewWidth = latestCanvas.width.toFloat()
                                    viewHeight = latestCanvas.height.toFloat()
                                    if (pressed.size >= 2) {
                                        twoFinger = true
                                        moved = true
                                        longPressJob?.cancel()
                                        val selection = pointerTracker.select(
                                            pressed.map { it.id.value },
                                        )
                                        val firstChange = selection?.let { sel ->
                                            pressed.firstOrNull { it.id.value == sel.firstId }
                                        }
                                        val secondChange = selection?.let { sel ->
                                            pressed.firstOrNull { it.id.value == sel.secondId }
                                        }
                                        if (selection != null && firstChange != null && secondChange != null) {
                                            val tracked = multi
                                            val gesture = if (selection.fresh || tracked == null) {
                                                TwoFingerGesture().also { multi = it }
                                            } else {
                                                tracked
                                            }
                                            val centroid = centroidOf(firstChange, secondChange)
                                            val span = spanOf(firstChange, secondChange)
                                            val frame = gesture.onFrame(
                                                cx = centroid.x,
                                                cy = centroid.y,
                                                rawSpan = span,
                                                currentScale = workingViewport.scale,
                                                canControl = controlState.value,
                                            )
                                            val zoom = frame.targetScale
                                            if (zoom != null) {
                                                workingViewport = SessionViewport.zoom(
                                                    fit,
                                                    viewWidth,
                                                    viewHeight,
                                                    workingViewport,
                                                    zoom,
                                                    centroid.x,
                                                    centroid.y,
                                                )
                                            }
                                            if (frame.panDx != 0f || frame.panDy != 0f) {
                                                workingViewport = SessionViewport.pan(
                                                    fit,
                                                    viewWidth,
                                                    viewHeight,
                                                    workingViewport,
                                                    frame.panDx,
                                                    frame.panDy,
                                                )
                                            }
                                            if (zoom != null || frame.panDx != 0f || frame.panDy != 0f) {
                                                setViewport.value(workingViewport)
                                            }
                                            if (controlState.value &&
                                                (frame.wheelDeltaX != 0 || frame.wheelDeltaY != 0)
                                            ) {
                                                val point = SessionViewport.inverseNormalize(
                                                    fit,
                                                    viewWidth,
                                                    viewHeight,
                                                    workingViewport,
                                                    centroid.x,
                                                    centroid.y,
                                                )
                                                wheelState.value(
                                                    point.x,
                                                    point.y,
                                                    frame.wheelDeltaX,
                                                    frame.wheelDeltaY,
                                                )
                                            }
                                        }
                                        continue
                                    }
                                    // Fewer than two pointers remain: drop tracked two-finger state so
                                    // placing a finger again starts a fresh gesture without a jump.
                                    pointerTracker.reset()
                                    multi = null
                                    if (twoFinger) continue
                                    if (!controlState.value) continue
                                    val change = pressed.first()
                                    if (change.positionChanged()) {
                                        val distance = (change.position - start).getDistance()
                                        if (distance > slop && !moved) {
                                            moved = true
                                            longPressJob?.cancel()
                                        }
                                        if (moved) {
                                            if (settingsState.value.mode == ControlMode.TOUCHPAD) {
                                                val dx = change.position.x - change.previousPosition.x
                                                val dy = change.position.y - change.previousPosition.y
                                                val current = settingsState.value
                                                val next = SessionCursorMath.touchpadMove(
                                                    cursorHolder.value,
                                                    dx,
                                                    dy,
                                                    viewWidth,
                                                    viewHeight,
                                                    current.sensitivityX,
                                                    current.sensitivityY,
                                                )
                                                cursorHolder.value = next
                                                val point = SessionCursorMath.toPoint(next)
                                                moveState.value(point.x, point.y)
                                            } else {
                                                val point = SessionCursorMath.absolutePoint(
                                                    fit,
                                                    viewWidth,
                                                    viewHeight,
                                                    workingViewport,
                                                    change.position.x,
                                                    change.position.y,
                                                )
                                                cursorHolder.value = SessionCursorMath.fromPoint(point)
                                                moveState.value(point.x, point.y)
                                            }
                                        }
                                    }
                                }
                            } finally {
                                longPressJob?.cancel()
                            }
                            if (!twoFinger && !moved && !longPressFired) {
                                emitClick(start)
                            }
                        }
                    }
                },
        ) {
            val bitmap = image ?: return@Canvas
            val fit = fitRect ?: return@Canvas
            val rect = SessionViewport.displayRect(fit, size.width, size.height, viewport)
            val left = rect.left.roundToInt()
            val top = rect.top.roundToInt()
            val right = (rect.left + rect.width).roundToInt()
            val bottom = (rect.top + rect.height).roundToInt()
            if (right <= left || bottom <= top) return@Canvas
            clipRect(left.toFloat(), top.toFloat(), right.toFloat(), bottom.toFloat()) {
                drawImage(
                    image = bitmap,
                    dstOffset = IntOffset(left, top),
                    dstSize = IntSize(right - left, bottom - top),
                )
            }
        }
    }
}

private fun centroidOf(first: PointerInputChange, second: PointerInputChange): Offset =
    Offset(
        (first.position.x + second.position.x) / 2f,
        (first.position.y + second.position.y) / 2f,
    )

private fun spanOf(first: PointerInputChange, second: PointerInputChange): Float =
    (first.position - second.position).getDistance()
