package dev.strandis.controller.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/**
 * Single source of truth for Strandis PRISM-style glass tokens.
 *
 * Shared by the shell, settings, updater and (later) the Connect chrome so every
 * surface uses the same inks, fills, borders, radii and status accents.
 *
 * True backdrop blur is unavailable natively in Compose without extra
 * dependencies, so glass depth is built from translucent dark fills, hairline
 * borders, an inset top highlight and soft shadows instead.
 */
internal object StrandisGlass {
    // Monochrome white ink hierarchy (PRISM ink-1..ink-4).
    val Ink1 = StrandisInk.Primary
    val Ink2 = StrandisInk.Secondary
    val Ink3 = StrandisInk.Tertiary
    val Ink4 = StrandisInk.Faint
    val InkPrimary = Ink1
    val InkSecondary = Ink2
    val InkTertiary = Ink3
    val InkFaint = Ink4

    // Translucent graphite panes.
    val Fill = Color(0x990D0D11) // 60 % glass: cards, tab bar, update banner
    val FillStrong = Color(0xB30D0D11) // 70 % glass: elevated panes
    val DialogFill = Color(0xCC0D0D11) // 80 % glass: modal dialogs
    val Border = Color(0x24FFFFFF) // white 14 %
    val BorderStrong = Color(0x3DFFFFFF) // white 24 % (selected pill)
    val ControlBorder = Color(0x66FFFFFF) // white 40 % (control boundary)
    val SelectedFill = Color(0x26FFFFFF) // white 15 % (selected pill)
    val Highlight = Color(0x30FFFFFF) // inset top highlight

    // Concave wells and controls.
    val WellFill = Color(0x59000000) // black 35 %
    val WellBorder = Color(0x14FFFFFF) // white 8 %
    val PrimaryFill = Color(0xE6FFFFFF) // white 90 %
    val PrimaryInk = Color(0xFF0B0B0E)
    val PrimaryDisabledFill = Color(0x1FFFFFFF)
    val PrimaryDisabledInk = Color(0x66FFFFFF)
    val GhostFill = Color.Transparent
    val Track = Color(0x1FFFFFFF) // white 12 %

    // Status accents.
    val Error = Color(0xFFEF4444)
    val ErrorText = Color(0xFFFCA5A5)
    val ErrorFill = Color(0x26EF4444)
    val ErrorBorder = Color(0x4DEF4444)
    val Warning = Color(0xFFEAB308)
    val WarningText = Color(0xFFFDE68A)
    val WarningFill = Color(0x1FEAB308)
    val WarningBorder = Color(0x4DEAB308)
    val Success = Color(0xFF22C55E)
    val SuccessText = Color(0xFF86EFAC)
    val SuccessFill = Color(0x2222C55E)
    val SuccessBorder = Color(0x4D22C55E)

    // Radii.
    val CardShape = RoundedCornerShape(24.dp)
    val WellShape = RoundedCornerShape(16.dp)
    val PillShape = RoundedCornerShape(999.dp)
}

// Backwards-compatible top-level aliases (kept so existing call sites keep working).
internal val GlassFill = StrandisGlass.Fill
internal val GlassBorder = StrandisGlass.Border
internal val GlassBorderStrong = StrandisGlass.BorderStrong
internal val GlassControlBorder = StrandisGlass.ControlBorder
internal val GlassSelectedFill = StrandisGlass.SelectedFill
internal val GlassHighlight = StrandisGlass.Highlight
internal val GlassWellFill = StrandisGlass.WellFill
internal val GlassWellBorder = StrandisGlass.WellBorder
internal val GlassPrimaryFill = StrandisGlass.PrimaryFill
internal val GlassPrimaryInk = StrandisGlass.PrimaryInk
internal val GlassTrack = StrandisGlass.Track
internal val GlassCardShape = StrandisGlass.CardShape
internal val GlassWellShape = StrandisGlass.WellShape
internal val GlassPillShape = StrandisGlass.PillShape

