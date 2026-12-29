package dev.strandis.controller.protocol

/** Supported W3C UI Events key codes for v1 (87 entries from protocol/keymap.json). */
object Keymap {
    private val letters = ('A'..'Z').map { "Key$it" }
    private val digits = (0..9).map { "Digit$it" }
    private val punctuation = listOf(
        "Backquote", "Minus", "Equal", "BracketLeft", "BracketRight", "Backslash",
        "Semicolon", "Quote", "Comma", "Period", "Slash",
    )
    private val editing = listOf(
        "Enter", "Escape", "Tab", "Backspace", "Delete", "Insert", "Home", "End", "PageUp", "PageDown",
    )
    private val arrows = listOf("ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight")
    private val modifiers = listOf(
        "ShiftLeft", "ShiftRight", "ControlLeft", "ControlRight",
        "AltLeft", "AltRight", "MetaLeft", "MetaRight",
    )
    private val functionKeys = (1..12).map { "F$it" }
    private val locks = listOf("CapsLock", "NumLock", "ScrollLock", "Pause", "PrintScreen")

    val CODES: List<String> = letters + digits + punctuation + editing + arrows +
        listOf("Space") + modifiers + functionKeys + locks

    val CODE_SET: Set<String> = CODES.toSet()

    val CONTROL_CODES: Set<String> = setOf("ControlLeft", "ControlRight")
    val ALT_CODES: Set<String> = setOf("AltLeft", "AltRight")
    val META_CODES: Set<String> = setOf("MetaLeft", "MetaRight")
    val SHIFT_CODES: Set<String> = setOf("ShiftLeft", "ShiftRight")
    val TEXT_BLOCKING_CODES: Set<String> = CONTROL_CODES + ALT_CODES + META_CODES

    fun isSupported(code: String): Boolean = code in CODE_SET

    fun isModifier(code: String): Boolean = code in SHIFT_CODES || code in CONTROL_CODES || code in ALT_CODES || code in META_CODES
}
