package dev.strandis.controller.ui

import android.os.SystemClock
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.strandis.controller.R
import dev.strandis.controller.protocol.ManualInput
import dev.strandis.controller.session.ConnectionErrorKind
import dev.strandis.controller.session.ErrorInfo
import dev.strandis.controller.session.SessionController
import dev.strandis.controller.session.SessionUiState
import java.util.Locale
import kotlinx.coroutines.delay

/**
 * Glass status card wrapper with 16dp padding and 12dp item spacing.
 * [liveMode] makes TalkBack announce state changes inside the card; pass null for cards
 * that host an editable field so typing is not re-announced.
 */
@Composable
internal fun StatusCard(
    liveMode: LiveRegionMode? = LiveRegionMode.Polite,
    content: @Composable ColumnScope.() -> Unit,
) {
    val modifier = if (liveMode != null) {
        Modifier.semantics { liveRegion = liveMode }
    } else {
        Modifier
    }
    ConnectGlassCard(
        modifier = modifier,
        contentPadding = PaddingValues(16.dp),
        spacing = 12.dp,
        content = content,
    )
}

/** Spinner row with Ink1 status text, shared by connecting and password-sent states. */
@Composable
internal fun StatusBusyRow(text: String) {
    val progressLabel = stringResource(R.string.cd_status_progress)
    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        CircularProgressIndicator(
            modifier = Modifier
                .size(20.dp)
                .semantics { contentDescription = progressLabel },
            color = ConnectGlass.Ink2,
            trackColor = ConnectGlass.Ink4,
            strokeWidth = 2.dp,
        )
        Text(
            text = text,
            color = ConnectGlass.Ink1,
            fontSize = 14.5.sp,
            lineHeight = 20.sp,
            modifier = Modifier.weight(1f),
        )
    }
}

@Composable
internal fun ConnectGlassPasswordCard(state: SessionUiState.AwaitingPassword, controller: SessionController) {
    var password by remember(state.host, state.port) { mutableStateOf("") }
    // Non-live card: only the static heading/status block is a live region, so entering
    // the password state and the "sent" switch are announced, but keystrokes are not.
    StatusCard(liveMode = null) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .semantics { liveRegion = LiveRegionMode.Polite },
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text(
                text = stringResource(R.string.password_title),
                color = ConnectGlass.Ink1,
                fontSize = 16.sp,
                fontWeight = FontWeight.SemiBold,
                modifier = Modifier.semantics { heading() },
            )
            Text(
                text = "${state.hostName} — ${state.host}:${state.port}",
                color = ConnectGlass.Ink2,
                fontSize = 13.sp,
                lineHeight = 18.sp,
            )
            if (state.sent) {
                StatusBusyRow(text = stringResource(R.string.password_sent))
            }
        }
        if (state.sent) {
            ConnectGlassPillButton(
                text = stringResource(R.string.action_cancel),
                onClick = { controller.disconnect() },
                kind = ConnectGlassButtonKind.Secondary,
                minHeight = 48.dp,
                modifier = Modifier.fillMaxWidth(),
            )
        } else {
            ConnectGlassTextField(
                value = password,
                onValueChange = { password = it },
                label = stringResource(R.string.password_hint),
                singleLine = true,
                visualTransformation = PasswordVisualTransformation(),
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password),
                isError = !ManualInput.isValidPassword(password),
                supportingText = if (!ManualInput.isValidPassword(password)) {
                    stringResource(R.string.password_too_long)
                } else null,
                modifier = Modifier.fillMaxWidth(),
            )
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                ConnectGlassPillButton(
                    text = stringResource(R.string.password_send),
                    onClick = {
                        val submitted = password
                        password = ""
                        controller.submitPassword(submitted)
                    },
                    enabled = password.isNotEmpty() && ManualInput.isValidPassword(password),
                    kind = ConnectGlassButtonKind.Primary,
                    minHeight = 48.dp,
                    modifier = Modifier.weight(1f),
                )
                ConnectGlassPillButton(
                    text = stringResource(R.string.action_cancel),
                    onClick = { controller.disconnect() },
                    kind = ConnectGlassButtonKind.Secondary,
                    minHeight = 48.dp,
                )
            }
        }
    }
}

