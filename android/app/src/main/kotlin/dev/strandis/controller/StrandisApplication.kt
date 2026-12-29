package dev.strandis.controller

import android.app.Application
import dev.strandis.controller.data.HostRepository
import dev.strandis.controller.session.SessionController
import dev.strandis.controller.session.VideoPipeline
import dev.strandis.controller.updater.UpdateController
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch

/** Process-wide container. Holds no passwords; the session lives only in the foreground. */
class StrandisApplication : Application() {
    private val appScope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    val repository: HostRepository by lazy { HostRepository(this) }

    val video: VideoPipeline by lazy { VideoPipeline() }

    val controller: SessionController by lazy {
        SessionController(repository, video, appScope)
    }

    val updates: UpdateController by lazy {
        UpdateController(context = this, scope = appScope)
    }

    override fun onCreate() {
        super.onCreate()
        appScope.launch {
            updates.check(silent = true)
        }
    }
}
