package dev.strandis.controller.ui

import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/**
 * Local PRISM-style glass tokens for the Connect flow and QR scanner chrome.
 * Monochrome white ink on a near-black graphite backdrop with translucent dark fills,
 * 1dp white borders and pill actions. Shared only inside the Connect feature.
 */
internal object ConnectGlass {
    // Shared tokens delegate to StrandisGlass so the whole app has one source of truth.
    val Ink1 = StrandisGlass.Ink1
    val Ink2 = StrandisGlass.Ink2
    val Ink3 = StrandisGlass.Ink3
    val Ink4 = StrandisGlass.Ink4

    val CardFill = StrandisGlass.Fill
    val CardFillStrong = StrandisGlass.FillStrong
    val CardBorder = StrandisGlass.Border
    val CardBorderStrong = StrandisGlass.BorderStrong

    val WellFill = StrandisGlass.WellFill

    // Connect-specific well boundary kept at white 20 % so insets stay visible (>= 3:1).
    val WellBorder = Color(0x33FFFFFF)

    // Non-text contrast: interactive boundaries stay >= 3:1 against the dark glass.
    val FieldFillFocused = Color(0x73000000)
    val FieldBorderResting = StrandisGlass.ControlBorder
    val FieldBorderFocused = Color(0xB3FFFFFF)
    val RowBorder = StrandisGlass.ControlBorder
    val RowBorderStrong = Color(0xB3FFFFFF)

    val PrimaryFill = StrandisGlass.PrimaryFill
    val PrimaryText = StrandisGlass.PrimaryInk
    val SecondaryFill = Color(0x0FFFFFFF)
    val SecondaryBorder = Color(0x59FFFFFF)
    val ElevatedFill = Color(0x1FFFFFFF)
    val ElevatedBorder = Color(0x80FFFFFF)

    val Error = StrandisGlass.Error
    val ErrorText = StrandisGlass.ErrorText
    val ErrorFill = StrandisGlass.ErrorFill
    val ErrorBorder = StrandisGlass.ErrorBorder
    val Warning = StrandisGlass.Warning
    val WarningFill = StrandisGlass.WarningFill
    val WarningBorder = StrandisGlass.WarningBorder
    val Success = StrandisGlass.Success
    val SuccessFill = StrandisGlass.SuccessFill
    val SuccessBorder = StrandisGlass.SuccessBorder

    val CardShape = StrandisGlass.CardShape
    val WellShape = StrandisGlass.WellShape
    val PillShape = StrandisGlass.PillShape
}

/**
 * Soft translucent sheen over the graphite studio backdrop painted by the app shell.
 * Only adds a faint top highlight and a low radial glow so the shell backdrop stays visible.
 */
@Composable
internal fun ConnectGlassBackdrop(modifier: Modifier = Modifier) {
    Box(
        modifier = modifier.drawBehind {
            drawRect(
                brush = Brush.verticalGradient(
                    0f to Color(0x14FFFFFF),
                    0.22f to Color(0x00FFFFFF),
                    0.82f to Color(0x00FFFFFF),
                    1f to Color(0x0AFFFFFF),
                ),
            )
            val longest = maxOf(size.width, size.height)
            drawRect(
                brush = Brush.radialGradient(
                    colors = listOf(Color(0x0FFFFFFF), Color(0x00FFFFFF)),
                    center = Offset(size.width * 0.86f, size.height * 0.14f),
                    radius = longest * 0.70f,
                ),
            )
        },
    )
}

/** Translucent liquid-glass card: 24dp radius, 1dp white border, inset top highlight, soft shadow. */
@Composable
internal fun ConnectGlassCard(
    modifier: Modifier = Modifier,
    fill: Color = ConnectGlass.CardFill,
    border: Color = ConnectGlass.CardBorder,
    contentPadding: PaddingValues = PaddingValues(16.dp),
    spacing: Dp = 12.dp,
    content: @Composable ColumnScope.() -> Unit,
) {
    Column(
        modifier = modifier
            .fillMaxWidth()
            .shadow(elevation = 16.dp, shape = ConnectGlass.CardShape, clip = false)
            .clip(ConnectGlass.CardShape)
            .background(fill)
            .border(1.dp, border, ConnectGlass.CardShape)
            .drawBehind {
                drawLine(
                    brush = Brush.horizontalGradient(
                        colors = listOf(Color(0x00FFFFFF), Color(0x36FFFFFF), Color(0x00FFFFFF)),
                    ),
                    start = Offset(size.width * 0.08f, 0.5f),
                    end = Offset(size.width * 0.92f, 0.5f),
                    strokeWidth = 1.dp.toPx(),
                )
            }
            .padding(contentPadding),
        verticalArrangement = Arrangement.spacedBy(spacing),
        content = content,
    )
}

