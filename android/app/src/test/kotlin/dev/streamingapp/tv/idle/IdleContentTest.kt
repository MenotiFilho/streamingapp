package dev.streamingapp.tv.idle

import dev.streamingapp.tv.start.FULL
import dev.streamingapp.tv.start.RECEIVER
import org.junit.Assert.assertEquals
import org.junit.Test

class IdleContentTest {
    private val words = IdleWords("10.0.0.2:7000", "4K7Q2M", listOf(RECEIVER), RECEIVER)

    private fun content(
        failure: String? = null,
        up: Boolean = true,
        read: IdleWords? = words,
        changing: Boolean = false,
    ) = idleContent(failure, up, read, "Living room", changing)

    @Test
    fun `ready is said with what a phone needs to pair`() {
        assertEquals(
            IdleContent.Ready(
                changes = false,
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
        assertEquals(IdleContent.NotServing("Living room", changes = false), content(read = words.copy(address = null)))
    }

    @Test
    fun `a TV in Full mode says nothing of pairing while the client comes up`() {
        assertEquals(IdleContent.Starting, content(read = words.copy(offered = listOf(FULL, RECEIVER), chosen = FULL)))
    }

    @Test
    fun `two modes and none chosen asks first`() {
        val offered = listOf(FULL, RECEIVER)
        assertEquals(
            IdleContent.ChooseMode(offered, null),
            content(read = words.copy(offered = offered, chosen = null)),
        )
    }

    @Test
    fun `Receiver mode asks again when the TV's own remote wants another`() {
        val offered = listOf(FULL, RECEIVER)
        val receiver = words.copy(offered = offered)
        assertEquals(IdleContent.ChooseMode(offered, RECEIVER), content(read = receiver, changing = true))
        // With or without a network: the TV's own remote needs none.
        assertEquals(
            IdleContent.ChooseMode(offered, RECEIVER),
            content(read = receiver.copy(address = null), changing = true),
        )
    }

    @Test
    fun `a TV with another mode says that it can be changed`() {
        val receiver = words.copy(offered = listOf(FULL, RECEIVER))
        assertEquals(true, (content(read = receiver) as IdleContent.Ready).changes)
        assertEquals(IdleContent.NotServing("Living room", changes = true), content(read = receiver.copy(address = null)))
    }

    @Test
    fun `there is nothing to change to with one mode, or once Full mode is taken`() {
        assertEquals(content(), content(changing = true))
        assertEquals(
            IdleContent.Starting,
            content(read = words.copy(offered = listOf(FULL, RECEIVER), chosen = FULL), changing = true),
        )
    }

    @Test
    fun `someone still to choose is told on the same ready screen, back to it once chosen`() {
        val asking = content(read = words.copy(choosing = true))
        assertEquals((content() as IdleContent.Ready).copy(choosing = true), asking)
        assertEquals(false, (content() as IdleContent.Ready).choosing)
    }
}
