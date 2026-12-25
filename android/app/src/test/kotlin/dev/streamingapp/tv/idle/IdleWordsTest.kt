package dev.streamingapp.tv.idle

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class IdleWordsTest {
    @Test
    fun `the address and the Pairing code come from the Snapshot`() {
        assertEquals(
            IdleWords("10.0.0.2:7000", "4K7Q2M"),
            idleWords("""{"address":"10.0.0.2:7000","pairingCode":"4K7Q2M"}"""),
        )
        assertEquals(IdleWords(null, "4K7Q2M"), idleWords("""{"address":null,"pairingCode":"4K7Q2M"}"""))
    }

    @Test
    fun `no Snapshot, no words`() {
        assertNull(idleWords(""))
    }
}
