package dev.strandis.controller.ui

import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.strandis.controller.R
import dev.strandis.controller.data.SavedHost
import dev.strandis.controller.data.SavedHostsDocument
import dev.strandis.controller.session.SessionController
import dev.strandis.controller.session.SessionUiState

@Composable
internal fun SavedHostsCard(
    document: SavedHostsDocument,
    enabled: Boolean,
    onPick: (String, Int) -> Unit,
) {
    ConnectGlassCard(contentPadding = PaddingValues(16.dp), spacing = 10.dp) {
        Text(
            text = stringResource(R.string.saved_hosts_title),
            color = ConnectGlass.Ink1,
            fontSize = 16.sp,
            fontWeight = FontWeight.SemiBold,
            modifier = Modifier.semantics { heading() },
        )
        if (document.hosts.isEmpty()) {
            Text(
                text = stringResource(R.string.saved_hosts_empty),
                color = ConnectGlass.Ink3,
                fontSize = 13.sp,
                lineHeight = 18.sp,
            )
        }
        document.hosts.sortedByDescending { it.lastConnectedAt }.forEach { saved ->
            SavedHostRow(saved = saved, enabled = enabled, onPick = onPick)
        }
    }
}

@Composable
private fun SavedHostRow(
    saved: SavedHost,
    enabled: Boolean,
    onPick: (String, Int) -> Unit,
) {
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val fill = if (pressed) ConnectGlass.FieldFillFocused else ConnectGlass.WellFill
    val border = if (pressed) ConnectGlass.RowBorderStrong else ConnectGlass.RowBorder
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .alpha(if (enabled) 1f else 0.5f)
            .clip(ConnectGlass.WellShape)
            .background(fill)
            .border(1.dp, border, ConnectGlass.WellShape)
            .clickable(
                interactionSource = interaction,
                indication = LocalIndication.current,
                enabled = enabled,
                role = Role.Button,
                onClick = { onPick(saved.host, saved.port) },
            )
            .padding(horizontal = 12.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        // Decorative avatar: the label text right next to it already carries the name.
        Box(
            modifier = Modifier
                .size(38.dp)
                .clip(CircleShape)
                .background(Color(0x14FFFFFF))
                .border(1.dp, ConnectGlass.WellBorder, CircleShape)
                .clearAndSetSemantics { },
            contentAlignment = Alignment.Center,
        ) {
            Text(
                text = saved.label.trim().take(1).uppercase().ifEmpty { "•" },
                color = ConnectGlass.Ink1,
                fontSize = 15.sp,
                fontWeight = FontWeight.SemiBold,
            )
        }
        Column(
            modifier = Modifier.weight(1f),
            verticalArrangement = Arrangement.spacedBy(2.dp),
        ) {
            Text(
                text = saved.label,
                color = ConnectGlass.Ink1,
                fontSize = 14.5.sp,
                lineHeight = 19.sp,
                fontWeight = FontWeight.Medium,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                text = "${saved.host}:${saved.port}",
                color = ConnectGlass.Ink2,
                fontSize = 12.5.sp,
                lineHeight = 16.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                text = stringResource(R.string.saved_host_code, saved.safetyCode),
                color = ConnectGlass.Ink3,
                fontSize = 12.sp,
                lineHeight = 16.sp,
                fontFamily = FontFamily.Monospace,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        // Decorative chevron: hidden from TalkBack so the row reads as label + host + code.
        Text(
            text = "›",
            color = ConnectGlass.Ink3,
            fontSize = 20.sp,
            fontWeight = FontWeight.Medium,
            modifier = Modifier.clearAndSetSemantics { },
        )
    }
}

@Composable
internal fun StatusSection(controller: SessionController, state: SessionUiState) {
    when (state) {
        is SessionUiState.Connecting -> {
            StatusCard {
                StatusBusyRow(text = stringResource(R.string.status_connecting, state.host, state.port))
                ConnectGlassPillButton(
                    text = stringResource(R.string.action_cancel),
                    onClick = { controller.disconnect() },
                    kind = ConnectGlassButtonKind.Secondary,
                    minHeight = 48.dp,
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        }
        is SessionUiState.Closing -> {
            StatusCard {
                StatusBusyRow(text = stringResource(R.string.status_closing))
            }
        }
        is SessionUiState.AwaitingPassword -> ConnectGlassPasswordCard(state = state, controller = controller)
        is SessionUiState.AwaitingApproval -> ConnectGlassApprovalCard(state = state, controller = controller)
        is SessionUiState.Error -> ConnectGlassErrorCard(info = state.info, controller = controller)
        else -> Unit
    }
}
