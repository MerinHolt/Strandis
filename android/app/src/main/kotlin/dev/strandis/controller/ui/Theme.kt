package dev.strandis.controller.ui

import android.app.Activity
import android.content.Context
import android.content.ContextWrapper
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.SideEffect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.view.WindowCompat

// Graphite palette aligned with PRISM (near-black backdrop, white ink, restrained accents).
private val StrandisColors = darkColorScheme(
    primary = Color(0xFFF2F2F6),
    onPrimary = Color(0xFF08080A),
    primaryContainer = Color(0xFF1C1C22),
    onPrimaryContainer = Color(0xFFEDEDF2),
    secondary = Color(0xFFC9CBD3),
    onSecondary = Color(0xFF0B0B0E),
    secondaryContainer = Color(0xFF1E1E25),
    onSecondaryContainer = Color(0xFFE5E6EC),
    tertiary = Color(0xFFEAB308),
    onTertiary = Color(0xFF1A1400),
    tertiaryContainer = Color(0xFF2A2208),
    onTertiaryContainer = Color(0xFFF6E3A6),
    background = Color(0xFF060607),
    onBackground = Color(0xFFEDEDF2),
    surface = Color(0xFF0D0D11),
    onSurface = Color(0xFFEDEDF2),
    surfaceVariant = Color(0xFF17171D),
    onSurfaceVariant = Color(0xFFBDBFC7),
    surfaceTint = Color(0xFF17171D),
    inverseSurface = Color(0xFFEDEDF2),
    inverseOnSurface = Color(0xFF17171D),
    inversePrimary = Color(0xFF3A3A44),
    error = Color(0xFFEF4444),
    onError = Color(0xFF2A0A0A),
    errorContainer = Color(0xFF2A1414),
    onErrorContainer = Color(0xFFFFDAD6),
    outline = Color(0x29FFFFFF),
    outlineVariant = Color(0x1AFFFFFF),
    scrim = Color(0xFF000000),
    surfaceBright = Color(0xFF22222A),
    surfaceDim = Color(0xFF060607),
    surfaceContainerLowest = Color(0xFF08080A),
    surfaceContainerLow = Color(0xFF101014),
    surfaceContainer = Color(0xFF121216),
    surfaceContainerHigh = Color(0xFF1A1A20),
    surfaceContainerHighest = Color(0xFF22222A),
)

// Monochrome white ink hierarchy (PRISM ink-1..ink-4).
object StrandisInk {
    val Primary = Color(0xEDFFFFFF) // white 93 %
    val Secondary = Color(0xBDFFFFFF) // white 74 %
    val Tertiary = Color(0x8FFFFFFF) // white 56 %
    val Faint = Color(0x4DFFFFFF) // white 30 %
}

private val Sans = FontFamily.SansSerif

private val StrandisTypography = Typography(
    displayLarge = TextStyle(
        fontFamily = Sans,
        fontWeight = FontWeight.SemiBold,
        fontSize = 44.sp,
        lineHeight = 50.sp,
        letterSpacing = (-0.8).sp,
    ),
    displayMedium = TextStyle(
        fontFamily = Sans,
        fontWeight = FontWeight.SemiBold,
        fontSize = 36.sp,
        lineHeight = 42.sp,
        letterSpacing = (-0.6).sp,
    ),
    displaySmall = TextStyle(
        fontFamily = Sans,
        fontWeight = FontWeight.SemiBold,
        fontSize = 30.sp,
        lineHeight = 36.sp,
        letterSpacing = (-0.4).sp,
    ),
    headlineLarge = TextStyle(
        fontFamily = Sans,
        fontWeight = FontWeight.SemiBold,
        fontSize = 26.sp,
        lineHeight = 32.sp,
        letterSpacing = (-0.3).sp,
    ),
    headlineMedium = TextStyle(
        fontFamily = Sans,
        fontWeight = FontWeight.SemiBold,
        fontSize = 23.sp,
        lineHeight = 29.sp,
        letterSpacing = (-0.25).sp,
    ),
    headlineSmall = TextStyle(
        fontFamily = Sans,
        fontWeight = FontWeight.SemiBold,
        fontSize = 19.sp,
        lineHeight = 24.sp,
        letterSpacing = (-0.2).sp,
    ),
    titleLarge = TextStyle(
        fontFamily = Sans,
        fontWeight = FontWeight.SemiBold,
        fontSize = 21.sp,
        lineHeight = 26.sp,
        letterSpacing = (-0.25).sp,
    ),
    titleMedium = TextStyle(
        fontFamily = Sans,
        fontWeight = FontWeight.SemiBold,
        fontSize = 16.sp,
        lineHeight = 21.sp,
        letterSpacing = (-0.15).sp,
    ),
    titleSmall = TextStyle(
        fontFamily = Sans,
        fontWeight = FontWeight.SemiBold,
        fontSize = 14.sp,
        lineHeight = 19.sp,
        letterSpacing = (-0.1).sp,
    ),
    bodyLarge = TextStyle(
        fontFamily = Sans,
        fontWeight = FontWeight.Normal,
        fontSize = 15.sp,
        lineHeight = 22.sp,
        letterSpacing = (-0.05).sp,
    ),
    bodyMedium = TextStyle(
        fontFamily = Sans,
        fontWeight = FontWeight.Normal,
        fontSize = 13.5.sp,
        lineHeight = 19.sp,
        letterSpacing = 0.sp,
    ),
    bodySmall = TextStyle(
        fontFamily = Sans,
        fontWeight = FontWeight.Normal,
        fontSize = 12.sp,
        lineHeight = 17.sp,
        letterSpacing = 0.sp,
    ),
    labelLarge = TextStyle(
        fontFamily = Sans,
        fontWeight = FontWeight.SemiBold,
        fontSize = 13.sp,
        lineHeight = 17.sp,
        letterSpacing = (-0.05).sp,
    ),
    labelMedium = TextStyle(
        fontFamily = Sans,
        fontWeight = FontWeight.Medium,
        fontSize = 12.sp,
        lineHeight = 16.sp,
        letterSpacing = 0.1.sp,
    ),
    labelSmall = TextStyle(
        fontFamily = Sans,
        fontWeight = FontWeight.Medium,
        fontSize = 12.sp,
        lineHeight = 16.sp,
        letterSpacing = 0.2.sp,
    ),
)

private val StrandisShapes = Shapes(
    small = RoundedCornerShape(12.dp),
    medium = RoundedCornerShape(16.dp),
    large = RoundedCornerShape(24.dp),
)

@Composable
fun StrandisTheme(content: @Composable () -> Unit) {
    val view = LocalView.current
    if (!view.isInEditMode) {
        SideEffect {
            val window = view.context.findActivity()?.window ?: return@SideEffect
            WindowCompat.getInsetsController(window, view).apply {
                isAppearanceLightStatusBars = false
                isAppearanceLightNavigationBars = false
            }
        }
    }
    CompositionLocalProvider(LocalContentColor provides StrandisColors.onBackground) {
        MaterialTheme(
            colorScheme = StrandisColors,
            typography = StrandisTypography,
            shapes = StrandisShapes,
            content = content,
        )
    }
}

private tailrec fun Context.findActivity(): Activity? = when (this) {
    is Activity -> this
    is ContextWrapper -> baseContext.findActivity()
    else -> null
}
