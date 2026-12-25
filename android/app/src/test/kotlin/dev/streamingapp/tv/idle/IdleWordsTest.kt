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
    fun `the modes come from it too, none where the Host has none`() {
        assertEquals(
            IdleWords(null, "A", listOf("full", "receiver"), null),
            idleWords("""{"pairingCode":"A","mode":{"offered":["full","receiver"],"chosen":null}}"""),
        )
        assertEquals(
            IdleWords(null, "A", listOf("receiver"), "receiver"),
            idleWords("""{"pairingCode":"A","mode":{"offered":["receiver"],"chosen":"receiver"}}"""),
        )
        assertEquals(IdleWords(null, "A"), idleWords("""{"pairingCode":"A","mode":null}"""))
    }

    @Test
    fun `no Snapshot, no words`() {
        assertNull(idleWords(""))
    }
}