/** Inset dark well for history rows, previews and grouped details (16dp radius). */
@Composable
internal fun ConnectGlassWell(
    modifier: Modifier = Modifier,
    fill: Color = ConnectGlass.WellFill,
    border: Color = ConnectGlass.WellBorder,
    contentPadding: PaddingValues = PaddingValues(horizontal = 14.dp, vertical = 12.dp),
    content: @Composable BoxScope.() -> Unit,
) {
    Box(
        modifier = modifier
            .fillMaxWidth()
            .clip(ConnectGlass.WellShape)
            .background(fill)
            .border(1.dp, border, ConnectGlass.WellShape)
            .padding(contentPadding),
        content = content,
    )
}

internal enum class ConnectGlassButtonKind { Primary, Secondary, Elevated }

/** Pill action: white primary CTA, glass secondary pill or elevated glass pill. */
@Composable
internal fun ConnectGlassPillButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    kind: ConnectGlassButtonKind = ConnectGlassButtonKind.Primary,
    minHeight: Dp = 52.dp,
) {
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val fill = when (kind) {
        ConnectGlassButtonKind.Primary ->
            if (pressed) Color(0xCCFFFFFF) else ConnectGlass.PrimaryFill
        ConnectGlassButtonKind.Secondary ->
            if (pressed) Color(0x1FFFFFFF) else ConnectGlass.SecondaryFill
        ConnectGlassButtonKind.Elevated ->
            if (pressed) Color(0x2EFFFFFF) else ConnectGlass.ElevatedFill
    }
    val border = when (kind) {
        ConnectGlassButtonKind.Primary -> ConnectGlass.CardBorderStrong
        ConnectGlassButtonKind.Secondary ->
            if (pressed) Color(0x80FFFFFF) else ConnectGlass.SecondaryBorder
        ConnectGlassButtonKind.Elevated ->
            if (pressed) Color(0xA6FFFFFF) else ConnectGlass.ElevatedBorder
    }
    val textColor = if (kind == ConnectGlassButtonKind.Primary) {
        ConnectGlass.PrimaryText
    } else {
        ConnectGlass.Ink1
    }
    val fontSize = when (kind) {
        ConnectGlassButtonKind.Primary -> 16.sp
        ConnectGlassButtonKind.Elevated -> 15.sp
        ConnectGlassButtonKind.Secondary -> 14.sp
    }
    Box(
        modifier = modifier
            .alpha(if (enabled) 1f else 0.4f)
            .heightIn(min = minHeight)
            .clip(ConnectGlass.PillShape)
            .background(fill)
            .border(1.dp, border, ConnectGlass.PillShape)
            .clickable(
                interactionSource = interaction,
                indication = LocalIndication.current,
                enabled = enabled,
                role = Role.Button,
                onClick = onClick,
            )
            .padding(horizontal = 20.dp, vertical = 12.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = text,
            color = textColor,
            fontSize = fontSize,
            fontWeight = FontWeight.SemiBold,
            lineHeight = 20.sp,
            textAlign = TextAlign.Center,
        )
    }
}

/** Small status dot matching PRISM link indicators. */
@Composable
internal fun ConnectGlassDot(
    color: Color,
    modifier: Modifier = Modifier,
    size: Dp = 8.dp,
) {
    Box(
        modifier = modifier
            .size(size)
            .clip(CircleShape)
            .background(color),
    )
}

internal enum class ConnectGlassTone { Error, Warning, Success, Neutral }

/**
 * Tinted translucent inline message with Ink1 text; used for errors, hints and confirmations.
 * Neutral draws no fill/border of its own so it can sit inside a strong dark base container.
 */
@Composable
internal fun ConnectGlassMessage(
    text: String,
    tone: ConnectGlassTone,
    modifier: Modifier = Modifier,
) {
    val fill = when (tone) {
        ConnectGlassTone.Error -> ConnectGlass.ErrorFill
        ConnectGlassTone.Warning -> ConnectGlass.WarningFill
        ConnectGlassTone.Success -> ConnectGlass.SuccessFill
        ConnectGlassTone.Neutral -> Color(0x00FFFFFF)
    }
    val border = when (tone) {
        ConnectGlassTone.Error -> ConnectGlass.ErrorBorder
        ConnectGlassTone.Warning -> ConnectGlass.WarningBorder
        ConnectGlassTone.Success -> ConnectGlass.SuccessBorder
        ConnectGlassTone.Neutral -> Color(0x00FFFFFF)
    }
    val dot = when (tone) {
        ConnectGlassTone.Error -> ConnectGlass.Error
        ConnectGlassTone.Warning -> ConnectGlass.Warning
        ConnectGlassTone.Success -> ConnectGlass.Success
        ConnectGlassTone.Neutral -> ConnectGlass.Ink3
    }
    Row(
        modifier = modifier
            .fillMaxWidth()
            .clip(ConnectGlass.WellShape)
            .background(fill)
            .border(1.dp, border, ConnectGlass.WellShape)
            .padding(horizontal = 14.dp, vertical = 11.dp),
        verticalAlignment = Alignment.Top,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        ConnectGlassDot(color = dot, modifier = Modifier.padding(top = 5.dp))
        Text(
            text = text,
            color = ConnectGlass.Ink1,
            fontSize = 13.sp,
            lineHeight = 18.sp,
            modifier = Modifier.weight(1f),
        )
    }
}
