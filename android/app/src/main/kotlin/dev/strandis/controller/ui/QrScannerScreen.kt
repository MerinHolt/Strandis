package dev.strandis.controller.ui

import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.Preview
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.systemBars
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.LocalLifecycleOwner
import dev.strandis.controller.R
import dev.strandis.controller.protocol.Invite
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean

/** Full-screen in-app QR scanner for Strandis invites. */
@Composable
fun QrScannerScreen(
    onScanned: (Invite) -> Unit,
    onCancel: () -> Unit,
) {
    Dialog(
        onDismissRequest = onCancel,
        properties = DialogProperties(usePlatformDefaultWidth = false),
    ) {
        Surface(modifier = Modifier.fillMaxSize(), color = Color(0xFF060607)) {
            QrScannerContent(onScanned = onScanned, onCancel = onCancel)
        }
    }
}

@Composable
private fun QrScannerContent(
    onScanned: (Invite) -> Unit,
    onCancel: () -> Unit,
) {
    val context = LocalContext.current
    val lifecycleOwner = LocalLifecycleOwner.current
    val mainExecutor = remember(context) { ContextCompat.getMainExecutor(context) }
    val analysisExecutor = remember { Executors.newSingleThreadExecutor() }
    val previewView = remember(context) {
        PreviewView(context).apply {
            scaleType = PreviewView.ScaleType.FILL_CENTER
            implementationMode = PreviewView.ImplementationMode.COMPATIBLE
        }
    }
    val done = remember { AtomicBoolean(false) }
    val scannedState = rememberUpdatedState(onScanned)
    var invalidQr by remember { mutableStateOf(false) }
    var cameraError by remember { mutableStateOf(false) }

    DisposableEffect(Unit) {
        onDispose { analysisExecutor.shutdown() }
    }

    DisposableEffect(lifecycleOwner, previewView) {
        var disposed = false
        var provider: ProcessCameraProvider? = null
        val analyzer = QrImageAnalyzer { text ->
            if (done.get()) return@QrImageAnalyzer
            when (val result = QrScanLogic.parsePayload(text)) {
                is QrScanResult.Valid -> {
                    if (done.compareAndSet(false, true)) {
                        mainExecutor.execute { scannedState.value(result.invite) }
                    }
                }
                is QrScanResult.Invalid -> {
                    mainExecutor.execute { if (!done.get()) invalidQr = true }
                }
            }
        }
        val future = ProcessCameraProvider.getInstance(context)
        future.addListener(
            {
                if (disposed) return@addListener
                try {
                    val cameraProvider = future.get()
                    provider = cameraProvider
                    val preview = Preview.Builder().build().also {
                        it.setSurfaceProvider(previewView.surfaceProvider)
                    }
                    val analysis = ImageAnalysis.Builder()
                        .setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
                        .build()
                    analysis.setAnalyzer(analysisExecutor, analyzer)
                    cameraProvider.unbindAll()
                    cameraProvider.bindToLifecycle(
                        lifecycleOwner,
                        CameraSelector.DEFAULT_BACK_CAMERA,
                        preview,
                        analysis,
                    )
                } catch (_: Exception) {
                    mainExecutor.execute { cameraError = true }
                }
            },
            mainExecutor,
        )
        onDispose {
            disposed = true
            done.set(true)
            try {
                provider?.unbindAll()
            } catch (_: Exception) {
                // Provider already released; nothing left to unbind.
            }
        }
    }

    val hasProblem = cameraError || invalidQr
    val message = when {
        cameraError -> stringResource(R.string.qr_scan_camera_error)
        invalidQr -> stringResource(R.string.qr_scan_invalid)
        else -> stringResource(R.string.qr_scan_hint)
    }
    val previewLabel = stringResource(R.string.qr_camera_preview)

    Box(modifier = Modifier.fillMaxSize()) {
        AndroidView(
            factory = { previewView },
            modifier = Modifier
                .fillMaxSize()
                .semantics { contentDescription = previewLabel },
        )
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(150.dp)
                .align(Alignment.TopCenter)
                .background(
                    Brush.verticalGradient(
                        colors = listOf(Color(0x99000000), Color(0x00000000)),
                    ),
                ),
        )
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(200.dp)
                .align(Alignment.BottomCenter)
                .background(
                    Brush.verticalGradient(
                        colors = listOf(Color(0x00000000), Color(0x99000000)),
                    ),
                ),
        )
        Column(
            modifier = Modifier
                .fillMaxSize()
                .windowInsetsPadding(WindowInsets.systemBars)
                .padding(16.dp),
            verticalArrangement = Arrangement.SpaceBetween,
        ) {
            // 90 % dark base + 40 % white border: keeps title and the cancel pill at >=3:1
            // over bright camera frames (matches the message card base below).
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(ConnectGlass.CardShape)
                    .background(Color(0xE60D0D11))
                    .border(1.dp, ConnectGlass.RowBorder, ConnectGlass.CardShape)
                    .padding(start = 18.dp, end = 8.dp, top = 8.dp, bottom = 8.dp),
                horizontalArrangement = Arrangement.spacedBy(10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = stringResource(R.string.qr_scan_title),
                    color = ConnectGlass.Ink1,
                    fontSize = 16.sp,
                    fontWeight = FontWeight.SemiBold,
                    modifier = Modifier
                        .weight(1f)
                        .semantics { heading() },
                )
                ConnectGlassPillButton(
                    text = stringResource(R.string.qr_scan_cancel),
                    onClick = onCancel,
                    kind = ConnectGlassButtonKind.Secondary,
                    minHeight = 48.dp,
                )
            }
            // Strong dark base keeps Ink1 text above 4.5:1 even over a bright camera feed;
            // the live region announces hint/error changes once.
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(ConnectGlass.WellShape)
                    .background(Color(0xE60D0D11))
                    .border(1.dp, Color(0x24FFFFFF), ConnectGlass.WellShape)
                    .semantics { liveRegion = LiveRegionMode.Polite }
                    .padding(6.dp),
            ) {
                ConnectGlassMessage(
                    text = message,
                    tone = if (hasProblem) ConnectGlassTone.Error else ConnectGlassTone.Neutral,
                )
            }
        }
    }
}
