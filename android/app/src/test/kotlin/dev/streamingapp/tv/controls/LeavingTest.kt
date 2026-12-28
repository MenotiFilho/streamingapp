package dev.streamingapp.tv.controls

import dev.streamingapp.tv.player.PlayState
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class LeavingTest {
    @Test
    fun `leaving holds whatever is open, which writes the position`() {
        for (state in listOf(PlayState.PLAYING, PlayState.PAUSED, PlayState.OPENING)) {
            assertEquals(TvAction.setPaused(true), pausingOnLeave(Signal(1, state)))
        }
    }

    @Test
    fun `with nothing open, or ended, there is nothing to hold`() {
        assertNull(pausingOnLeave(null))
        assertNull(pausingOnLeave(Signal(1, PlayState.IDLE)))
        assertNull(pausingOnLeave(Signal(1, PlayState.ENDED)))
    }

    private val playingOn = Signal(1, PlayState.PLAYING)
    private val ended = Signal(1, PlayState.ENDED)

    @Test
    fun `a countdown does not run on behind the person's back`() {
        val counting = Playing(autoplay = Autoplay.Countdown("S1 E2", 4.0, 5.0))

        assertEquals(TvAction.CANCEL_AUTOPLAY, cancellingOnLeave(ended, counting))
        assertEquals(TvAction.CANCEL_AUTOPLAY, cancellingOnLeave(null, counting))
    }

    @Test
    fun `nor one the Host has yet to tell, while it looks for the next episode`() {
        // It goes on saying the Stream plays until it has the answer (ADR-0040).
        val looking = Playing(state = PlayState.PLAYING)

        assertEquals(TvAction.CANCEL_AUTOPLAY, cancellingOnLeave(ended, looking))
    }

    @Test
    fun `before the end there is nothing to cancel`() {
        assertNull(cancellingOnLeave(null, null))
        assertNull(cancellingOnLeave(null, Playing()))
        assertNull(cancellingOnLeave(playingOn, Playing(state = PlayState.PLAYING)))
    }

    @Test
    fun `what waits for an answer is left as it was`() {
        val held = Playing(autoplay = Autoplay.StillWatching("S1 E2"))
        val nothing = Playing(autoplay = Autoplay.NoStream("nothing"))

        assertNull(cancellingOnLeave(ended, held))
        assertNull(cancellingOnLeave(ended, nothing))
    }
}
