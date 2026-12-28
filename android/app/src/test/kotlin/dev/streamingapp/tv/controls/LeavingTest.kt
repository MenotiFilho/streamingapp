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

    @Test
    fun `a countdown does not run on behind the person's back`() {
        val counting = Playing(autoplay = Autoplay.Countdown("S1 E2", 4.0, 5.0))

        assertEquals(TvAction.CANCEL_AUTOPLAY, cancellingOnLeave(counting))
    }

    @Test
    fun `nor one the Host has yet to tell, whatever its Snapshot says meanwhile`() {
        // It goes on saying the Stream plays while it looks (ADR-0040).
        for (snapshot in listOf(null, Playing(), Playing(state = PlayState.PLAYING))) {
            assertEquals(TvAction.CANCEL_AUTOPLAY, cancellingOnLeave(snapshot))
        }
    }

    @Test
    fun `what waits for an answer is left as it was`() {
        assertNull(cancellingOnLeave(Playing(autoplay = Autoplay.StillWatching("S1 E2"))))
        assertNull(cancellingOnLeave(Playing(autoplay = Autoplay.NoStream("nothing"))))
    }
}
