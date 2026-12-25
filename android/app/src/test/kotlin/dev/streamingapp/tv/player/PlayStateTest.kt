package dev.streamingapp.tv.player

import org.junit.Assert.assertEquals
import org.junit.Test

class PlayStateTest {
    @Test
    fun `opening until loaded, then playing or paused`() {
        assertEquals(PlayState.OPENING, playState(failed = false, ended = false, loaded = false, playWhenReady = true))
        assertEquals(PlayState.OPENING, playState(failed = false, ended = false, loaded = false, playWhenReady = false))
        assertEquals(PlayState.PLAYING, playState(failed = false, ended = false, loaded = true, playWhenReady = true))
        assertEquals(PlayState.PAUSED, playState(failed = false, ended = false, loaded = true, playWhenReady = false))
    }

    @Test
    fun `a failure is idle and an end is ended`() {
        assertEquals(PlayState.IDLE, playState(failed = true, ended = true, loaded = true, playWhenReady = true))
        assertEquals(PlayState.ENDED, playState(failed = false, ended = true, loaded = false, playWhenReady = true))
    }

    @Test
    fun `a seek stays inside the Stream`() {
        assertEquals(0.0, landing(-5.0, 100.0), 0.0)
        assertEquals(100.0, landing(500.0, 100.0), 0.0)
        assertEquals(500.0, landing(500.0, null), 0.0)
    }
}
