package dev.strandis.controller.ui

import android.app.Activity
import android.content.Context
import android.content.ContextWrapper
import android.view.View
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner

internal val SessionGlassFill = Color(0xCC0D0D11)
internal val SessionGlassCapsule = Color(0xE60D0D11)
internal val SessionGlassFillSoft = Color(0x990A0A0E)
internal val SessionGlassBorder = Color(0x24FFFFFF)
internal val SessionGlassBorderStrong = Color(0x33FFFFFF)
internal val SessionGlassBorderControl = Color(0x66FFFFFF)
internal val SessionGlassInk = Color(0xEDFFFFFF)
internal val SessionGlassInkSoft = Color(0xBDFFFFFF)
internal val SessionGlassInkMuted = Color(0x8FFFFFFF)
internal val SessionGlassInkDisabled = Color(0x4DFFFFFF)
internal val SessionGlassActiveFill = Color(0xD9FFFFFF)
internal val SessionGlassActiveInk = Color(0xFF0D0D11)
internal val SessionStatusOk = Color(0xFF22C55E)
internal val SessionStatusWarn = Color(0xFFEAB308)
internal val SessionStatusError = Color(0xFFFCA5A5)
internal val SessionViewOnlyFill = Color(0xE61A1400)
internal val SessionViewOnlyDot = Color(0xFFEAB308)

/** Swallows touches inside overlay surfaces so they never reach the remote video. */
internal fun Modifier.consumeOverlayTouches(): Modifier = pointerInput(Unit) {
    awaitPointerEventScope {
        while (true) {
            awaitPointerEvent(PointerEventPass.Final).changes.forEach { it.consume() }
        }
    }
}

/** Translucent graphite surface with a thin hairline border. Intercepts touches by default. */
@Composable
internal fun SessionGlassSurface(
    modifier: Modifier = Modifier,
    radius: Dp = 16.dp,
    fill: Color = SessionGlassFill,
    border: Color = SessionGlassBorder,
    consumeTouches: Boolean = true,
    content: @Composable () -> Unit,
) {
    val shape = RoundedCornerShape(radius)
    val touchModifier = if (consumeTouches) Modifier.consumeOverlayTouches() else Modifier
    Box(modifier = modifier.clip(shape).background(fill).border(1.dp, border, shape).then(touchModifier)) {
        content()
    }
}

/**
 * Compact pill button with a 48dp touch target and a smaller visual pill.
 * Pass [selected] for selectable/toggle chips and [role] for the matching semantics.
 */
@Composable
internal fun SessionGlassChip(
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    active: Boolean = false,
    accent: Color? = null,
    contentDescription: String? = null,
    role: Role = Role.Button,
    selected: Boolean? = null,
) {
    val shape = RoundedCornerShape(50)
    val fill = when {
        !enabled -> Color(0x4D0A0A0E)
        active -> SessionGlassActiveFill
        else -> SessionGlassFillSoft
    }
    val textColor = when {
        !enabled -> SessionGlassInkDisabled
        active -> SessionGlassActiveInk
        accent != null -> accent
        else -> SessionGlassInk
    }
    val borderColor = when {
        !enabled -> SessionGlassBorder
        active -> SessionGlassActiveFill
        else -> SessionGlassBorderControl
    }
    val interaction = if (selected != null) {
        Modifier.selectable(selected = selected, enabled = enabled, role = role, onClick = onClick)
    } else {
        Modifier.clickable(enabled = enabled, role = role, onClick = onClick)
    }
    val semanticsModifier = if (contentDescription != null) {
        Modifier.semantics { this.contentDescription = contentDescription }
    } else {
        Modifier
    }
    Box(
        modifier = modifier
            .widthIn(min = 48.dp)
            .heightIn(min = 48.dp)
            .then(interaction)
            .then(semanticsModifier),
        contentAlignment = Alignment.Center,
    ) {
        Box(
            modifier = Modifier
                .clip(shape)
                .background(fill)
                .border(1.dp, borderColor, shape)
                .padding(horizontal = 12.dp, vertical = 8.dp),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                text = label,
                color = textColor,
                fontSize = 13.sp,
                fontWeight = FontWeight.Medium,
                maxLines = 1,
            )
        }
    }
}

/** Full-width primary action for bottom sheets with a 48dp touch target. */
@Composable
internal fun SessionGlassPrimaryButton(
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
) {
    val shape = RoundedCornerShape(50)
    Box(
        modifier = modifier
            .heightIn(min = 48.dp)
            .clip(shape)
            .background(if (enabled) SessionGlassActiveFill else Color(0x4DFFFFFF))
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick)
            .padding(horizontal = 16.dp, vertical = 12.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = label,
            color = if (enabled) SessionGlassActiveInk else SessionGlassInkMuted,
            fontSize = 14.sp,
            fontWeight = FontWeight.SemiBold,
            maxLines = 1,
        )
    }
}

/** Keeps the screen awake and hides system bars for the active session. */
@Composable
internal fun ImmersiveSessionEffect() {
    val view = LocalView.current
    val lifecycleOwner = LocalLifecycleOwner.current
    DisposableEffect(view, lifecycleOwner) {
        var controller: WindowInsetsControllerCompat? = null
        var previousBehavior: Int? = null
        val previousKeepScreenOn = view.keepScreenOn

        fun applyImmersive() {
            runCatching {
                view.keepScreenOn = true
                if (!view.isAttachedToWindow) return@runCatching
                val window = view.context.findActivity()?.window ?: return@runCatching
                val insets = WindowCompat.getInsetsController(window, view)
                if (controller == null) {
                    previousBehavior = insets.systemBarsBehavior
                }
                controller = insets
                insets.systemBarsBehavior =
                    WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
                insets.hide(WindowInsetsCompat.Type.systemBars())
            }
        }

        val attachListener = object : View.OnAttachStateChangeListener {
            override fun onViewAttachedToWindow(v: View) = applyImmersive()
            override fun onViewDetachedFromWindow(v: View) = Unit
        }
        view.addOnAttachStateChangeListener(attachListener)
        val observer = LifecycleEventObserver { _, event ->
            if (event == Lifecycle.Event.ON_RESUME) applyImmersive()
        }
        lifecycleOwner.lifecycle.addObserver(observer)
        if (lifecycleOwner.lifecycle.currentState.isAtLeast(Lifecycle.State.RESUMED)) {
            applyImmersive()
        }
        onDispose {
            lifecycleOwner.lifecycle.removeObserver(observer)
            view.removeOnAttachStateChangeListener(attachListener)
            runCatching {
                view.keepScreenOn = previousKeepScreenOn
                val insets = controller
                if (insets != null) {
                    previousBehavior?.let { insets.systemBarsBehavior = it }
                    insets.show(WindowInsetsCompat.Type.systemBars())
                }
            }
        }
    }
}

private tailrec fun Context.findActivity(): Activity? = when (this) {
    is Activity -> this
    else -> (this as? ContextWrapper)?.baseContext?.findActivity()
}
