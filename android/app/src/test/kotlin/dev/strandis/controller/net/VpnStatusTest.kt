package dev.strandis.controller.net

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class VpnStatusTest {
    @Test
    fun detectsVpnTransportFlag() {
        assertTrue(VpnStatus.isVpnActive(setOf(VpnStatus.TRANSPORT_VPN)))
        assertTrue(VpnStatus.isVpnActive(setOf(1, VpnStatus.TRANSPORT_VPN)))
    }

    @Test
    fun ignoresNonVpnTransports() {
        assertFalse(VpnStatus.isVpnActive(emptySet()))
        assertFalse(VpnStatus.isVpnActive(setOf(1)))
        assertFalse(VpnStatus.isVpnActive(setOf(0, 1, 3)))
    }
}
