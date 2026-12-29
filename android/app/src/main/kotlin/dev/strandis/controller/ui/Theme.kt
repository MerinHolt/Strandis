package dev.strandis.controller.ui

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.TextStyle

private val StrandisColors = darkColorScheme(
    primary = Color(0xFF5ED6C0),
    onPrimary = Color(0xFF00201B),
    primaryContainer = Color(0xFF0E3B38),
    onPrimaryContainer = Color(0xFFB8F3E7),
    secondary = Color(0xFF7DB7E8),
    onSecondary = Color(0xFF0A2233),
    secondaryContainer = Color(0xFF153447),
    onSecondaryContainer = Color(0xFFCFE6F8),
    tertiary = Color(0xFFF2C879),
    onTertiary = Color(0xFF3A2A08),
    background = Color(0xFF071118),
    onBackground = Color(0xFFDDEAF0),
    surface = Color(0xFF0C1A23),
    onSurface = Color(0xFFDDEAF0),
    surfaceVariant = Color(0xFF152A36),
    onSurfaceVariant = Color(0xFFB3C8D4),
    outline = Color(0xFF3A5663),
    outlineVariant = Color(0xFF223A47),
    error = Color(0xFFFF8A80),
    onError = Color(0xFF3D0500),
    errorContainer = Color(0xFF4A1410),
    onErrorContainer = Color(0xFFFFDAD5),
    surfaceContainer = Color(0xFF102230),
    surfaceContainerHigh = Color(0xFF162C3A),
)

private val StrandisTypography = Typography(
    titleLarge = TextStyle(fontFamily = FontFamily.SansSerif),
    bodyLarge = TextStyle(fontFamily = FontFamily.SansSerif),
    labelLarge = TextStyle(fontFamily = FontFamily.SansSerif),
)

@Composable
fun StrandisTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = StrandisColors,
        typography = StrandisTypography,
        content = content,
    )
}
