package dev.strandis.controller.ui

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.systemBars
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.selection.selectable
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.strandis.controller.R
import dev.strandis.controller.StrandisApplication
import dev.strandis.controller.data.SavedHostsDocument
import dev.strandis.controller.session.SessionUiState

private val BackdropBase = Color(0xFF060607)
private val BackdropTop = Color(0xFF0A0A0E)
private val BackdropBottom = Color(0xFF050506)
private val BackdropGlow = Color(0x14FFFFFF) // white 8 %
private val BackdropGlowSoft = Color(0x0FFFFFFF) // white 6 %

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
        Box(modifier = Modifier.fillMaxSize().strandisBackdrop()) {
            val sessionState = state
            if (sessionState is SessionUiState.Active) {
                // Active session is immersive full-screen: it owns its overlays and insets.
                SessionScreen(
                    controller = controller,
                    state = sessionState,
                    frame = frame,
                    onGoConnect = { tab = 0 },
                )
            } else {
                Column(modifier = Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.systemBars)) {
                    GlassTabBar(selectedTab = tab, onSelect = { tab = it })
                    if (tab != 2) {
                        UpdateBanner(
                            controller = app.updates,
                            state = updateState,
                            modifier = Modifier.padding(horizontal = 12.dp, vertical = 8.dp),
                        )
                    }
                    when (tab) {
                        0 -> ConnectScreen(controller = controller, state = sessionState, document = document)
                        1 -> SessionScreen(
                            controller = controller,
                            state = sessionState,
                            frame = frame,
                            onGoConnect = { tab = 0 },
                        )
                        else -> SettingsScreen(app = app, document = document)
                    }
                }
            }
        }
    }
}

// PRISM studio backdrop: graphite base, vertical wash and faint radial glows.
private fun Modifier.strandisBackdrop(): Modifier = this
    .background(BackdropBase)
    .drawBehind {
        drawRect(
            brush = Brush.verticalGradient(
                0f to BackdropTop,
                0.52f to BackdropBase,
                1f to BackdropBottom,
            ),
        )
        val w = size.width
        val h = size.height
        val span = maxOf(w, h)
        drawGlow(Offset(w * 0.16f, h * 0.08f), span * 0.62f, BackdropGlow)
        drawGlow(Offset(w * 0.86f, h * 0.82f), span * 0.52f, BackdropGlowSoft)
        drawGlow(Offset(w * 0.52f, h * 1.06f), span * 0.42f, BackdropGlowSoft)
    }

private fun DrawScope.drawGlow(center: Offset, radius: Float, color: Color) {
    drawCircle(
        brush = Brush.radialGradient(
            colors = listOf(color, Color.Transparent),
            center = center,
            radius = radius,
        ),
        radius = radius,
        center = center,
    )
}

@Composable
private fun GlassTabBar(selectedTab: Int, onSelect: (Int) -> Unit) {
    val labels = listOf(R.string.tab_connect, R.string.tab_session, R.string.tab_settings)
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(start = 12.dp, end = 12.dp, top = 8.dp)
            .height(56.dp)
            .glassSurface(
                shape = GlassPillShape,
                fill = GlassFill,
                border = GlassBorder,
                elevation = 10.dp,
            )
            .padding(4.dp),
        horizontalArrangement = Arrangement.spacedBy(4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        labels.forEachIndexed { index, label ->
            val selected = selectedTab == index
            val pillFill by animateColorAsState(
                targetValue = if (selected) GlassSelectedFill else Color.Transparent,
                animationSpec = tween(durationMillis = 220),
                label = "tabFill",
            )
            val pillBorder by animateColorAsState(
                targetValue = if (selected) GlassBorderStrong else Color.Transparent,
                animationSpec = tween(durationMillis = 220),
                label = "tabBorder",
            )
            val ink by animateColorAsState(
                targetValue = if (selected) StrandisInk.Primary else StrandisInk.Tertiary,
                animationSpec = tween(durationMillis = 220),
                label = "tabInk",
            )
            Box(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxHeight()
                    .clip(GlassPillShape)
                    .background(pillFill)
                    .border(1.dp, pillBorder, GlassPillShape)
                    .selectable(
                        selected = selected,
                        role = Role.Tab,
                        onClick = { onSelect(index) },
                    ),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    text = stringResource(label),
                    style = MaterialTheme.typography.labelLarge,
                    color = ink,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}
