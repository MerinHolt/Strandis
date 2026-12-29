package dev.strandis.controller.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.strandis.controller.R
import dev.strandis.controller.data.ControlMode
import dev.strandis.controller.protocol.StreamRunState
import dev.strandis.controller.session.SessionUiState
import java.util.Locale
import kotlin.math.abs

@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun SessionTopOverlay(
    active: SessionUiState.Active,
    canControl: Boolean,
    zoom: Float,
    menuOpen: Boolean,
    keyboardOn: Boolean,
    keybarVisible: Boolean,
    mode: ControlMode,
    onResetZoom: () -> Unit,
    onToggleMenu: () -> Unit,
    onToggleMode: (ControlMode) -> Unit,
    onOpenSettings: () -> Unit,
    onToggleKeyboard: () -> Unit,
    onToggleKeys: () -> Unit,
    onDisconnect: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Column(
        modifier = modifier
            .fillMaxWidth()
            .background(Brush.verticalGradient(listOf(Color(0x8C000000), Color.Transparent)))
            .statusBarsPadding()
            .padding(horizontal = 12.dp, vertical = 6.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        SessionGlassSurface(
            modifier = Modifier.fillMaxWidth(),
            radius = 50.dp,
            fill = SessionGlassCapsule,
            border = SessionGlassBorderStrong,
        ) {
            Row(
                modifier = Modifier.fillMaxWidth().padding(start = 12.dp, end = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                val stateText = stringResource(streamStateResource(active.streamState))
                Box(
                    modifier = Modifier
                        .size(8.dp)
                        .clip(RoundedCornerShape(50))
                        .background(streamStatusColor(active.streamState))
                        .semantics { contentDescription = stateText },
                )
                Text(
                    text = "${active.host}:${active.port}",
                    color = SessionGlassInk,
                    fontSize = 14.sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
                if (!canControl) ViewOnlyBadge()
                if (abs(zoom - 1f) > 0.01f) {
                    val zoomLabel = String.format(
                        Locale.ROOT,
                        stringResource(R.string.session_zoom_format),
                        zoom,
                    )
                    SessionGlassChip(
                        label = zoomLabel,
                        onClick = onResetZoom,
                        contentDescription = stringResource(R.string.session_zoom_reset_cd),
                    )
                }
                SessionGlassChip(
                    label = stringResource(R.string.session_menu),
                    onClick = onToggleMenu,
                    active = menuOpen,
                    selected = menuOpen,
                    contentDescription = stringResource(R.string.session_menu_cd),
                )
            }
        }
        if (menuOpen) {
            SessionGlassSurface(modifier = Modifier.fillMaxWidth(), radius = 16.dp) {
                Column(
                    modifier = Modifier.fillMaxWidth().padding(12.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text(
                        text = streamSummary(active),
                        color = SessionGlassInk,
                        fontSize = 12.sp,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                    )
                    val touchpadLabel = stringResource(R.string.session_mode_touchpad)
                    val absoluteLabel = stringResource(R.string.session_mode_absolute)
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        SessionGlassChip(
                            label = touchpadLabel,
                            onClick = { onToggleMode(ControlMode.TOUCHPAD) },
                            enabled = canControl,
                            active = mode == ControlMode.TOUCHPAD,
                            selected = mode == ControlMode.TOUCHPAD,
                            role = Role.RadioButton,
                            contentDescription = stringResource(R.string.session_mode_cd, touchpadLabel),
                            modifier = Modifier.weight(1f),
                        )
                        SessionGlassChip(
                            label = absoluteLabel,
                            onClick = { onToggleMode(ControlMode.ABSOLUTE) },
                            enabled = canControl,
                            active = mode == ControlMode.ABSOLUTE,
                            selected = mode == ControlMode.ABSOLUTE,
                            role = Role.RadioButton,
                            contentDescription = stringResource(R.string.session_mode_cd, absoluteLabel),
                            modifier = Modifier.weight(1f),
                        )
                    }
                    FlowRow(
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        SessionGlassChip(
                            label = stringResource(R.string.session_stream_settings),
                            onClick = onOpenSettings,
                        )
                        SessionGlassChip(
                            label = stringResource(R.string.session_keyboard),
                            onClick = onToggleKeyboard,
                            enabled = canControl,
                            active = keyboardOn,
                            selected = keyboardOn,
                            contentDescription = stringResource(R.string.session_keyboard_cd),
                        )
                        SessionGlassChip(
                            label = stringResource(R.string.session_keys),
                            onClick = onToggleKeys,
                            enabled = canControl,
                            active = keybarVisible,
                            selected = keybarVisible,
                            contentDescription = stringResource(R.string.session_keys_cd),
                        )
                    }
                    SessionGlassChip(
                        label = stringResource(R.string.session_disconnect),
                        onClick = onDisconnect,
                        accent = SessionStatusError,
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
            }
        }
    }
}

@Composable
private fun ViewOnlyBadge() {
    val shape = RoundedCornerShape(50)
    Row(
        modifier = Modifier
            .clip(shape)
            .background(SessionViewOnlyFill)
            .border(1.dp, SessionGlassBorder, shape)
            .padding(horizontal = 8.dp, vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(5.dp),
    ) {
        Box(
            modifier = Modifier
                .size(6.dp)
                .clip(RoundedCornerShape(50))
                .background(SessionViewOnlyDot),
        )
        Text(
            text = stringResource(R.string.session_view_only),
            color = SessionGlassInk,
            fontSize = 12.sp,
            fontWeight = FontWeight.Medium,
            maxLines = 1,
        )
    }
}

@Composable
private fun streamSummary(active: SessionUiState.Active): String {
    val stateText = stringResource(streamStateResource(active.streamState))
    val effective = active.effective ?: return stateText
    val effectiveText = stringResource(
        R.string.stream_effective,
        effective.width,
        effective.height,
        effective.fps,
        effective.quality,
    )
    return stringResource(R.string.stream_summary, stateText, effectiveText)
}

private fun streamStatusColor(state: StreamRunState?): Color = when (state) {
    StreamRunState.RUNNING -> SessionStatusOk
    StreamRunState.PAUSED -> SessionStatusWarn
    StreamRunState.ERROR -> SessionStatusError
    StreamRunState.STOPPED -> SessionGlassInkMuted
    null -> SessionStatusWarn
}