@Composable
internal fun ConnectGlassApprovalCard(state: SessionUiState.AwaitingApproval, controller: SessionController) {
    StatusCard {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            ConnectGlassDot(color = ConnectGlass.Warning, size = 9.dp)
            Text(
                text = stringResource(R.string.awaiting_approval_title),
                color = ConnectGlass.Ink1,
                fontSize = 16.sp,
                fontWeight = FontWeight.SemiBold,
                modifier = Modifier
                    .weight(1f)
                    .semantics { heading() },
            )
        }
        Text(
            text = stringResource(R.string.awaiting_approval_text, "${state.host}:${state.port}"),
            color = ConnectGlass.Ink2,
            fontSize = 14.sp,
            lineHeight = 20.sp,
        )
        ConnectGlassPillButton(
            text = stringResource(R.string.action_cancel),
            onClick = { controller.disconnect() },
            kind = ConnectGlassButtonKind.Secondary,
            minHeight = 48.dp,
            modifier = Modifier.fillMaxWidth(),
        )
    }
}

@Composable
internal fun ConnectGlassErrorCard(info: ErrorInfo, controller: SessionController) {
    var remainingMs by remember(info.kind, info.retryAfterMs) {
        mutableLongStateOf(if (info.kind == ConnectionErrorKind.Locked) info.retryAfterMs ?: 0L else 0L)
    }
    LaunchedEffect(info.kind, info.retryAfterMs) {
        if (info.kind != ConnectionErrorKind.Locked) return@LaunchedEffect
        val total = info.retryAfterMs ?: 0L
        val started = SystemClock.elapsedRealtime()
        while (remainingMs > 0L) {
            delay(200)
            remainingMs = (total - (SystemClock.elapsedRealtime() - started)).coerceAtLeast(0L)
        }
    }
    ConnectGlassCard(
        fill = ConnectGlass.ErrorFill,
        border = ConnectGlass.ErrorBorder,
        contentPadding = PaddingValues(16.dp),
        spacing = 10.dp,
    ) {
        // Assertive live region sits only on the static title + reason so the ticking
        // locked countdown below never re-announces itself.
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .semantics { liveRegion = LiveRegionMode.Assertive },
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                ConnectGlassDot(color = ConnectGlass.Error, size = 9.dp)
                Text(
                    text = stringResource(R.string.error_title),
                    color = ConnectGlass.Ink1,
                    fontSize = 16.sp,
                    fontWeight = FontWeight.SemiBold,
                    modifier = Modifier
                        .weight(1f)
                        .semantics { heading() },
                )
            }
            Text(
                text = stringResource(connectionErrorResource(info.kind)),
                color = ConnectGlass.Ink1,
                fontSize = 14.5.sp,
                lineHeight = 20.sp,
            )
        }
        val showConnectionHints = info.kind == ConnectionErrorKind.Timeout ||
            info.kind == ConnectionErrorKind.Network ||
            info.kind == ConnectionErrorKind.ConnectionClosed
        if (showConnectionHints) {
            Text(
                text = stringResource(R.string.error_destination, info.host, info.port),
                color = ConnectGlass.Ink1,
                fontSize = 13.sp,
                lineHeight = 18.sp,
            )
            Text(
                text = stringResource(R.string.error_hint_connection),
                color = ConnectGlass.Ink1,
                fontSize = 13.sp,
                lineHeight = 18.sp,
            )
        }
        if (info.kind == ConnectionErrorKind.Locked && remainingMs > 0L) {
            val seconds = ((remainingMs + 999L) / 1000L).toInt()
            val formatted = String.format(Locale.ROOT, "%d:%02d", seconds / 60, seconds % 60)
            val countdownLabel = stringResource(R.string.error_locked_wait, formatted)
            // Outside the Assertive live-region block above: TalkBack can focus and read the
            // countdown, but it never auto-announces. State ticks every 200 ms while the
            // exposed label only changes when the displayed second changes.
            Text(
                text = countdownLabel,
                color = ConnectGlass.Ink1,
                fontFamily = FontFamily.Monospace,
                fontSize = 15.sp,
                fontWeight = FontWeight.SemiBold,
                modifier = Modifier.semantics { contentDescription = countdownLabel },
            )
        }
        val detail = info.detail
        if (!detail.isNullOrBlank()) {
            Text(
                text = stringResource(R.string.error_detail, detail.take(256)),
                color = ConnectGlass.Ink1,
                fontSize = 12.5.sp,
                lineHeight = 17.sp,
            )
        }
        if (info.canResetTrust) {
            ConnectGlassPillButton(
                text = stringResource(R.string.error_reset_trust),
                onClick = { controller.resetTrust(info.host, info.port) },
                kind = ConnectGlassButtonKind.Primary,
                minHeight = 48.dp,
                modifier = Modifier.fillMaxWidth(),
            )
        }
        ConnectGlassPillButton(
            text = stringResource(R.string.error_dismiss),
            onClick = { controller.clearError() },
            kind = ConnectGlassButtonKind.Secondary,
            minHeight = 48.dp,
            modifier = Modifier.fillMaxWidth(),
        )
    }
}
