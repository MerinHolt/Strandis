package dev.strandis.controller.ui

import android.os.SystemClock
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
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
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.strandis.controller.R
import dev.strandis.controller.data.SavedHostsDocument
import dev.strandis.controller.protocol.ManualInput
import dev.strandis.controller.session.ConnectionErrorKind
import dev.strandis.controller.session.ErrorInfo
import dev.strandis.controller.session.SessionController
import dev.strandis.controller.session.SessionUiState
import java.util.Locale
import kotlinx.coroutines.delay

@Composable
internal fun SavedHostsCard(
    document: SavedHostsDocument,
    enabled: Boolean,
    onPick: (String, Int) -> Unit,
) {
    Card(colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surface)) {
        Column(
            modifier = Modifier.fillMaxWidth().padding(12.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Text(
                text = stringResource(R.string.saved_hosts_title),
                style = MaterialTheme.typography.titleMedium,
            )
            if (document.hosts.isEmpty()) {
                Text(
                    text = stringResource(R.string.saved_hosts_empty),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            document.hosts.sortedByDescending { it.lastConnectedAt }.forEach { saved ->
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clickable(enabled = enabled) { onPick(saved.host, saved.port) }
                        .padding(vertical = 4.dp),
                ) {
                    Text(text = saved.label, style = MaterialTheme.typography.bodyLarge)
                    Text(
                        text = "${saved.host}:${saved.port}",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    Text(
                        text = stringResource(R.string.saved_host_code, saved.safetyCode),
                        style = MaterialTheme.typography.bodySmall,
                        fontFamily = FontFamily.Monospace,
                    )
                }
            }
        }
    }
}

@Composable
internal fun StatusSection(controller: SessionController, state: SessionUiState) {
    when (state) {
        is SessionUiState.Connecting -> {
            StatusCard {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    CircularProgressIndicator(modifier = Modifier.size(20.dp), strokeWidth = 2.dp)
                    Text(
                        text = stringResource(R.string.status_connecting, state.host, state.port),
                        modifier = Modifier.padding(start = 12.dp),
                    )
                }
                TextButton(onClick = { controller.disconnect() }) {
                    Text(stringResource(R.string.action_cancel))
                }
            }
        }
        is SessionUiState.Closing -> {
            StatusCard {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    CircularProgressIndicator(modifier = Modifier.size(20.dp), strokeWidth = 2.dp)
                    Text(
                        text = stringResource(R.string.status_closing),
                        modifier = Modifier.padding(start = 12.dp),
                    )
                }
            }
        }
        is SessionUiState.AwaitingPassword -> PasswordCard(state = state, controller = controller)
        is SessionUiState.AwaitingApproval -> ApprovalCard(state = state, controller = controller)
        is SessionUiState.Error -> ErrorCard(info = state.info, controller = controller)
        else -> Unit
    }
}

@Composable
private fun StatusCard(content: @Composable () -> Unit) {
    Card(colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surface)) {
        Column(
            modifier = Modifier.fillMaxWidth().padding(12.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            content()
        }
    }
}

@Composable
private fun PasswordCard(state: SessionUiState.AwaitingPassword, controller: SessionController) {
    var password by remember(state.host, state.port) { mutableStateOf("") }
    StatusCard {
        Text(
            text = stringResource(R.string.password_title),
            style = MaterialTheme.typography.titleMedium,
        )
        Text(
            text = "${state.hostName} — ${state.host}:${state.port}",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        if (state.sent) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                CircularProgressIndicator(modifier = Modifier.size(20.dp), strokeWidth = 2.dp)
                Text(
                    text = stringResource(R.string.password_sent),
                    modifier = Modifier.padding(start = 12.dp),
                )
            }
            TextButton(onClick = { controller.disconnect() }) {
                Text(stringResource(R.string.action_cancel))
            }
        } else {
            OutlinedTextField(
                value = password,
                onValueChange = { password = it },
                label = { Text(stringResource(R.string.password_hint)) },
                singleLine = true,
                visualTransformation = PasswordVisualTransformation(),
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password),
                isError = !ManualInput.isValidPassword(password),
                supportingText = if (!ManualInput.isValidPassword(password)) {
                    { Text(stringResource(R.string.password_too_long)) }
                } else null,
                modifier = Modifier.fillMaxWidth(),
            )
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Button(
                    onClick = {
                        val submitted = password
                        password = ""
                        controller.submitPassword(submitted)
                    },
                    enabled = password.isNotEmpty() && ManualInput.isValidPassword(password),
                ) {
                    Text(stringResource(R.string.password_send))
                }
                TextButton(onClick = { controller.disconnect() }) {
                    Text(stringResource(R.string.action_cancel))
                }
            }
        }
    }
}

