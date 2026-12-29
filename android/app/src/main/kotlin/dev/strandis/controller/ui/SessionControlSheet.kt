package dev.strandis.controller.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.strandis.controller.R
import dev.strandis.controller.data.ControlMode
import dev.strandis.controller.data.ControlSettings
import dev.strandis.controller.protocol.StreamRequest
import dev.strandis.controller.session.SessionController
import dev.strandis.controller.session.SessionUiState
import java.util.Locale
import kotlin.math.roundToInt

private val WIDTH_RANGE = 640..2560
private val FPS_RANGE = 5..24
private val QUALITY_RANGE = 40..85

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun SessionSettingsSheet(
    active: SessionUiState.Active,
    controller: SessionController,
    settings: ControlSettings,
    onDismiss: () -> Unit,
) {
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
        containerColor = StrandisGlass.DialogFill,
        contentColor = SessionGlassInk,
        shape = RoundedCornerShape(topStart = 24.dp, topEnd = 24.dp),
        dragHandle = {
            Box(
                modifier = Modifier
                    .padding(top = 8.dp)
                    .width(36.dp)
                    .height(4.dp)
                    .clip(RoundedCornerShape(50))
                    .background(SessionGlassBorderStrong),
            )
        },
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .navigationBarsPadding()
                .padding(horizontal = 16.dp)
                .padding(bottom = 20.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(1.dp)
                    .background(StrandisGlass.Border),
            )
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text(
                    text = stringResource(R.string.session_settings_title),
                    color = SessionGlassInk,
                    fontSize = 18.sp,
                    fontWeight = FontWeight.SemiBold,
                    modifier = Modifier.weight(1f).semantics { heading() },
                )
                val closeLabel = stringResource(R.string.session_close)
                SessionGlassChip(
                    label = closeLabel,
                    onClick = onDismiss,
                    contentDescription = closeLabel,
                    role = Role.Button,
                )
            }
            StreamSection(active = active, controller = controller, onDismiss = onDismiss)
            ControlSection(settings = settings, controller = controller)
        }
    }
}

@Composable
private fun SectionTitle(text: String) {
    Text(
        text = text,
        color = SessionGlassInk,
        fontSize = 14.sp,
        fontWeight = FontWeight.SemiBold,
        modifier = Modifier.semantics { heading() },
    )
}

@Composable
private fun SliderCaption(text: String) {
    Text(
        text = text,
        color = SessionGlassInkSoft,
        fontSize = 12.sp,
    )
}

@Composable
private fun GlassSlider(
    value: Float,
    onValueChange: (Float) -> Unit,
    valueRange: ClosedFloatingPointRange<Float>,
    label: String,
    valueText: String,
    enabled: Boolean = true,
    onValueChangeFinished: (() -> Unit)? = null,
) {
    Slider(
        value = value,
        onValueChange = onValueChange,
        valueRange = valueRange,
        enabled = enabled,
        onValueChangeFinished = onValueChangeFinished,
        modifier = Modifier.semantics {
            contentDescription = label
            stateDescription = valueText
        },
        colors = SliderDefaults.colors(
            thumbColor = SessionGlassInk,
            activeTrackColor = SessionGlassActiveFill,
            inactiveTrackColor = SessionGlassBorderControl,
            disabledThumbColor = SessionGlassInkDisabled,
            disabledActiveTrackColor = SessionGlassInkDisabled,
            disabledInactiveTrackColor = SessionGlassBorder,
        ),
    )
}

@Composable
private fun StreamSection(
    active: SessionUiState.Active,
    controller: SessionController,
    onDismiss: () -> Unit,
) {
    val requested = active.requested
    var width by remember(requested.maxWidth) {
        mutableFloatStateOf(requested.maxWidth.coerceIn(WIDTH_RANGE).toFloat())
    }
    var fps by remember(requested.maxFps) {
        mutableFloatStateOf(requested.maxFps.coerceIn(FPS_RANGE).toFloat())
    }
    var quality by remember(requested.quality) {
        mutableFloatStateOf(requested.quality.coerceIn(QUALITY_RANGE).toFloat())
    }
    val evenWidth = ((width / 2f).roundToInt() * 2).coerceIn(640, 2560)
    val fpsValue = fps.roundToInt().coerceIn(5, 24)
    val qualityValue = quality.roundToInt().coerceIn(40, 85)
    val widthLabel = stringResource(R.string.stream_width, evenWidth)
    val fpsLabel = stringResource(R.string.stream_fps, fpsValue)
    val qualityLabel = stringResource(R.string.stream_quality, qualityValue)

    SessionGlassSurface(modifier = Modifier.fillMaxWidth(), radius = 16.dp) {
        Column(
            modifier = Modifier.fillMaxWidth().padding(14.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            SectionTitle(stringResource(R.string.session_section_stream))
            SliderCaption(widthLabel)
            GlassSlider(
                value = width,
                onValueChange = { raw ->
                    width = (((raw / 2f).roundToInt() * 2).toFloat()).coerceIn(
                        WIDTH_RANGE.first.toFloat(),
                        WIDTH_RANGE.last.toFloat(),
                    )
                },
                valueRange = WIDTH_RANGE.first.toFloat()..WIDTH_RANGE.last.toFloat(),
                label = widthLabel,
                valueText = widthLabel,
            )
            SliderCaption(fpsLabel)
            GlassSlider(
                value = fps,
                onValueChange = { raw ->
                    fps = raw.roundToInt().toFloat().coerceIn(
                        FPS_RANGE.first.toFloat(),
                        FPS_RANGE.last.toFloat(),
                    )
                },
                valueRange = FPS_RANGE.first.toFloat()..FPS_RANGE.last.toFloat(),
                label = fpsLabel,
                valueText = fpsLabel,
            )
            SliderCaption(qualityLabel)
            GlassSlider(
                value = quality,
                onValueChange = { raw ->
                    quality = raw.roundToInt().toFloat().coerceIn(
                        QUALITY_RANGE.first.toFloat(),
                        QUALITY_RANGE.last.toFloat(),
                    )
                },
                valueRange = QUALITY_RANGE.first.toFloat()..QUALITY_RANGE.last.toFloat(),
                label = qualityLabel,
                valueText = qualityLabel,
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
                    color = SessionGlassInkMuted,
                    fontSize = 12.sp,
                )
            }
            SessionGlassPrimaryButton(
                label = stringResource(R.string.stream_apply),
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
            )
        }
    }
}

