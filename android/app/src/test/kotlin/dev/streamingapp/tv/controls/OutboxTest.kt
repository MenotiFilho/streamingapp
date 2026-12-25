package dev.streamingapp.tv.controls

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class OutboxTest {
    private val outbox = Outbox()

    @Test
    fun `one seek is out at a time, and only the last waits`() {
        assertEquals(TvAction.seekTo(10.0), outbox.offer(TvAction.seekTo(10.0)))
        assertNull(outbox.offer(TvAction.seekTo(20.0)))
        assertNull(outbox.offer(TvAction.seekTo(30.0)))
        assertEquals(TvAction.seekTo(30.0), outbox.done(TvAction.seekTo(10.0)))
        assertNull(outbox.done(TvAction.seekTo(30.0)))
    }

    @Test
    fun `an episode step holds up no control, and is not asked twice`() {
        assertEquals(TvAction.NEXT_EPISODE, outbox.offer(TvAction.NEXT_EPISODE))
        assertNull(outbox.offer(TvAction.NEXT_EPISODE))
        assertEquals(TvAction.STOP, outbox.offer(TvAction.STOP))
        assertNull(outbox.done(TvAction.NEXT_EPISODE))
    }

    @Test
    fun `a stop leaves nothing waiting from before it`() {
        outbox.offer(TvAction.setPaused(true))
        outbox.offer(TvAction.seekTo(20.0))
        outbox.offer(TvAction.STOP)
        assertEquals(TvAction.STOP, outbox.done(TvAction.setPaused(true)))
        assertNull(outbox.done(TvAction.STOP))
    }
}
