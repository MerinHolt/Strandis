package dev.strandis.controller.ui

import androidx.annotation.StringRes
import dev.strandis.controller.R
import dev.strandis.controller.protocol.InviteErrorReason
import dev.strandis.controller.session.ConnectionErrorKind
import dev.strandis.controller.protocol.StreamRunState

/** Maps protocol and session enums to Russian string resources. */
@StringRes
fun inviteErrorResource(reason: InviteErrorReason): Int = when (reason) {
    InviteErrorReason.TOO_LONG -> R.string.invite_error_tooLong
    InviteErrorReason.INVALID_CHARACTER -> R.string.invite_error_invalidCharacter
    InviteErrorReason.WRONG_SCHEME -> R.string.invite_error_wrongScheme
    InviteErrorReason.FRAGMENT -> R.string.invite_error_fragment
    InviteErrorReason.INVALID_PATH -> R.string.invite_error_invalidPath
    InviteErrorReason.USER_INFO -> R.string.invite_error_userInfo
    InviteErrorReason.INVALID_HOST -> R.string.invite_error_invalidHost
    InviteErrorReason.MISSING_PORT -> R.string.invite_error_missingPort
    InviteErrorReason.INVALID_PORT -> R.string.invite_error_invalidPort
    InviteErrorReason.MISSING_FINGERPRINT -> R.string.invite_error_missingFingerprint
    InviteErrorReason.MALFORMED_QUERY -> R.string.invite_error_malformedQuery
    InviteErrorReason.UNKNOWN_PARAMETER -> R.string.invite_error_unknownParameter
    InviteErrorReason.DUPLICATE_PARAMETER -> R.string.invite_error_duplicateParameter
    InviteErrorReason.INVALID_FINGERPRINT -> R.string.invite_error_invalidFingerprint
}

@StringRes
fun connectionErrorResource(kind: ConnectionErrorKind): Int = when (kind) {
    ConnectionErrorKind.Network -> R.string.error_network
    ConnectionErrorKind.Timeout -> R.string.error_timeout
    ConnectionErrorKind.TlsHandshake -> R.string.error_tls
    ConnectionErrorKind.PinMismatch -> R.string.error_pin
    ConnectionErrorKind.Alpn -> R.string.error_alpn
    ConnectionErrorKind.Protocol -> R.string.error_protocol
    ConnectionErrorKind.UnsupportedVersion -> R.string.error_version
    ConnectionErrorKind.Busy -> R.string.error_busy
    ConnectionErrorKind.Locked -> R.string.error_locked
    ConnectionErrorKind.InvalidCredentials -> R.string.error_credentials
    ConnectionErrorKind.ApprovalDenied -> R.string.error_approval_denied
    ConnectionErrorKind.AuthTimeout -> R.string.error_auth_timeout
    ConnectionErrorKind.Internal -> R.string.error_internal
    ConnectionErrorKind.ConnectionClosed -> R.string.error_closed
    ConnectionErrorKind.IdleTimeout -> R.string.error_idle
    ConnectionErrorKind.WriteTimeout -> R.string.error_write
}

@StringRes
fun historyResultResource(result: String): Int = when (result) {
    "connected" -> R.string.settings_history_result_connected
    "authFailed" -> R.string.settings_history_result_authFailed
    "pinMismatch" -> R.string.settings_history_result_pinMismatch
    "networkError" -> R.string.settings_history_result_networkError
    "protocolError" -> R.string.settings_history_result_protocolError
    "internalError" -> R.string.settings_history_result_internalError
    "cancelled" -> R.string.settings_history_result_cancelled
    else -> R.string.settings_history_result_networkError
}

@StringRes
fun streamStateResource(state: StreamRunState?): Int = when (state) {
    StreamRunState.RUNNING -> R.string.stream_state_running
    StreamRunState.PAUSED -> R.string.stream_state_paused
    StreamRunState.STOPPED -> R.string.stream_state_stopped
    StreamRunState.ERROR -> R.string.stream_state_error
    null -> R.string.stream_state_none
}
