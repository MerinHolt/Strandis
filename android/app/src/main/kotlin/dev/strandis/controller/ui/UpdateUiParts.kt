package dev.strandis.controller.ui

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import dev.strandis.controller.R
import dev.strandis.controller.updater.UpdateController
import dev.strandis.controller.updater.UpdateUiState
import java.time.OffsetDateTime
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Locale

internal const val MAX_NOTES_CHARS = 600

@Composable
internal fun AvailableSection(
    state: UpdateUiState.Available,
    onDownload: () -> Unit,
) {
    val info = state.info
    Text(
        text = stringResource(R.string.update_available, info.versionName),
        style = MaterialTheme.typography.bodyMedium,
        color = StrandisInk.Secondary,
    )
    val notes = boundedNotes(info.notes)
    if (notes.isNotEmpty()) {
        Text(
            text = stringResource(R.string.update_notes_title),
            style = MaterialTheme.typography.labelLarge,
            color = StrandisInk.Primary,
        )
        Text(
            text = notes,
            style = MaterialTheme.typography.bodySmall,
            color = StrandisInk.Tertiary,
        )
    }
    val published = formatPublishedDate(info.publishedAt)
    if (published.isNotEmpty()) {
        Text(
            text = stringResource(R.string.update_published_at, published),
            style = MaterialTheme.typography.bodySmall,
            color = StrandisInk.Tertiary,
        )
    }
    GlassPrimaryButton(onClick = onDownload) {
        Text(stringResource(R.string.update_button))
    }
}

@Composable
internal fun DownloadProgress(state: UpdateUiState.Downloading) {
    val percent = state.percent
    val progressDescription = stringResource(R.string.update_downloading_progress_cd)
    Text(
        text = if (percent != null) {
            stringResource(R.string.update_downloading_percent, percent)
        } else {
            stringResource(R.string.update_downloading)
        },
        style = MaterialTheme.typography.bodyMedium,
        color = StrandisInk.Secondary,
    )
    val progressModifier = Modifier
        .fillMaxWidth()
        .semantics { contentDescription = progressDescription }
    if (percent != null) {
        LinearProgressIndicator(
            progress = { percent / 100f },
            modifier = progressModifier,
            color = StrandisInk.Primary,
            trackColor = GlassTrack,
        )
    } else {
        LinearProgressIndicator(
            modifier = progressModifier,
            color = StrandisInk.Primary,
            trackColor = GlassTrack,
        )
    }
    if (state.totalBytes > 0L) {
        Text(
            text = stringResource(
                R.string.update_downloading_bytes,
                formatMegabytes(state.downloadedBytes),
                formatMegabytes(state.totalBytes),
            ),
            style = MaterialTheme.typography.bodySmall,
            color = StrandisInk.Tertiary,
        )
    }
}

@Composable
internal fun rememberCanInstall(controller: UpdateController): Boolean {
    val context = LocalContext.current
    val lifecycleOwner = LocalLifecycleOwner.current
    var canInstall by remember { mutableStateOf(controller.canInstall(context)) }
    DisposableEffect(lifecycleOwner, controller) {
        val observer = LifecycleEventObserver { _, event ->
            if (event == Lifecycle.Event.ON_RESUME) {
                canInstall = controller.canInstall(context)
            }
        }
        lifecycleOwner.lifecycle.addObserver(observer)
        onDispose { lifecycleOwner.lifecycle.removeObserver(observer) }
    }
    return canInstall
}

internal fun boundedNotes(raw: String): String {
    val trimmed = raw.trim()
    if (trimmed.length <= MAX_NOTES_CHARS) return trimmed
    return trimmed.take(MAX_NOTES_CHARS).trimEnd() + "…"
}

internal fun formatMegabytes(bytes: Long): String {
    val megabytes = bytes.toDouble() / (1024.0 * 1024.0)
    return String.format(Locale.getDefault(), "%.1f", megabytes)
}

internal fun formatPublishedDate(raw: String): String {
    val trimmed = raw.trim()
    if (trimmed.isEmpty()) return ""
    return try {
        val instant = OffsetDateTime.parse(trimmed).toInstant()
        val formatter = DateTimeFormatter
            .ofPattern("dd.MM.yyyy", Locale.getDefault())
            .withZone(ZoneId.systemDefault())
        formatter.format(instant)
    } catch (error: Exception) {
        trimmed.take(10)
    }
}
