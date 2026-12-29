package dev.strandis.controller.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.strandis.controller.BuildConfig
import dev.strandis.controller.R
import dev.strandis.controller.StrandisApplication
import dev.strandis.controller.updater.UpdateController
import dev.strandis.controller.updater.UpdateUiState

@Composable
fun UpdateBanner(
    controller: UpdateController,
    state: UpdateUiState,
    modifier: Modifier = Modifier,
) {
    val version = when (state) {
        is UpdateUiState.Available -> state.info.versionName
        is UpdateUiState.Downloading -> state.info.versionName
        is UpdateUiState.ReadyToInstall -> state.info.versionName
        is UpdateUiState.DownloadError -> state.info.versionName
        else -> null
    } ?: return
    var dismissedVersion by rememberSaveable { mutableStateOf("") }
    if (dismissedVersion == version) return
    val context = LocalContext.current
    val canInstall = rememberCanInstall(controller)
    Card(
        modifier = modifier.fillMaxWidth(),
        colors = CardDefaults.cardColors(
            containerColor = MaterialTheme.colorScheme.primaryContainer,
            contentColor = MaterialTheme.colorScheme.onPrimaryContainer,
        ),
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(12.dp)
                .semantics { liveRegion = LiveRegionMode.Polite },
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            when (state) {
                is UpdateUiState.Available -> {
                    Text(
                        text = stringResource(R.string.update_available_banner, state.info.versionName),
                        style = MaterialTheme.typography.titleSmall,
                    )
                    Row(
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Button(onClick = { controller.download() }) {
                            Text(stringResource(R.string.update_button))
                        }
                        TextButton(onClick = { dismissedVersion = version }) {
                            Text(stringResource(R.string.update_later_button))
                        }
                    }
                }
                is UpdateUiState.Downloading -> DownloadProgress(state = state)
                is UpdateUiState.DownloadError -> {
                    Text(
                        text = state.message,
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.error,
                    )
                    Row(
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Button(onClick = { controller.download() }) {
                            Text(stringResource(R.string.update_retry_button))
                        }
                        TextButton(onClick = { dismissedVersion = version }) {
                            Text(stringResource(R.string.update_later_button))
                        }
                    }
                }
                is UpdateUiState.ReadyToInstall -> {
                    Text(
                        text = stringResource(R.string.update_ready_banner, state.info.versionName),
                        style = MaterialTheme.typography.titleSmall,
                    )
                    if (state.installError != null) {
                        Text(
                            text = state.installError,
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.error,
                        )
                    }
                    if (!canInstall) {
                        Text(
                            text = stringResource(R.string.update_permission_hint),
                            style = MaterialTheme.typography.bodySmall,
                        )
                    }
                    Row(
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Button(onClick = { controller.install(context) }) {
                            Text(
                                stringResource(
                                    if (state.installError != null) {
                                        R.string.update_retry_button
                                    } else {
                                        R.string.update_install_button
                                    },
                                ),
                            )
                        }
                        TextButton(onClick = { dismissedVersion = version }) {
                            Text(stringResource(R.string.update_later_button))
                        }
                    }
                }
                else -> Unit
            }
        }
    }
}

@Composable
fun UpdateSettingsCard(
    app: StrandisApplication,
    modifier: Modifier = Modifier,
) {
    val controller = app.updates
    val state by controller.state.collectAsStateWithLifecycle()
    val context = LocalContext.current
    val canInstall = rememberCanInstall(controller)
    val busy = state is UpdateUiState.Checking || state is UpdateUiState.Downloading
    Card(
        modifier = modifier.fillMaxWidth(),
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surface),
    ) {
        Column(
            modifier = Modifier.fillMaxWidth().padding(12.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Text(
                text = stringResource(R.string.update_title),
                style = MaterialTheme.typography.titleMedium,
            )
            Text(
                text = stringResource(R.string.update_current_version, BuildConfig.VERSION_NAME),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .semantics { liveRegion = LiveRegionMode.Polite },
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                when (val snapshot = state) {
                    is UpdateUiState.Idle -> Unit
                    is UpdateUiState.Checking -> {
                        val checkingDescription =
                            stringResource(R.string.update_checking_progress_cd)
                        Row(
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            CircularProgressIndicator(
                                modifier = Modifier
                                    .size(16.dp)
                                    .semantics { contentDescription = checkingDescription },
                                strokeWidth = 2.dp,
                            )
                            Text(
                                text = stringResource(R.string.update_checking),
                                style = MaterialTheme.typography.bodyMedium,
                            )
                        }
                    }
                    is UpdateUiState.UpToDate -> Text(
                        text = stringResource(R.string.update_up_to_date),
                        style = MaterialTheme.typography.bodyMedium,
                    )
                    is UpdateUiState.Available -> AvailableSection(
                        state = snapshot,
                        onDownload = { controller.download() },
                    )
                    is UpdateUiState.Downloading -> DownloadProgress(state = snapshot)
                    is UpdateUiState.ReadyToInstall -> {
                        Text(
                            text = stringResource(
                                R.string.update_ready_detail,
                                snapshot.info.versionName,
                            ),
                            style = MaterialTheme.typography.bodyMedium,
                        )
                        if (snapshot.installError != null) {
                            Text(
                                text = snapshot.installError,
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.error,
                            )
                        }
                        if (!canInstall) {
                            Text(
                                text = stringResource(R.string.update_permission_hint),
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.tertiary,
                            )
                        }
                        Button(onClick = { controller.install(context) }) {
                            Text(
                                stringResource(
                                    if (snapshot.installError != null) {
                                        R.string.update_retry_button
                                    } else {
                                        R.string.update_install_button
                                    },
                                ),
                            )
                        }
                    }
                    is UpdateUiState.CheckError -> Text(
                        text = snapshot.message,
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.error,
                    )
                    is UpdateUiState.DownloadError -> {
                        Text(
                            text = snapshot.message,
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.error,
                        )
                        Button(onClick = { controller.download() }) {
                            Text(stringResource(R.string.update_retry_button))
                        }
                    }
                }
            }
            Button(
                onClick = { controller.check() },
                enabled = !busy,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text(stringResource(R.string.update_check_button))
            }
            Text(
                text = stringResource(R.string.update_auto_note),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}
