package dev.strandis.controller.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.strandis.controller.R

@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun SessionBottomOverlay(
    stickyCtrl: Boolean,
    stickyAlt: Boolean,
    stickyShift: Boolean,
    onToggleCtrl: () -> Unit,
    onToggleAlt: () -> Unit,
    onToggleShift: () -> Unit,
    onClearSticky: () -> Unit,
    onKey: (String) -> Unit,
    modifier: Modifier = Modifier,
) {
    Column(
        modifier = modifier
            .fillMaxWidth()
            .background(Brush.verticalGradient(listOf(Color.Transparent, Color(0x99000000))))
            .windowInsetsPadding(WindowInsets.navigationBars.union(WindowInsets.ime))
            .padding(horizontal = 8.dp, vertical = 6.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        if (stickyCtrl || stickyAlt || stickyShift) {
            val held = buildList {
                if (stickyCtrl) add(stringResource(R.string.key_ctrl))
                if (stickyAlt) add(stringResource(R.string.key_alt))
                if (stickyShift) add(stringResource(R.string.key_shift))
            }.joinToString(" + ")
            SessionGlassSurface(modifier = Modifier.fillMaxWidth(), radius = 50.dp) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    modifier = Modifier.fillMaxWidth().padding(start = 14.dp, end = 4.dp),
                ) {
                    Text(
                        text = stringResource(R.string.session_sticky_hint, held),
                        color = SessionGlassInk,
                        fontSize = 12.sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f),
                    )
                    SessionGlassChip(
                        label = stringResource(R.string.session_sticky_clear),
                        onClick = onClearSticky,
                    )
                }
            }
        }
        SessionGlassSurface(modifier = Modifier.fillMaxWidth(), radius = 16.dp) {
            SessionKeyBar(
                enabled = true,
                stickyCtrl = stickyCtrl,
                stickyAlt = stickyAlt,
                stickyShift = stickyShift,
                onToggleCtrl = onToggleCtrl,
                onToggleAlt = onToggleAlt,
                onToggleShift = onToggleShift,
                onKey = onKey,
            )
        }
    }
}
