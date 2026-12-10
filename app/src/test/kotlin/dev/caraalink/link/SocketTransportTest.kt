package dev.caraalink.link

import dev.caraalink.nativebridge.NativeBridge
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SocketTransportTest {
    @Test
    fun acceptsOnlyTheWifiDirectInterface() {
        assertTrue(NativeBridge.acceptsInterface("p2p-wlan0-0"))
        assertFalse(NativeBridge.acceptsInterface("wlan0"))
        assertFalse(NativeBridge.acceptsInterface("lo"))
        assertFalse(NativeBridge.acceptsInterface(null))
    }
}
