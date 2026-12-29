package dev.strandis.controller.ui

import android.content.Context
import android.text.InputType
import android.view.KeyEvent
import android.view.View
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.widget.EditText
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import dev.strandis.controller.R
import dev.strandis.controller.session.SessionController

interface ImeBridge {
    fun onText(text: String)
    fun onBackspace()
    fun onEnter()
}

class StrandisEditText(context: Context, private val bridge: ImeBridge) : EditText(context) {
    init {
        background = null
        setTextColor(android.graphics.Color.TRANSPARENT)
        inputType = InputType.TYPE_CLASS_TEXT or
            InputType.TYPE_TEXT_FLAG_MULTI_LINE or
            InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
        setSingleLine(false)
        importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO
        isFocusable = true
        isFocusableInTouchMode = true
    }

    override fun onCreateInputConnection(outAttrs: EditorInfo): InputConnection {
        outAttrs.inputType = inputType
        outAttrs.imeOptions = EditorInfo.IME_ACTION_NONE or
            EditorInfo.IME_FLAG_NO_EXTRACT_UI or
            EditorInfo.IME_FLAG_NO_FULLSCREEN
        return StrandisInputConnection(this, bridge)
    }
}

private class StrandisInputConnection(
    target: EditText,
    private val bridge: ImeBridge,
) : BaseInputConnection(target, true) {
    override fun commitText(text: CharSequence?, newCursorPosition: Int): Boolean {
        val value = text?.toString().orEmpty()
        if (value.isNotEmpty()) {
            if (value == "\n") bridge.onEnter() else bridge.onText(value)
        }
        editable?.clear()
        return true
    }

    override fun setComposingText(text: CharSequence?, newCursorPosition: Int): Boolean {
        // Composing text is ignored so only committed words reach the host.
        editable?.clear()
        return true
    }

    override fun finishComposingText(): Boolean = true

    override fun deleteSurroundingText(beforeLength: Int, afterLength: Int): Boolean {
        if (beforeLength > 0) {
            repeat(beforeLength.coerceAtMost(16)) { bridge.onBackspace() }
        }
        return true
    }

    override fun sendKeyEvent(event: KeyEvent): Boolean {
        if (event.action == KeyEvent.ACTION_DOWN) {
            when (event.keyCode) {
                KeyEvent.KEYCODE_DEL -> {
                    bridge.onBackspace()
                    return true
                }
                KeyEvent.KEYCODE_ENTER, KeyEvent.KEYCODE_NUMPAD_ENTER -> {
                    bridge.onEnter()
                    return true
                }
            }
            return false
        }
        if (event.action == KeyEvent.ACTION_UP) {
            if (event.keyCode == KeyEvent.KEYCODE_DEL ||
                event.keyCode == KeyEvent.KEYCODE_ENTER ||
                event.keyCode == KeyEvent.KEYCODE_NUMPAD_ENTER
            ) {
                return true
            }
        }
        return false
    }
}

@Composable
fun HiddenImeField(bridge: ImeBridge, onFieldReady: (EditText) -> Unit) {
    AndroidView(
        factory = { context -> StrandisEditText(context, bridge).also(onFieldReady) },
        modifier = Modifier.size(1.dp),
    )
}

private data class KeyChipSpec(val label: Int, val code: String)

private val SPECIAL_KEYS = listOf(
    KeyChipSpec(R.string.key_esc, "Escape"),
    KeyChipSpec(R.string.key_tab, "Tab"),
    KeyChipSpec(R.string.key_left, "ArrowLeft"),
    KeyChipSpec(R.string.key_up, "ArrowUp"),
    KeyChipSpec(R.string.key_down, "ArrowDown"),
    KeyChipSpec(R.string.key_right, "ArrowRight"),
    KeyChipSpec(R.string.key_home, "Home"),
    KeyChipSpec(R.string.key_end, "End"),
    KeyChipSpec(R.string.key_pgup, "PageUp"),
    KeyChipSpec(R.string.key_pgdn, "PageDown"),
    KeyChipSpec(R.string.key_backspace, "Backspace"),
    KeyChipSpec(R.string.key_enter, "Enter"),
    KeyChipSpec(R.string.key_delete, "Delete"),
)

@Composable
fun SessionKeyBar(
    enabled: Boolean,
    stickyCtrl: Boolean,
    stickyAlt: Boolean,
    stickyShift: Boolean,
    onToggleCtrl: () -> Unit,
    onToggleAlt: () -> Unit,
    onToggleShift: () -> Unit,
    onKey: (String) -> Unit,
) {
    Row(
        modifier = Modifier
            .horizontalScroll(rememberScrollState())
            .padding(horizontal = 8.dp, vertical = 4.dp),
        horizontalArrangement = Arrangement.spacedBy(6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        KeyChip(stringResource(R.string.key_ctrl), active = stickyCtrl, enabled = enabled, onClick = onToggleCtrl)
        KeyChip(stringResource(R.string.key_alt), active = stickyAlt, enabled = enabled, onClick = onToggleAlt)
        KeyChip(stringResource(R.string.key_shift), active = stickyShift, enabled = enabled, onClick = onToggleShift)
        SPECIAL_KEYS.forEach { spec ->
            KeyChip(
                label = stringResource(spec.label),
                active = false,
                enabled = enabled,
                onClick = { onKey(spec.code) },
            )
        }
    }
}

@Composable
private fun KeyChip(
    label: String,
    active: Boolean,
    enabled: Boolean,
    onClick: () -> Unit,
) {
    val background = when {
        !enabled -> MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.4f)
        active -> MaterialTheme.colorScheme.primary
        else -> MaterialTheme.colorScheme.surfaceVariant
    }
    val foreground = when {
        !enabled -> MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.5f)
        active -> MaterialTheme.colorScheme.onPrimary
        else -> MaterialTheme.colorScheme.onSurfaceVariant
    }
    Box(
        modifier = Modifier
            .height(40.dp)
            .clip(RoundedCornerShape(8.dp))
            .background(background)
            .clickable(enabled = enabled, onClick = onClick)
            .padding(horizontal = 12.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = label,
            color = foreground,
            style = MaterialTheme.typography.labelLarge,
            maxLines = 1,
        )
    }
}

/** Builds a bridge whose callbacks always see the latest session state. */
@Composable
fun rememberImeBridge(
    onText: (String) -> Unit,
    onKey: (String) -> Unit,
): ImeBridge {
    val textHolder = androidx.compose.runtime.rememberUpdatedState(onText)
    val keyHolder = androidx.compose.runtime.rememberUpdatedState(onKey)
    return androidx.compose.runtime.remember {
        object : ImeBridge {
            override fun onText(text: String) = textHolder.value(text)
            override fun onBackspace() = keyHolder.value("Backspace")
            override fun onEnter() = keyHolder.value("Enter")
        }
    }
}
