package dev.streamingapp.tv.client

import android.view.KeyEvent
import dev.streamingapp.tv.controls.Key
import dev.streamingapp.tv.controls.TvAction
import dev.streamingapp.tv.player.PlayState
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class ClientKeysTest {
    @Test
    fun `Back and OK reach the client as keys it knows`() {
        assertEquals(KeyEvent.KEYCODE_ESCAPE, clientKeyCode(KeyEvent.KEYCODE_BACK))
        assertEquals(KeyEvent.KEYCODE_ENTER, clientKeyCode(KeyEvent.KEYCODE_DPAD_CENTER))
    }

    @Test
    fun `the arrows and the rest are passed as they are`() {
        for (code in listOf(KeyEvent.KEYCODE_DPAD_UP, KeyEvent.KEYCODE_DPAD_LEFT, KeyEvent.KEYCODE_VOLUME_UP)) {
            assertNull(clientKeyCode(code))
        }
    }

    @Test
    fun `Play and Pause on the remote hold and resume what plays`() {
        assertEquals(TvAction.setPaused(true), mediaAction(Key.PLAY_PAUSE, PlayState.PLAYING))
        assertEquals(TvAction.setPaused(false), mediaAction(Key.PLAY_PAUSE, PlayState.PAUSED))
        assertEquals(TvAction.setPaused(true), mediaAction(Key.PLAY_PAUSE, PlayState.OPENING))
        assertEquals(TvAction.setPaused(false), mediaAction(Key.PLAY, PlayState.PAUSED))
        assertEquals(TvAction.setPaused(true), mediaAction(Key.PAUSE, PlayState.PLAYING))
        assertEquals(TvAction.STOP, mediaAction(Key.STOP, PlayState.ENDED))
    }

    @Test
    fun `with nothing open, or ended, there is nothing to hold`() {
        for (key in listOf(Key.PLAY_PAUSE, Key.PLAY, Key.PAUSE, Key.STOP)) {
            assertNull(mediaAction(key, PlayState.IDLE))
        }
        assertNull(mediaAction(Key.PLAY_PAUSE, PlayState.ENDED))
        assertNull(mediaAction(Key.OK, PlayState.PLAYING))
    }
}
