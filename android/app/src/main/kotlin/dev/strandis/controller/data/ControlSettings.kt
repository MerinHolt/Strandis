package dev.strandis.controller.data

import kotlinx.serialization.Serializable

@Serializable
enum class ControlMode {
    TOUCHPAD,
    ABSOLUTE,
}

/** Persisted cursor control preferences. Sensitivities are applied on the phone. */
@Serializable
data class ControlSettings(
    val mode: ControlMode = ControlMode.TOUCHPAD,
    val sensitivityX: Float = DEFAULT_SENSITIVITY,
    val sensitivityY: Float = DEFAULT_SENSITIVITY,
) {
    fun sanitized(): ControlSettings = copy(
        sensitivityX = sanitizeSensitivity(sensitivityX),
        sensitivityY = sanitizeSensitivity(sensitivityY),
    )

    companion object {
        const val MIN_SENSITIVITY = 0.2f
        const val MAX_SENSITIVITY = 3.0f
        const val DEFAULT_SENSITIVITY = 1f

        fun sanitizeSensitivity(value: Float): Float = when {
            !value.isFinite() -> DEFAULT_SENSITIVITY
            value < MIN_SENSITIVITY -> MIN_SENSITIVITY
            value > MAX_SENSITIVITY -> MAX_SENSITIVITY
            else -> value
        }
    }
}
