package dev.strandis.controller.data

import kotlinx.serialization.Serializable

/** Persisted saved destination with its pinned leaf fingerprint. Never stores passwords or invites. */
@Serializable
data class SavedHost(
    val id: String,
    val label: String,
    val host: String,
    val port: Int,
    val pin: String,
    val safetyCode: String,
    val lastConnectedAt: Long,
)

@Serializable
data class HistoryEntry(
    val id: String,
    val host: String,
    val port: Int,
    val at: Long,
    val result: String,
)

@Serializable
data class SavedHostsDocument(
    val hosts: List<SavedHost> = emptyList(),
    val history: List<HistoryEntry> = emptyList(),
    val control: ControlSettings = ControlSettings(),
)

object HistoryResult {
    const val CONNECTED = "connected"
    const val AUTH_FAILED = "authFailed"
    const val PIN_MISMATCH = "pinMismatch"
    const val NETWORK_ERROR = "networkError"
    const val PROTOCOL_ERROR = "protocolError"
    const val INTERNAL_ERROR = "internalError"
    const val CANCELLED = "cancelled"
}

internal fun SavedHostsDocument.sanitized(): SavedHostsDocument {
    val cleanHosts = hosts
        .filter { host ->
            host.host.isNotBlank() &&
                host.port in 1..65535 &&
                host.pin.length == 64 &&
                host.pin.all { it in '0'..'9' || it in 'a'..'f' } &&
                host.safetyCode.length == 19 &&
                host.id.isNotBlank()
        }
        .take(MAX_HOSTS)
    val cleanHistory = history
        .filter { it.host.isNotBlank() && it.port in 1..65535 && it.at > 0 }
        .take(MAX_HISTORY)
    return SavedHostsDocument(cleanHosts, cleanHistory, control.sanitized())
}

/** Applies sanitized control preferences while keeping saved hosts and history intact. */
internal fun SavedHostsDocument.withControl(control: ControlSettings): SavedHostsDocument =
    copy(control = control.sanitized()).sanitized()

const val MAX_HISTORY = 200
private const val MAX_HOSTS = 200
