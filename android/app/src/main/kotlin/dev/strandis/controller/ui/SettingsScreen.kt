package dev.strandis.controller.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.BasicAlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.strandis.controller.R
import dev.strandis.controller.StrandisApplication
import dev.strandis.controller.data.HistoryEntry
import dev.strandis.controller.data.SavedHost
import dev.strandis.controller.data.SavedHostsDocument
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import kotlinx.coroutines.launch

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SettingsScreen(app: StrandisApplication, document: SavedHostsDocument) {
    val scope = rememberCoroutineScope()
    var pendingDelete by remember { mutableStateOf<SavedHost?>(null) }
    val dateFormat = remember { SimpleDateFormat("dd.MM.yyyy HH:mm", Locale.ROOT) }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 12.dp)
            .padding(top = 8.dp, bottom = 28.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        UpdateSettingsCard(app = app)

        GlassCard {
            GlassSectionTitle(text = stringResource(R.string.settings_hosts_title))
            if (document.hosts.isEmpty()) {
                GlassHint(text = stringResource(R.string.saved_hosts_empty))
            }
            document.hosts.sortedByDescending { it.lastConnectedAt }.forEach { saved ->
                HostRow(saved = saved, onDelete = { pendingDelete = saved })
            }
        }

        GlassCard {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                GlassSectionTitle(
                    text = stringResource(R.string.settings_history_title),
                    modifier = Modifier.weight(1f),
                )
                if (document.history.isNotEmpty()) {
                    GlassGhostButton(
                        onClick = {
                            scope.launch { runCatching { app.repository.clearHistory() } }
                        },
                    ) {
                        Text(stringResource(R.string.settings_history_clear))
                    }
                }
            }
            if (document.history.isEmpty()) {
                GlassHint(text = stringResource(R.string.settings_history_empty))
            }
            document.history.take(40).forEach { entry ->
                HistoryRow(entry = entry, dateFormat = dateFormat)
            }
        }

        GlassCard {
            GlassSectionTitle(text = stringResource(R.string.settings_security_title))
            GlassHint(text = stringResource(R.string.settings_security_text))
            GlassSectionTitle(
                text = stringResource(R.string.settings_gesture_title),
                modifier = Modifier.padding(top = 8.dp),
            )
            GlassHint(text = stringResource(R.string.settings_gesture_text))
        }
    }

    val target = pendingDelete
    if (target != null) {
        val deleteLabel = stringResource(R.string.settings_host_delete_label, target.label)
        BasicAlertDialog(onDismissRequest = { pendingDelete = null }) {
            Column(
                modifier = Modifier
                    .padding(horizontal = 16.dp)
                    .widthIn(min = 280.dp, max = 420.dp)
                    .fillMaxWidth()
                    .glassDialogSurface()
                    .padding(horizontal = 20.dp, vertical = 18.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Text(
                    text = stringResource(R.string.settings_host_delete_confirm_title),
                    style = MaterialTheme.typography.titleLarge,
                    color = StrandisInk.Primary,
                )
                Text(
                    text = stringResource(
                        R.string.settings_host_delete_confirm_text,
                        target.host,
                        target.port,
                    ),
                    style = MaterialTheme.typography.bodyMedium,
                    color = StrandisInk.Secondary,
                )
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(top = 6.dp),
                    horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    GlassGhostButton(onClick = { pendingDelete = null }) {
                        Text(stringResource(R.string.settings_cancel))
                    }
                    GlassPrimaryButton(
                        onClick = {
                            pendingDelete = null
                            scope.launch {
                                runCatching { app.repository.deleteHost(target.id) }
                            }
                        },
                        modifier = Modifier.semantics { contentDescription = deleteLabel },
                    ) {
                        Text(stringResource(R.string.settings_delete))
                    }
                }
            }
        }
    }
}

@Composable
private fun HostRow(saved: SavedHost, onDelete: () -> Unit) {
    val deleteLabel = stringResource(R.string.settings_host_delete_label, saved.label)
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .glassWell()
            .padding(start = 12.dp, end = 6.dp, top = 10.dp, bottom = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Column(
            modifier = Modifier.weight(1f),
            verticalArrangement = Arrangement.spacedBy(2.dp),
        ) {
            Text(
                text = saved.label,
                style = MaterialTheme.typography.bodyLarge,
                color = StrandisInk.Primary,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                text = "${saved.host}:${saved.port}",
                style = MaterialTheme.typography.bodySmall,
                color = StrandisInk.Tertiary,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                text = saved.safetyCode,
                style = MaterialTheme.typography.bodySmall,
                fontFamily = FontFamily.Monospace,
                color = StrandisInk.Secondary,
                letterSpacing = 0.4.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        GlassGhostButton(
            onClick = onDelete,
            modifier = Modifier.semantics { contentDescription = deleteLabel },
        ) {
            Text(stringResource(R.string.settings_host_delete))
        }
    }
}

@Composable
private fun HistoryRow(entry: HistoryEntry, dateFormat: SimpleDateFormat) {
    val whenText = remember(entry.at) { dateFormat.format(Date(entry.at)) }
    val resultText = stringResource(historyResultResource(entry.result))
    Box(
        modifier = Modifier
            .fillMaxWidth()
            .glassWell()
            .padding(horizontal = 12.dp, vertical = 9.dp),
    ) {
        Text(
            text = stringResource(R.string.settings_history_item, entry.host, entry.port, resultText, whenText),
            style = MaterialTheme.typography.bodySmall,
            color = StrandisInk.Secondary,
        )
    }
}
