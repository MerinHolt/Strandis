package dev.strandis.controller.net

import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities

/**
 * Detects whether the active network uses the VPN transport so the Connect
 * screen can warn that a tunnel may block LAN connections. Detection is
 * fail-safe: a missing service, permission or system error means "no VPN".
 */
object VpnStatus {
    /** Same value as NetworkCapabilities.TRANSPORT_VPN; kept local for pure JVM tests. */
    const val TRANSPORT_VPN = 4

    /** Pure decision over the set of active transport types. */
    fun isVpnActive(transports: Set<Int>): Boolean = TRANSPORT_VPN in transports

    fun isVpnActive(context: Context): Boolean {
        return try {
            val manager = context.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
                ?: return false
            val network = manager.activeNetwork ?: return false
            val capabilities = manager.getNetworkCapabilities(network) ?: return false
            val transports = if (capabilities.hasTransport(NetworkCapabilities.TRANSPORT_VPN)) {
                setOf(TRANSPORT_VPN)
            } else {
                emptySet()
            }
            isVpnActive(transports)
        } catch (error: RuntimeException) {
            false
        }
    }
}
