package dev.streamingapp.tv.player

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class FirstFrameWatchTest {
    private val watch = FirstFrameWatch()

    private fun look(
        at: Long,
        shouldPlay: Boolean = true,
        hasVideo: Boolean = true,
        buffered: Long = 3_000,
        drawn: Boolean = false,
    ) = watch.look(at, shouldPlay, hasVideo, buffered, drawn)

    @Test
    fun `six seconds with bytes to show and no frame is a failure`() {
        assertFalse(look(1_000))
        assertFalse(look(6_999))
        assertTrue(look(7_000))
    }

    @Test
    fun `the wait starts again whenever it should not be drawing`() {
        assertFalse(look(0))
        assertFalse(look(5_000, shouldPlay = false))
        assertFalse(look(8_000))
        assertFalse(look(13_000, buffered = 2_999))
        assertFalse(look(20_000))
        assertTrue(look(26_000))
    }

    @Test
    fun `a Stream without video is not a failure`() {
        assertFalse(look(0, hasVideo = false))
        assertFalse(look(60_000, hasVideo = false))
    }

    @Test
    fun `one frame ends the watch`() {
        assertFalse(look(0, drawn = true))
        assertFalse(look(1_000))
        assertFalse(look(60_000))
    }
}
