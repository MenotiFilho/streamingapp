package dev.streamingapp.tv.player

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class AwayTest {
    private val open = Command.Open(1, "http://example.test/a", null)

    @Test
    fun `a screen that is shown takes everything`() {
        for (sdk in listOf(25, 29, 34)) {
            assertEquals(Asked.TAKE, asked(open, away = false, sdk = sdk))
            assertEquals(Asked.TAKE, asked(Command.Pause(false), away = false, sdk = sdk))
        }
    }

    @Test
    fun `before Android 10 what would make sound opens the app`() {
        for (sdk in listOf(25, 28)) {
            assertEquals(Asked.WAKE, asked(open, away = true, sdk = sdk))
            assertEquals(Asked.WAKE, asked(Command.Pause(false), away = true, sdk = sdk))
        }
    }

    @Test
    fun `from Android 10 it is refused`() {
        for (sdk in listOf(29, 34)) {
            assertEquals(Asked.REFUSE, asked(open, away = true, sdk = sdk))
            assertEquals(Asked.REFUSE, asked(Command.Pause(false), away = true, sdk = sdk))
        }
    }

    @Test
    fun `what makes no sound is taken while away`() {
        for (command in listOf(Command.Pause(true), Command.Stop(1), Command.SeekTo(4.0), Command.Volume(50.0))) {
            assertEquals(Asked.TAKE, asked(command, away = true, sdk = 34))
            assertEquals(Asked.TAKE, asked(command, away = true, sdk = 28))
        }
    }

    @Test
    fun `the screen stays on while something plays or opens`() {
        assertTrue(keepsScreenOn(PlayState.PLAYING, endedMs = 0))
        assertTrue(keepsScreenOn(PlayState.OPENING, endedMs = 0))
        assertFalse(keepsScreenOn(PlayState.PAUSED, endedMs = 0))
        assertFalse(keepsScreenOn(PlayState.IDLE, endedMs = 0))
    }

    // Letting go at once would start the screensaver before the next episode, and that leaves the app.
    @Test
    fun `an end holds the screen until the next episode could have opened`() {
        assertTrue(keepsScreenOn(PlayState.ENDED, endedMs = 0))
        assertTrue(keepsScreenOn(PlayState.ENDED, endedMs = 59_000))
        assertFalse(keepsScreenOn(PlayState.ENDED, endedMs = 60_000))
    }
}
