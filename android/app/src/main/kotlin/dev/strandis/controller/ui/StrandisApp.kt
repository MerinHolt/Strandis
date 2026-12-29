package dev.strandis.controller.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.systemBars
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Tab
import androidx.compose.material3.PrimaryTabRow
import androidx.compose.material3.Text
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.strandis.controller.R
import dev.strandis.controller.StrandisApplication
import dev.strandis.controller.data.SavedHostsDocument
import dev.strandis.controller.session.SessionUiState

@Composable
fun StrandisApp(app: StrandisApplication) {
    StrandisTheme {
        val controller = app.controller
        val state by controller.state.collectAsStateWithLifecycle()
        val document by app.repository.document.collectAsStateWithLifecycle(initialValue = SavedHostsDocument())
        val frame by controller.video.frame.collectAsStateWithLifecycle()
        val updateState by app.updates.state.collectAsStateWithLifecycle()
        var tab by rememberSaveable { mutableIntStateOf(0) }
        val phaseKey = when (state) {
            is SessionUiState.Active -> 1
            is SessionUiState.Disconnected -> 0
            else -> 2
        }
        LaunchedEffect(phaseKey) {
            tab = if (phaseKey == 1) 1 else 0
        }
        Surface(modifier = Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
            Column(modifier = Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.systemBars)) {
                PrimaryTabRow(
                    selectedTabIndex = tab,
                    containerColor = MaterialTheme.colorScheme.surface,
                    contentColor = MaterialTheme.colorScheme.onSurface,
                ) {
                    Tab(
                        selected = tab == 0,
                        onClick = { tab = 0 },
                        text = { Text(stringResource(R.string.tab_connect)) },
                    )
                    Tab(
                        selected = tab == 1,
                        onClick = { tab = 1 },
                        text = { Text(stringResource(R.string.tab_session)) },
                    )
                    Tab(
                        selected = tab == 2,
                        onClick = { tab = 2 },
                        text = { Text(stringResource(R.string.tab_settings)) },
                    )
                }
                if (tab != 2) {
                    UpdateBanner(
                        controller = app.updates,
                        state = updateState,
                        modifier = Modifier.padding(horizontal = 12.dp, vertical = 8.dp),
                    )
                }
                when (tab) {
                    0 -> ConnectScreen(controller = controller, state = state, document = document)
                    1 -> SessionScreen(
                        controller = controller,
                        state = state,
                        frame = frame,
                        onGoConnect = { tab = 0 },
                    )
                    else -> SettingsScreen(app = app, document = document)
                }
            }
        }
    }
}
