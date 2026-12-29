package dev.strandis.controller.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.selection.LocalTextSelectionColors
import androidx.compose.foundation.text.selection.TextSelectionColors
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.error
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.password
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/**
 * Glass text field: Ink2 label above a dark inset well with light ink text.
 * Border is white 40 % at rest, white 70 % when focused and red when invalid.
 * TalkBack reads the label as the field description, the error via error(), and
 * masked input (password visual transformation) is flagged with password().
 */
@Composable
internal fun ConnectGlassTextField(
    value: String,
    onValueChange: (String) -> Unit,
    label: String,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    isError: Boolean = false,
    supportingText: String? = null,
    placeholder: String? = null,
    singleLine: Boolean = true,
    minLines: Int = 1,
    maxLines: Int = if (singleLine) 1 else 6,
    keyboardOptions: KeyboardOptions = KeyboardOptions.Default,
    visualTransformation: VisualTransformation = VisualTransformation.None,
) {
    val interaction = remember { MutableInteractionSource() }
    val focused by interaction.collectIsFocusedAsState()
    val shape = ConnectGlass.WellShape
    val isPassword = visualTransformation is PasswordVisualTransformation
    val borderColor = when {
        isError -> ConnectGlass.Error
        focused -> ConnectGlass.FieldBorderFocused
        else -> ConnectGlass.FieldBorderResting
    }
    val borderWidth = if (focused || isError) 1.5.dp else 1.dp
    val fill = if (focused) ConnectGlass.FieldFillFocused else ConnectGlass.WellFill
    val selectionColors = remember {
        TextSelectionColors(handleColor = Color.White, backgroundColor = Color(0x4DFFFFFF))
    }
    Column(
        modifier = modifier.alpha(if (enabled) 1f else 0.55f),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Text(
            text = label,
            color = ConnectGlass.Ink2,
            fontSize = 12.5.sp,
            fontWeight = FontWeight.Medium,
            lineHeight = 16.sp,
            modifier = Modifier.padding(start = 4.dp),
        )
        CompositionLocalProvider(LocalTextSelectionColors provides selectionColors) {
            BasicTextField(
                value = value,
                onValueChange = onValueChange,
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(min = 50.dp)
                    .semantics {
                        contentDescription = label
                        if (isPassword) password()
                        if (isError && !supportingText.isNullOrBlank()) {
                            error(supportingText)
                        }
                    },
                enabled = enabled,
                textStyle = TextStyle(
                    color = ConnectGlass.Ink1,
                    fontSize = 15.sp,
                    lineHeight = 21.sp,
                ),
                keyboardOptions = keyboardOptions,
                singleLine = singleLine,
                maxLines = maxLines,
                minLines = minLines,
                visualTransformation = visualTransformation,
                interactionSource = interaction,
                cursorBrush = SolidColor(ConnectGlass.Ink1),
                decorationBox = { innerTextField ->
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(shape)
                            .background(fill)
                            .border(borderWidth, borderColor, shape)
                            .padding(horizontal = 14.dp, vertical = 13.dp),
                        contentAlignment = if (singleLine) Alignment.CenterStart else Alignment.TopStart,
                    ) {
                        if (value.isEmpty() && placeholder != null) {
                            Text(
                                text = placeholder,
                                color = ConnectGlass.Ink3,
                                fontSize = 14.sp,
                                lineHeight = 20.sp,
                            )
                        }
                        innerTextField()
                    }
                },
            )
        }
        if (supportingText != null) {
            Text(
                text = supportingText,
                color = if (isError) ConnectGlass.ErrorText else ConnectGlass.Ink3,
                fontSize = 12.5.sp,
                lineHeight = 16.sp,
                modifier = Modifier
                    .padding(start = 4.dp)
                    .then(
                        if (isError) {
                            Modifier.semantics { liveRegion = LiveRegionMode.Polite }
                        } else {
                            Modifier
                        },
                    ),
            )
        }
    }
}
