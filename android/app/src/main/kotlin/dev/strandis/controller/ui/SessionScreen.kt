package dev.strandis.controller.ui

import android.graphics.Bitmap
import android.widget.EditText
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.strandis.controller.R
import dev.strandis.controller.data.ControlSettings
import dev.strandis.controller.session.SessionController
import dev.strandis.controller.session.SessionUiState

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
    val settings by controller.control.collectAsStateWithLifecycle()
    var showSheet by remember { mutableStateOf(false) }
    var menuOpen by remember { mutableStateOf(false) }
    var keyboardOn by remember { mutableStateOf(false) }
    var keybarVisible by remember { mutableStateOf(false) }
    var stickyCtrl by remember { mutableStateOf(false) }
    var stickyAlt by remember { mutableStateOf(false) }
    var stickyShift by remember { mutableStateOf(false) }
    var imeField by remember { mutableStateOf<EditText?>(null) }
    var viewport by remember { mutableStateOf(ViewportState()) }
    val keyboard = LocalSoftwareKeyboardController.current
    val canControl = active.control
    val sessionKey = "${active.host}:${active.port}:${active.sessionId}"

    LaunchedEffect(sessionKey) {
        viewport = ViewportState()
        menuOpen = false
        keybarVisible = false
        keyboardOn = false
        stickyCtrl = false
        stickyAlt = false
        stickyShift = false
    }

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

    fun applyControl(next: ControlSettings) {
        controller.updateControl(next.sanitized())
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
            keybarVisible = false
            menuOpen = false
            stickyCtrl = false
            stickyAlt = false
            stickyShift = false
        }
    }

    ImmersiveSessionEffect()

    Box(modifier = Modifier.fillMaxSize().background(Color.Black)) {
        SessionVideo(
            frame = frame,
            control = canControl,
            settings = settings,
            sessionKey = sessionKey,
            viewport = viewport,
            onViewportChange = { next -> viewport = next },
            onMove = controller::pointerMove,
            onButton = controller::pointerButton,
            onWheel = controller::wheel,
            modifier = Modifier.fillMaxSize(),
        )
        SessionTopOverlay(
            active = active,
            canControl = canControl,
            zoom = viewport.scale,
            menuOpen = menuOpen,
            keyboardOn = keyboardOn,
            keybarVisible = keybarVisible,
            mode = settings.mode,
            onResetZoom = { viewport = ViewportState() },
            onToggleMenu = { menuOpen = !menuOpen },
            onToggleMode = { nextMode -> applyControl(settings.copy(mode = nextMode)) },
            onOpenSettings = {
                menuOpen = false
                showSheet = true
            },
            onToggleKeyboard = {
                menuOpen = false
                keyboardOn = !keyboardOn
                if (keyboardOn) keybarVisible = true
            },
            onToggleKeys = { keybarVisible = !keybarVisible },
            onDisconnect = { controller.disconnect() },
            modifier = Modifier.align(Alignment.TopCenter),
        )
        val showKeybar = canControl &&
            (keybarVisible || keyboardOn || stickyCtrl || stickyAlt || stickyShift)
        if (showKeybar) {
            SessionBottomOverlay(
                stickyCtrl = stickyCtrl,
                stickyAlt = stickyAlt,
                stickyShift = stickyShift,
                onToggleCtrl = { stickyCtrl = !stickyCtrl },
                onToggleAlt = { stickyAlt = !stickyAlt },
                onToggleShift = { stickyShift = !stickyShift },
                onClearSticky = {
                    stickyCtrl = false
                    stickyAlt = false
                    stickyShift = false
                },
                onKey = { code -> pressKey(code) },
                modifier = Modifier.align(Alignment.BottomCenter),
            )
        }
        HiddenImeField(bridge = imeBridge, onFieldReady = { imeField = it })
    }

    if (showSheet) {
        SessionSettingsSheet(
            active = active,
            controller = controller,
            settings = settings,
            onDismiss = { showSheet = false },
        )
    }
}
