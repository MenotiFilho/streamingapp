package dev.streamingapp.tv.idle

import org.junit.Assert.assertEquals
import org.junit.Test

/** The QR code says what the window's does (`src/core/pairingLink.ts`). */
class PairingLinkTest {
    @Test
    fun `the code goes in the fragment of the page's address`() {
        assertEquals("http://192.168.1.20:8090/#code=4K7Q2M", pairingLink("192.168.1.20:8090", "4K7Q2M"))
    }

    @Test
    fun `an address that names its scheme keeps it`() {
        assertEquals("https://host.local", pageUrl("https://host.local"))
        assertEquals("http://host.local:8090", pageUrl("host.local:8090"))
    }
}
