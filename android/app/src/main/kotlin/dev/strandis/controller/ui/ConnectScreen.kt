package dev.strandis.controller.ui

import android.Manifest
import android.content.pm.PackageManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import dev.strandis.controller.R
import dev.strandis.controller.data.SavedHostsDocument
import dev.strandis.controller.net.VpnStatus
import dev.strandis.controller.protocol.InviteParser
import dev.strandis.controller.protocol.InviteParseResult
import dev.strandis.controller.protocol.ManualInput
import dev.strandis.controller.session.ConnectTarget
import dev.strandis.controller.session.SessionController
import dev.strandis.controller.session.SessionUiState

@Composable
fun ConnectScreen(
    controller: SessionController,
    state: SessionUiState,
    document: SavedHostsDocument,
) {
    var hostText by rememberSaveable { mutableStateOf("") }
    var portText by rememberSaveable { mutableStateOf("7443") }
    var inviteText by rememberSaveable { mutableStateOf("") }
    var invitePin by rememberSaveable { mutableStateOf("") }
    var inviteApplied by rememberSaveable { mutableStateOf(false) }

    val trimmedInvite = inviteText.trim { it <= ' ' }
    val inviteResult = remember(trimmedInvite) {
        if (trimmedInvite.isEmpty()) null else InviteParser.parse(trimmedInvite)
    }
    val normalizedHost = remember(hostText) { ManualInput.normalizeHost(hostText) }
    val port = remember(portText) { ManualInput.parsePort(portText) }
    val busy = state is SessionUiState.Connecting ||
        state is SessionUiState.AwaitingPassword ||
        state is SessionUiState.AwaitingApproval ||
        state is SessionUiState.AwaitingTrust ||
        state is SessionUiState.Closing
    val canConnect = normalizedHost != null && port != null && !busy
    var showScanner by rememberSaveable { mutableStateOf(false) }
    var cameraDenied by rememberSaveable { mutableStateOf(false) }
    val localContext = LocalContext.current
    val context = localContext.applicationContext
    val cameraLauncher = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.RequestPermission(),
    ) { granted ->
        if (granted) {
            cameraDenied = false
            showScanner = true
        } else {
            cameraDenied = true
        }
    }
    val lifecycleOwner = LocalLifecycleOwner.current
    var vpnActive by remember { mutableStateOf(VpnStatus.isVpnActive(context)) }
    DisposableEffect(lifecycleOwner) {
        val observer = LifecycleEventObserver { _, event ->
            if (event == Lifecycle.Event.ON_RESUME) {
                vpnActive = VpnStatus.isVpnActive(context)
            }
        }
        lifecycleOwner.lifecycle.addObserver(observer)
        onDispose { lifecycleOwner.lifecycle.removeObserver(observer) }
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text(
            text = stringResource(R.string.connect_title),
            style = MaterialTheme.typography.titleLarge,
            color = MaterialTheme.colorScheme.onBackground,
        )
        if (vpnActive) {
            Card(
                colors = CardDefaults.cardColors(
                    containerColor = MaterialTheme.colorScheme.secondaryContainer,
                    contentColor = MaterialTheme.colorScheme.onSecondaryContainer,
                ),
            ) {
                Text(
                    text = stringResource(R.string.connect_vpn_warning),
                    style = MaterialTheme.typography.bodySmall,
                    modifier = Modifier.fillMaxWidth().padding(12.dp),
                )
            }
        }
        OutlinedTextField(
            value = hostText,
            onValueChange = {
                hostText = it
                invitePin = ""
                inviteApplied = false
            },
            label = { Text(stringResource(R.string.label_host)) },
            singleLine = true,
            enabled = !busy,
            isError = hostText.isNotBlank() && normalizedHost == null,
            supportingText = if (hostText.isNotBlank() && normalizedHost == null) {
                { Text(stringResource(R.string.connect_invalid_host)) }
            } else null,
            modifier = Modifier.fillMaxWidth(),
        )
        OutlinedTextField(
            value = portText,
            onValueChange = {
                portText = it
                invitePin = ""
                inviteApplied = false
            },
            label = { Text(stringResource(R.string.label_port)) },
            singleLine = true,
            enabled = !busy,
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
            isError = port == null && portText.isNotBlank(),
            supportingText = if (port == null && portText.isNotBlank()) {
                { Text(stringResource(R.string.connect_invalid_port)) }
            } else null,
            modifier = Modifier.fillMaxWidth(),
        )
        OutlinedTextField(
            value = inviteText,
            onValueChange = {
                inviteText = it
                invitePin = ""
                inviteApplied = false
            },
            label = { Text(stringResource(R.string.label_invite)) },
            placeholder = { Text(stringResource(R.string.invite_hint)) },
            enabled = !busy,
            minLines = 2,
            maxLines = 4,
            modifier = Modifier.fillMaxWidth(),
        )
        InvitePreview(result = inviteResult, enabled = !busy) { host, parsedPort, pin ->
            hostText = host
            portText = parsedPort.toString()
            invitePin = pin
            inviteApplied = true
        }
        Button(
            onClick = {
                val granted = ContextCompat.checkSelfPermission(
                    localContext,
                    Manifest.permission.CAMERA,
                ) == PackageManager.PERMISSION_GRANTED
                if (granted) {
                    cameraDenied = false
                    showScanner = true
                } else {
                    cameraLauncher.launch(Manifest.permission.CAMERA)
                }
            },
            enabled = !busy,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Text(stringResource(R.string.qr_scan_button))
        }
        if (cameraDenied) {
            Text(
                text = stringResource(R.string.qr_scan_permission_denied),
                color = MaterialTheme.colorScheme.error,
                style = MaterialTheme.typography.bodySmall,
            )
        }
        if (inviteApplied && invitePin.isNotEmpty()) {
            Text(
                text = stringResource(R.string.invite_applied),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.primary,
            )
        }
        Button(
            onClick = {
                val host = normalizedHost ?: return@Button
                val targetPort = port ?: return@Button
                controller.connect(
                    ConnectTarget(
                        host = host,
                        port = targetPort,
                        invitePin = invitePin.ifEmpty { null },
                    ),
                )
            },
            enabled = canConnect,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Text(stringResource(R.string.connect_button))
        }
        StatusSection(controller = controller, state = state)
        SavedHostsCard(document = document, enabled = !busy) { host, savedPort ->
            hostText = host
            portText = savedPort.toString()
            invitePin = ""
            inviteApplied = false
            if (!busy) {
                controller.connect(ConnectTarget(host = host, port = savedPort, invitePin = null))
            }
        }
    }

    if (showScanner) {
        QrScannerScreen(
            onScanned = { invite ->
                showScanner = false
                hostText = invite.host
                portText = invite.port.toString()
                invitePin = invite.pin
                inviteApplied = true
            },
            onCancel = { showScanner = false },
        )
    }

    val trust = state as? SessionUiState.AwaitingTrust
    if (trust != null) {
        TrustDialog(state = trust, controller = controller)
    }
}

@Composable
private fun InvitePreview(
    result: InviteParseResult?,
    enabled: Boolean,
    onApply: (String, Int, String) -> Unit,
) {
    when (result) {
        null -> Unit
        is InviteParseResult.Failure -> {
            Text(
                text = stringResource(inviteErrorResource(result.reason)),
                color = MaterialTheme.colorScheme.error,
                style = MaterialTheme.typography.bodySmall,
            )
        }
        is InviteParseResult.Success -> {
            val invite = result.invite
            Card(colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceVariant)) {
                Column(
                    modifier = Modifier.fillMaxWidth().padding(12.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    Text(
                        text = stringResource(R.string.invite_preview_title),
                        style = MaterialTheme.typography.titleSmall,
                    )
                    Text(text = stringResource(R.string.invite_preview_host, invite.host, invite.port))
                    Text(
                        text = stringResource(R.string.invite_preview_code, invite.safetyCode),
                        fontFamily = FontFamily.Monospace,
                    )
                    TextButton(
                        onClick = { onApply(invite.host, invite.port, invite.pin) },
                        enabled = enabled,
                    ) {
                        Text(stringResource(R.string.invite_apply))
                    }
                }
            }
        }
    }
}
