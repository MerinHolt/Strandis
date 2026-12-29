package dev.strandis.controller.session

import dev.strandis.controller.data.ControlSettings

/**
 * Reconciles local control edits with persisted repository documents.
 * Before any local edit the stored document is authoritative and adopted into memory.
 * Once a local edit has happened, the in-memory value stays authoritative: a repository
 * document emission queued before the save can arrive after [onPersisted] and must never
 * revert live settings. Saves are written sequentially, so local state is always newest.
 */
internal class ControlUpdateGate(initial: ControlSettings = ControlSettings()) {
    data class PendingWrite(val version: Long, val settings: ControlSettings)

    private val lock = Any()
    private var localVersion = 0L
    private var persistedVersion = 0L

    var current: ControlSettings = initial.sanitized()
        private set

    fun localUpdate(settings: ControlSettings): PendingWrite {
        val clean = settings.sanitized()
        return synchronized(lock) {
            localVersion += 1L
            current = clean
            PendingWrite(localVersion, clean)
        }
    }

    /**
     * Returns the control value to adopt, or null when a local edit owns the live value.
     * Repository documents are only adopted before the first local edit.
     */
    fun onDocument(document: ControlSettings): ControlSettings? = synchronized(lock) {
        if (localVersion > 0L) return null
        val clean = document.sanitized()
        current = clean
        clean
    }

    fun onPersisted(version: Long) {
        synchronized(lock) {
            if (version > persistedVersion) persistedVersion = version
        }
    }

    val hasPendingWrite: Boolean
        get() = synchronized(lock) { persistedVersion != localVersion }
}
