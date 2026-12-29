package dev.strandis.controller.ui

import android.graphics.Bitmap
import android.widget.EditText
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Slider
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.strandis.controller.R
import dev.strandis.controller.protocol.StreamRequest
import dev.strandis.controller.session.SessionController
import dev.strandis.controller.session.SessionUiState
import kotlin.math.roundToInt

@Composable
fun SessionScreen(
    controller: SessionController,
    state: SessionUiState,
    frame: Bitmap?,
    onGoConnect: () -> Unit,
) {
    val active = state as? SessionUiState.Active
    if (active == null) {
        NoActiveSession(onGoConnect = onGoConnect)
        return
    }
    ActiveSession(controller = controller, active = active, frame = frame)
}

@Composable
private fun NoActiveSession(onGoConnect: () -> Unit) {
    Column(
        modifier = Modifier.fillMaxSize().padding(24.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(
            text = stringResource(R.string.session_no_active_title),
            style = MaterialTheme.typography.titleLarge,
        )
        Text(
            text = stringResource(R.string.session_no_active_text),
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(top = 8.dp, bottom = 16.dp),
        )
        Button(onClick = onGoConnect) {
            Text(stringResource(R.string.session_go_connect))
        }
    }
}

@OptIn(ExperimentalComposeUiApi::class)
@Composable
private fun ActiveSession(
    controller: SessionController,
    active: SessionUiState.Active,
    frame: Bitmap?,
) {
    var showSheet by remember { mutableStateOf(false) }
    var keyboardOn by remember { mutableStateOf(false) }
    var stickyCtrl by remember { mutableStateOf(false) }
    var stickyAlt by remember { mutableStateOf(false) }
    var stickyShift by remember { mutableStateOf(false) }
    var imeField by remember { mutableStateOf<EditText?>(null) }
    val keyboard = LocalSoftwareKeyboardController.current
    val canControl = active.control

    fun pressKey(code: String) {
        val mods = ArrayList<String>(3)
        if (stickyCtrl) mods.add("ControlLeft")
        if (stickyAlt) mods.add("AltLeft")
        if (stickyShift) mods.add("ShiftLeft")
        for (modifier in mods) controller.key(modifier, true)
        controller.key(code, true)
        controller.key(code, false)
        for (modifier in mods.asReversed()) controller.key(modifier, false)
        stickyCtrl = false
        stickyAlt = false
        stickyShift = false
    }

    val imeBridge = rememberImeBridge(
        onText = { text ->
            if (!stickyCtrl && !stickyAlt) {
                if (stickyShift) stickyShift = false
                controller.text(text)
            }
        },
        onKey = { code -> pressKey(code) },
    )

    LaunchedEffect(keyboardOn, canControl) {
        if (keyboardOn && canControl) {
            imeField?.requestFocus()
            keyboard?.show()
        } else {
            imeField?.clearFocus()
            if (!keyboardOn) keyboard?.hide()
        }
    }
    LaunchedEffect(canControl) {
        if (!canControl) {
            keyboardOn = false
            stickyCtrl = false
            stickyAlt = false
            stickyShift = false
        }
    }

    Box(modifier = Modifier.fillMaxSize().imePadding()) {
        Column(modifier = Modifier.fillMaxSize()) {
            Column(
                modifier = Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 6.dp),
                verticalArrangement = Arrangement.spacedBy(2.dp),
            ) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        text = "${active.host}:${active.port}",
                        style = MaterialTheme.typography.titleMedium,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f),
                    )
                    if (!canControl) {
                        ViewOnlyBadge()
                    }
                }
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        text = stringResource(streamStateResource(active.streamState)),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    val effective = active.effective
                    if (effective != null) {
                        Text(
                            text = " · " + stringResource(
                                R.string.stream_effective,
                                effective.width,
                                effective.height,
                                effective.fps,
                                effective.quality,
                            ),
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
                Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                    TextButton(onClick = { showSheet = true }) {
                        Text(stringResource(R.string.session_stream_settings))
                    }
                    TextButton(
                        onClick = { keyboardOn = !keyboardOn },
                        enabled = canControl,
                    ) {
                        Text(stringResource(R.string.session_keyboard))
                    }
                    TextButton(onClick = { controller.disconnect() }) {
                        Text(stringResource(R.string.session_disconnect))
                    }
                }
            }
            Box(modifier = Modifier.weight(1f).fillMaxWidth()) {
                SessionVideo(
                    frame = frame,
                    control = canControl,
                    onMove = controller::pointerMove,
                    onButton = controller::pointerButton,
                    onWheel = controller::wheel,
                )
            }
            if (canControl) {
                if (stickyCtrl || stickyAlt || stickyShift) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier.padding(horizontal = 12.dp),
                    ) {
                        val held = buildList {
                            if (stickyCtrl) add(stringResource(R.string.key_ctrl))
                            if (stickyAlt) add(stringResource(R.string.key_alt))
                            if (stickyShift) add(stringResource(R.string.key_shift))
                        }.joinToString(" + ")
                        Text(
                            text = stringResource(R.string.session_sticky_hint, held),
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.primary,
                            modifier = Modifier.weight(1f),
                        )
                        TextButton(onClick = {
                            stickyCtrl = false
                            stickyAlt = false
                            stickyShift = false
                        }) {
                            Text(stringResource(R.string.session_sticky_clear))
                        }
                    }
                }
                SessionKeyBar(
                    enabled = canControl,
                    stickyCtrl = stickyCtrl,
                    stickyAlt = stickyAlt,
                    stickyShift = stickyShift,
                    onToggleCtrl = { stickyCtrl = !stickyCtrl },
                    onToggleAlt = { stickyAlt = !stickyAlt },
                    onToggleShift = { stickyShift = !stickyShift },
                    onKey = { code -> pressKey(code) },
                )
            }
        }
        HiddenImeField(bridge = imeBridge, onFieldReady = { imeField = it })
    }

    if (showSheet) {
        StreamSettingsSheet(active = active, controller = controller) { showSheet = false }
    }
}

