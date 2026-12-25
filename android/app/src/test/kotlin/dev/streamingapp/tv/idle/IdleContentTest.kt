package dev.streamingapp.tv.idle

import dev.streamingapp.tv.start.FULL
import dev.streamingapp.tv.start.RECEIVER
import org.junit.Assert.assertEquals
import org.junit.Test

class IdleContentTest {
    private val words = IdleWords("10.0.0.2:7000", "4K7Q2M", listOf(RECEIVER), RECEIVER)

    private fun content(failure: String? = null, up: Boolean = true, read: IdleWords? = words) =
        idleContent(failure, up, read, "Living room")

    @Test
    fun `ready is said with what a phone needs to pair`() {
        assertEquals(
            IdleContent.Ready(
                name = "Living room",
                address = "http://10.0.0.2:7000",
                code = "4K7Q2M",
                link = "http://10.0.0.2:7000/#code=4K7Q2M",
            ),
            content(),
        )
    }

    @Test
    fun `before the Host is up and read it is starting`() {
        assertEquals(IdleContent.Starting, content(up = false))
        assertEquals(IdleContent.Starting, content(read = null))
    }

    @Test
    fun `a Host that could not start says why`() {
        assertEquals(IdleContent.Failed("No room."), content(failure = "No room.", up = false))
    }

    @Test
    fun `with no address nothing is ready to scan`() {
        assertEquals(IdleContent.NotServing("Living room"), content(read = words.copy(address = null)))
    }

    @Test
    fun `a TV in Full mode says nothing of pairing while the client comes up`() {
        assertEquals(IdleContent.Starting, content(read = words.copy(offered = listOf(FULL, RECEIVER), chosen = FULL)))
    }

    @Test
    fun `two modes and none chosen asks first`() {
        val offered = listOf(FULL, RECEIVER)
        assertEquals(
            IdleContent.ChooseMode(offered),
            content(read = words.copy(offered = offered, chosen = null)),
        )
    }
}
