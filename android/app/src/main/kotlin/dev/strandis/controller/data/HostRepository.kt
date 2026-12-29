package dev.strandis.controller.data

import android.content.Context
import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.datastore.preferences.preferencesDataStore
import java.util.UUID
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json

private val Context.strandisHostStore: DataStore<Preferences> by preferencesDataStore(name = "strandis_hosts")

private val DOC_KEY = stringPreferencesKey("document_v1")

class HostRepository(context: Context) {
    private val store = context.applicationContext.strandisHostStore
    private val json = Json {
        ignoreUnknownKeys = true
        encodeDefaults = true
    }

    val document: Flow<SavedHostsDocument> = store.data
        .map { prefs -> decode(prefs[DOC_KEY]) }
        .distinctUntilChanged()

    suspend fun snapshot(): SavedHostsDocument = document.first()

    suspend fun findSaved(host: String, port: Int): SavedHost? =
        snapshot().hosts.firstOrNull { it.host == host && it.port == port }

    suspend fun saveHost(
        host: String,
        port: Int,
        pin: String,
        safetyCode: String,
        label: String? = null,
        now: Long = System.currentTimeMillis(),
    ): SavedHost {
        var saved: SavedHost? = null
        store.edit { prefs ->
            val doc = decode(prefs[DOC_KEY])
            val existing = doc.hosts.firstOrNull { it.host == host && it.port == port }
            val entry = if (existing != null) {
                existing.copy(
                    label = label?.trim()?.takeIf { it.isNotEmpty() } ?: existing.label,
                    pin = pin,
                    safetyCode = safetyCode,
                    lastConnectedAt = now,
                )
            } else {
                SavedHost(
                    id = UUID.randomUUID().toString(),
                    label = label?.trim()?.takeIf { it.isNotEmpty() } ?: host,
                    host = host,
                    port = port,
                    pin = pin,
                    safetyCode = safetyCode,
                    lastConnectedAt = now,
                )
            }
            val hosts = doc.hosts.filterNot { it.host == host && it.port == port } + entry
            saved = entry
            prefs[DOC_KEY] = json.encodeToString(doc.copy(hosts = hosts).sanitized())
        }
        return saved ?: error("save failed")
    }

    suspend fun touchConnected(host: String, port: Int, now: Long = System.currentTimeMillis()) {
        store.edit { prefs ->
            val doc = decode(prefs[DOC_KEY])
            if (doc.hosts.none { it.host == host && it.port == port }) return@edit
            val hosts = doc.hosts.map {
                if (it.host == host && it.port == port) it.copy(lastConnectedAt = now) else it
            }
            prefs[DOC_KEY] = json.encodeToString(doc.copy(hosts = hosts))
        }
    }

    suspend fun deleteHost(id: String) {
        store.edit { prefs ->
            val doc = decode(prefs[DOC_KEY])
            prefs[DOC_KEY] = json.encodeToString(doc.copy(hosts = doc.hosts.filterNot { it.id == id }))
        }
    }

    /** Removes saved pins for a destination after an explicit user reset-trust action. */
    suspend fun resetTrust(host: String, port: Int) {
        store.edit { prefs ->
            val doc = decode(prefs[DOC_KEY])
            val hosts = doc.hosts.filterNot { it.host == host && it.port == port }
            prefs[DOC_KEY] = json.encodeToString(doc.copy(hosts = hosts))
        }
    }

    suspend fun addHistory(
        host: String,
        port: Int,
        result: String,
        now: Long = System.currentTimeMillis(),
    ) {
        store.edit { prefs ->
            val doc = decode(prefs[DOC_KEY])
            val entry = HistoryEntry(
                id = UUID.randomUUID().toString(),
                host = host,
                port = port,
                at = now,
                result = result,
            )
            val history = (listOf(entry) + doc.history).take(MAX_HISTORY)
            prefs[DOC_KEY] = json.encodeToString(doc.copy(history = history).sanitized())
        }
    }

    suspend fun clearHistory() {
        store.edit { prefs ->
            val doc = decode(prefs[DOC_KEY])
            prefs[DOC_KEY] = json.encodeToString(doc.copy(history = emptyList()))
        }
    }

    suspend fun saveControl(control: ControlSettings) {
        store.edit { prefs ->
            val doc = decode(prefs[DOC_KEY])
            prefs[DOC_KEY] = json.encodeToString(doc.withControl(control))
        }
    }

    private fun decode(raw: String?): SavedHostsDocument {
        if (raw.isNullOrEmpty()) return SavedHostsDocument()
        return try {
            json.decodeFromString<SavedHostsDocument>(raw).sanitized()
        } catch (error: Exception) {
            SavedHostsDocument()
        }
    }
}