// Translucent pane: soft shadow, clipped fill, hairline border, inset top highlight.
internal fun Modifier.glassSurface(
    shape: Shape = StrandisGlass.CardShape,
    fill: Color = StrandisGlass.Fill,
    border: Color = StrandisGlass.Border,
    elevation: Dp = 12.dp,
): Modifier = this
    .shadow(
        elevation = elevation,
        shape = shape,
        clip = false,
        ambientColor = Color.Black,
        spotColor = Color.Black,
    )
    .clip(shape)
    .background(fill)
    .border(1.dp, border, shape)
    .drawWithContent {
        drawContent()
        val stroke = 1.dp.toPx()
        drawLine(
            color = StrandisGlass.Highlight,
            start = Offset(0f, stroke / 2f),
            end = Offset(size.width, stroke / 2f),
            strokeWidth = stroke,
        )
    }

// Modal dialog pane: 80 % dark glass + shared border + top highlight.
// Native backdrop blur is not available in Compose without extra dependencies.
internal fun Modifier.glassDialogSurface(
    shape: Shape = StrandisGlass.CardShape,
): Modifier = glassSurface(
    shape = shape,
    fill = StrandisGlass.DialogFill,
    border = StrandisGlass.Border,
    elevation = 24.dp,
)

// Concave well for nested rows (hosts, history).
internal fun Modifier.glassWell(
    shape: Shape = StrandisGlass.WellShape,
): Modifier = this
    .clip(shape)
    .background(StrandisGlass.WellFill)
    .border(1.dp, StrandisGlass.WellBorder, shape)

@Composable
internal fun GlassCard(
    modifier: Modifier = Modifier,
    fill: Color = StrandisGlass.Fill,
    contentPadding: PaddingValues = PaddingValues(horizontal = 14.dp, vertical = 14.dp),
    verticalArrangement: Arrangement.Vertical = Arrangement.spacedBy(8.dp),
    content: @Composable ColumnScope.() -> Unit,
) {
    Column(
        modifier = modifier
            .fillMaxWidth()
            .glassSurface(shape = StrandisGlass.CardShape, fill = fill, border = StrandisGlass.Border)
            .padding(contentPadding),
        verticalArrangement = verticalArrangement,
        content = content,
    )
}

@Composable
internal fun GlassSectionTitle(
    text: String,
    modifier: Modifier = Modifier,
) {
    Text(
        text = text,
        modifier = modifier.semantics { heading() },
        style = MaterialTheme.typography.titleMedium,
        color = StrandisGlass.InkPrimary,
    )
}

@Composable
internal fun GlassHint(
    text: String,
    modifier: Modifier = Modifier,
    color: Color = StrandisGlass.InkTertiary,
) {
    Text(
        text = text,
        modifier = modifier,
        style = MaterialTheme.typography.bodySmall,
        color = color,
    )
}

// Primary action: white 90 % pill with near-black ink, 48dp touch target.
@Composable
internal fun GlassPrimaryButton(
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    content: @Composable RowScope.() -> Unit,
) {
    Button(
        onClick = onClick,
        modifier = modifier.heightIn(min = 48.dp),
        enabled = enabled,
        shape = StrandisGlass.PillShape,
        colors = ButtonDefaults.buttonColors(
            containerColor = StrandisGlass.PrimaryFill,
            contentColor = StrandisGlass.PrimaryInk,
            disabledContainerColor = StrandisGlass.PrimaryDisabledFill,
            disabledContentColor = StrandisGlass.PrimaryDisabledInk,
        ),
        elevation = null,
        contentPadding = PaddingValues(horizontal = 18.dp, vertical = 9.dp),
        content = content,
    )
}

// Secondary / ghost action: 40 % white pill border with white ink, 48dp touch target.
@Composable
internal fun GlassGhostButton(
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    content: @Composable RowScope.() -> Unit,
) {
    Button(
        onClick = onClick,
        modifier = modifier.heightIn(min = 48.dp),
        enabled = enabled,
        shape = StrandisGlass.PillShape,
        colors = ButtonDefaults.buttonColors(
            containerColor = StrandisGlass.GhostFill,
            contentColor = StrandisGlass.InkPrimary,
            disabledContainerColor = StrandisGlass.GhostFill,
            disabledContentColor = StrandisGlass.InkFaint,
        ),
        elevation = null,
        border = BorderStroke(
            1.dp,
            if (enabled) StrandisGlass.ControlBorder else StrandisGlass.Border,
        ),
        contentPadding = PaddingValues(horizontal = 14.dp, vertical = 7.dp),
        content = content,
    )
}