@Composable
private fun ControlSection(
    settings: ControlSettings,
    controller: SessionController,
) {
    var local by remember(settings) { mutableStateOf(settings.sanitized()) }
    val sensitivityEnabled = local.mode == ControlMode.TOUCHPAD

    fun apply(next: ControlSettings) {
        val clean = next.sanitized()
        local = clean
        controller.updateControl(clean)
    }

    SessionGlassSurface(modifier = Modifier.fillMaxWidth(), radius = 16.dp) {
        Column(
            modifier = Modifier.fillMaxWidth().padding(14.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            SectionTitle(stringResource(R.string.session_section_control))
            SliderCaption(stringResource(R.string.session_mode_title))
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                SessionGlassChip(
                    label = stringResource(R.string.session_mode_touchpad),
                    onClick = { apply(local.copy(mode = ControlMode.TOUCHPAD)) },
                    active = local.mode == ControlMode.TOUCHPAD,
                    selected = local.mode == ControlMode.TOUCHPAD,
                    role = Role.RadioButton,
                    modifier = Modifier.weight(1f),
                )
                SessionGlassChip(
                    label = stringResource(R.string.session_mode_absolute),
                    onClick = { apply(local.copy(mode = ControlMode.ABSOLUTE)) },
                    active = local.mode == ControlMode.ABSOLUTE,
                    selected = local.mode == ControlMode.ABSOLUTE,
                    role = Role.RadioButton,
                    modifier = Modifier.weight(1f),
                )
            }
            SensitivityRow(
                label = stringResource(R.string.session_sensitivity_x),
                value = local.sensitivityX,
                enabled = sensitivityEnabled,
                onChange = { value -> local = local.copy(sensitivityX = value).sanitized() },
                onCommit = { apply(local) },
            )
            SensitivityRow(
                label = stringResource(R.string.session_sensitivity_y),
                value = local.sensitivityY,
                enabled = sensitivityEnabled,
                onChange = { value -> local = local.copy(sensitivityY = value).sanitized() },
                onCommit = { apply(local) },
            )
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    text = stringResource(R.string.session_control_hint),
                    color = SessionGlassInkSoft,
                    fontSize = 12.sp,
                    modifier = Modifier.weight(1f),
                )
                SessionGlassChip(
                    label = stringResource(R.string.session_sensitivity_reset),
                    onClick = {
                        apply(
                            local.copy(
                                sensitivityX = ControlSettings.DEFAULT_SENSITIVITY,
                                sensitivityY = ControlSettings.DEFAULT_SENSITIVITY,
                            ),
                        )
                    },
                    modifier = Modifier.padding(start = 8.dp),
                )
            }
        }
    }
}

@Composable
private fun SensitivityRow(
    label: String,
    value: Float,
    enabled: Boolean,
    onChange: (Float) -> Unit,
    onCommit: () -> Unit,
) {
    val valueText = String.format(
        Locale.ROOT,
        stringResource(R.string.session_sensitivity_value),
        value,
    )
    Column(modifier = Modifier.fillMaxWidth()) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(
                text = label,
                color = if (enabled) SessionGlassInkSoft else SessionGlassInkMuted,
                fontSize = 12.sp,
                modifier = Modifier.weight(1f),
            )
            Text(
                text = valueText,
                color = if (enabled) SessionGlassInk else SessionGlassInkDisabled,
                fontSize = 12.sp,
                fontWeight = FontWeight.Medium,
            )
        }
        GlassSlider(
            value = value,
            onValueChange = { raw -> onChange(ControlSettings.sanitizeSensitivity(raw)) },
            valueRange = ControlSettings.MIN_SENSITIVITY..ControlSettings.MAX_SENSITIVITY,
            label = label,
            valueText = valueText,
            enabled = enabled,
            onValueChangeFinished = onCommit,
        )
    }
}