@Composable
private fun ApprovalCard(state: SessionUiState.AwaitingApproval, controller: SessionController) {
    StatusCard {
        Text(
            text = stringResource(R.string.awaiting_approval_title),
            style = MaterialTheme.typography.titleMedium,
        )
        Text(text = stringResource(R.string.awaiting_approval_text, "${state.host}:${state.port}"))
        TextButton(onClick = { controller.disconnect() }) {
            Text(stringResource(R.string.action_cancel))
        }
    }
}

@Composable
private fun ErrorCard(info: ErrorInfo, controller: SessionController) {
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
    Card(colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.errorContainer)) {
        Column(
            modifier = Modifier.fillMaxWidth().padding(12.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Text(
                text = stringResource(R.string.error_title),
                style = MaterialTheme.typography.titleMedium,
                color = MaterialTheme.colorScheme.onErrorContainer,
            )
            Text(
                text = stringResource(connectionErrorResource(info.kind)),
                color = MaterialTheme.colorScheme.onErrorContainer,
            )
            val showConnectionHints = info.kind == ConnectionErrorKind.Timeout ||
                info.kind == ConnectionErrorKind.Network ||
                info.kind == ConnectionErrorKind.ConnectionClosed
            if (showConnectionHints) {
                Text(
                    text = stringResource(R.string.error_destination, info.host, info.port),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onErrorContainer,
                )
                Text(
                    text = stringResource(R.string.error_hint_connection),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onErrorContainer,
                )
            }
            if (info.kind == ConnectionErrorKind.Locked && remainingMs > 0L) {
                val seconds = ((remainingMs + 999L) / 1000L).toInt()
                val formatted = String.format(Locale.ROOT, "%d:%02d", seconds / 60, seconds % 60)
                Text(
                    text = stringResource(R.string.error_locked_wait, formatted),
                    color = MaterialTheme.colorScheme.onErrorContainer,
                    fontFamily = FontFamily.Monospace,
                )
            }
            val detail = info.detail
            if (!detail.isNullOrBlank()) {
                Text(
                    text = stringResource(R.string.error_detail, detail.take(256)),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onErrorContainer,
                )
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                if (info.canResetTrust) {
                    Button(onClick = { controller.resetTrust(info.host, info.port) }) {
                        Text(stringResource(R.string.error_reset_trust))
                    }
                }
                TextButton(onClick = { controller.clearError() }) {
                    Text(stringResource(R.string.error_dismiss))
                }
            }
        }
    }
}

@Composable
internal fun TrustDialog(state: SessionUiState.AwaitingTrust, controller: SessionController) {
    var savePin by remember(state.pin) { mutableStateOf(true) }
    AlertDialog(
        onDismissRequest = { controller.disconnect() },
        title = { Text(stringResource(R.string.trust_title)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(stringResource(R.string.trust_destination, state.host, state.port))
                Text(stringResource(R.string.trust_hostname, state.hostName))
                Text(
                    text = stringResource(R.string.trust_code_label),
                    style = MaterialTheme.typography.labelLarge,
                )
                Text(
                    text = state.safetyCode,
                    fontFamily = FontFamily.Monospace,
                    fontWeight = FontWeight.Bold,
                    fontSize = 22.sp,
                    letterSpacing = 1.5.sp,
                    color = MaterialTheme.colorScheme.primary,
                )
                Text(
                    text = stringResource(R.string.trust_hint),
                    style = MaterialTheme.typography.bodySmall,
                )
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Checkbox(checked = savePin, onCheckedChange = { savePin = it })
                    Text(stringResource(R.string.trust_save_pin))
                }
            }
        },
        confirmButton = {
            Button(onClick = { controller.confirmTrust(savePin) }) {
                Text(stringResource(R.string.trust_confirm))
            }
        },
        dismissButton = {
            TextButton(onClick = { controller.disconnect() }) {
                Text(stringResource(R.string.action_cancel))
            }
        },
    )
}
