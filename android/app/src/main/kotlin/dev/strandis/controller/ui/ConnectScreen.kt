package dev.strandis.controller.ui

import android.Manifest
import android.content.pm.PackageManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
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

    Box(modifier = Modifier.fillMaxSize()) {
        ConnectGlassBackdrop(modifier = Modifier.matchParentSize())
        Column(
            modifier = Modifier
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .padding(start = 16.dp, end = 16.dp, top = 18.dp, bottom = 28.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            Text(
                text = stringResource(R.string.connect_title),
                color = ConnectGlass.Ink1,
                fontSize = 20.sp,
                fontWeight = FontWeight.SemiBold,
                letterSpacing = (-0.2).sp,
                modifier = Modifier
                    .padding(horizontal = 4.dp, vertical = 2.dp)
                    .semantics { heading() },
            )
            if (vpnActive) {
                ConnectGlassCard(
                    fill = ConnectGlass.WarningFill,
                    border = ConnectGlass.WarningBorder,
                    contentPadding = PaddingValues(14.dp),
                ) {
                    Row(
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                        verticalAlignment = Alignment.Top,
                    ) {
                        ConnectGlassDot(
                            color = ConnectGlass.Warning,
                            modifier = Modifier.padding(top = 5.dp),
                        )
                        Text(
                            text = stringResource(R.string.connect_vpn_warning),
                            color = ConnectGlass.Ink1,
                            fontSize = 13.sp,
                            lineHeight = 18.sp,
                            modifier = Modifier.weight(1f),
                        )
                    }
                }
            }
            ConnectGlassCard(contentPadding = PaddingValues(16.dp), spacing = 14.dp) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                    verticalAlignment = Alignment.Top,
                ) {
                    ConnectGlassTextField(
                        value = hostText,
                        onValueChange = {
                            hostText = it
                            invitePin = ""
                            inviteApplied = false
                        },
                        label = stringResource(R.string.label_host),
                        enabled = !busy,
                        isError = hostText.isNotBlank() && normalizedHost == null,
                        supportingText = if (hostText.isNotBlank() && normalizedHost == null) {
                            stringResource(R.string.connect_invalid_host)
                        } else null,
                        modifier = Modifier.weight(1f),
                    )
                    ConnectGlassTextField(
                        value = portText,
                        onValueChange = {
                            portText = it
                            invitePin = ""
                            inviteApplied = false
                        },
                        label = stringResource(R.string.label_port),
                        enabled = !busy,
                        isError = port == null && portText.isNotBlank(),
                        supportingText = if (port == null && portText.isNotBlank()) {
                            stringResource(R.string.connect_invalid_port)
                        } else null,
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                        modifier = Modifier.width(118.dp),
                    )
                }
                ConnectGlassTextField(
                    value = inviteText,
                    onValueChange = {
                        inviteText = it
                        invitePin = ""
                        inviteApplied = false
                    },
                    label = stringResource(R.string.label_invite),
                    placeholder = stringResource(R.string.invite_hint),
                    enabled = !busy,
                    isError = inviteResult is InviteParseResult.Failure,
                    singleLine = false,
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
            }
            ConnectGlassPillButton(
                text = stringResource(R.string.qr_scan_button),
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
                kind = ConnectGlassButtonKind.Elevated,
                minHeight = 52.dp,
                modifier = Modifier.fillMaxWidth(),
            )
            if (cameraDenied) {
                ConnectGlassMessage(
                    text = stringResource(R.string.qr_scan_permission_denied),
                    tone = ConnectGlassTone.Error,
                    modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
                )
            }
            if (inviteApplied && invitePin.isNotEmpty()) {
                ConnectGlassMessage(
                    text = stringResource(R.string.invite_applied),
                    tone = ConnectGlassTone.Success,
                    modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
                )
            }
            ConnectGlassPillButton(
                text = stringResource(R.string.connect_button),
                onClick = {
                    val host = normalizedHost ?: return@ConnectGlassPillButton
                    val targetPort = port ?: return@ConnectGlassPillButton
                    controller.connect(
                        ConnectTarget(
                            host = host,
                            port = targetPort,
                            invitePin = invitePin.ifEmpty { null },
                        ),
                    )
                },
                enabled = canConnect,
                kind = ConnectGlassButtonKind.Primary,
                minHeight = 54.dp,
                modifier = Modifier.fillMaxWidth(),
            )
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
            ConnectGlassMessage(
                text = stringResource(inviteErrorResource(result.reason)),
                tone = ConnectGlassTone.Error,
                modifier = Modifier.semantics { liveRegion = LiveRegionMode.Assertive },
            )
        }
        is InviteParseResult.Success -> {
            val invite = result.invite
            ConnectGlassWell(contentPadding = PaddingValues(14.dp)) {
                Column(
                    modifier = Modifier.fillMaxWidth(),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text(
                        text = stringResource(R.string.invite_preview_title),
                        color = ConnectGlass.Ink1,
                        fontSize = 14.sp,
                        fontWeight = FontWeight.SemiBold,
                    )
                    Text(
                        text = stringResource(R.string.invite_preview_host, invite.host, invite.port),
                        color = ConnectGlass.Ink2,
                        fontSize = 13.sp,
                        lineHeight = 18.sp,
                    )
                    Text(
                        text = stringResource(R.string.invite_preview_code, invite.safetyCode),
                        color = ConnectGlass.Ink1,
                        fontFamily = FontFamily.Monospace,
                        fontSize = 13.sp,
                        lineHeight = 18.sp,
                    )
                    ConnectGlassPillButton(
                        text = stringResource(R.string.invite_apply),
                        onClick = { onApply(invite.host, invite.port, invite.pin) },
                        enabled = enabled,
                        kind = ConnectGlassButtonKind.Secondary,
                        minHeight = 48.dp,
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
            }
        }
    }
}