@Composable
private fun ViewOnlyBadge() {
    Box(
        modifier = Modifier
            .clip(RoundedCornerShape(6.dp))
            .background(MaterialTheme.colorScheme.secondaryContainer)
            .padding(horizontal = 8.dp, vertical = 3.dp),
    ) {
        Text(
            text = stringResource(R.string.session_view_only),
            style = MaterialTheme.typography.labelMedium,
            color = MaterialTheme.colorScheme.onSecondaryContainer,
        )
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun StreamSettingsSheet(
    active: SessionUiState.Active,
    controller: SessionController,
    onDismiss: () -> Unit,
) {
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    var width by remember(active.requested.maxWidth) {
        mutableFloatStateOf(active.requested.maxWidth.toFloat())
    }
    var fps by remember(active.requested.maxFps) {
        mutableFloatStateOf(active.requested.maxFps.toFloat())
    }
    var quality by remember(active.requested.quality) {
        mutableFloatStateOf(active.requested.quality.toFloat())
    }
    val evenWidth = ((width / 2f).roundToInt() * 2).coerceIn(640, 2560)
    val fpsValue = fps.roundToInt().coerceIn(5, 24)
    val qualityValue = quality.roundToInt().coerceIn(40, 85)

    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = sheetState) {
        Column(
            modifier = Modifier.fillMaxWidth().padding(16.dp).navigationBarsPadding(),
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            Text(
                text = stringResource(R.string.stream_settings_title),
                style = MaterialTheme.typography.titleLarge,
            )
            Text(stringResource(R.string.stream_width, evenWidth))
            Slider(
                value = width,
                onValueChange = { raw ->
                    width = (((raw / 2f).roundToInt() * 2).toFloat()).coerceIn(640f, 2560f)
                },
                valueRange = 640f..2560f,
            )
            Text(stringResource(R.string.stream_fps, fpsValue))
            Slider(
                value = fps,
                onValueChange = { raw -> fps = raw.roundToInt().toFloat().coerceIn(5f, 24f) },
                valueRange = 5f..24f,
            )
            Text(stringResource(R.string.stream_quality, qualityValue))
            Slider(
                value = quality,
                onValueChange = { raw -> quality = raw.roundToInt().toFloat().coerceIn(40f, 85f) },
                valueRange = 40f..85f,
            )
            val effective = active.effective
            if (effective != null) {
                Text(
                    text = stringResource(
                        R.string.stream_effective,
                        effective.width,
                        effective.height,
                        effective.fps,
                        effective.quality,
                    ),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            Button(
                onClick = {
                    controller.configureStream(
                        StreamRequest(
                            maxWidth = evenWidth,
                            maxFps = fpsValue,
                            quality = qualityValue,
                        ),
                    )
                    onDismiss()
                },
                modifier = Modifier.fillMaxWidth().padding(top = 8.dp),
            ) {
                Text(stringResource(R.string.stream_apply))
            }
        }
    }
}
