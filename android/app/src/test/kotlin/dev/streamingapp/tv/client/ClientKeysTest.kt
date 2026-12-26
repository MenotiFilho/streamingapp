package dev.streamingapp.tv.client

import android.view.KeyEvent
import dev.streamingapp.tv.controls.Key
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ClientKeysTest {
    @Test
    fun `Back reaches the client as a key it knows`() {
        assertEquals(KeyEvent.KEYCODE_ESCAPE, clientKeyCode(KeyEvent.KEYCODE_BACK))
    }

    @Test
    fun `the arrows and the rest are passed as they are`() {
        for (code in listOf(KeyEvent.KEYCODE_DPAD_UP, KeyEvent.KEYCODE_DPAD_LEFT, KeyEvent.KEYCODE_VOLUME_UP)) {
            assertNull(clientKeyCode(code))
        }
    }

    @Test
    fun `OK pressed and let go is OK, told on the way up`() {
        val ok = OkPress()
        assertNull(ok.down(repeat = 0, heldMs = 0, onField = false))
        assertNull(ok.down(repeat = 1, heldMs = 100, onField = false))
        assertEquals(Press.OK, ok.up(canceled = false))
    }

    @Test
    fun `OK held asks for the menu, once, and is no OK after`() {
        val ok = OkPress()
        ok.down(repeat = 0, heldMs = 0, onField = false)
        assertEquals(Press.MENU, ok.down(repeat = 8, heldMs = 500, onField = false))
        assertNull(ok.down(repeat = 9, heldMs = 550, onField = false))
        assertNull(ok.up(canceled = false))
    }

    @Test
    fun `OK on a text field brings the keyboard`() {
        val ok = OkPress()
        assertEquals(Press.KEYBOARD, ok.down(repeat = 0, heldMs = 0, onField = true))
        assertNull(ok.down(repeat = 8, heldMs = 500, onField = true))
        assertNull(ok.up(canceled = false))
    }

    @Test
    fun `a release with no press here, or a canceled one, does nothing`() {
        assertNull(OkPress().up(canceled = false))
        val ok = OkPress()
        ok.down(repeat = 0, heldMs = 0, onField = false)
        assertNull(ok.up(canceled = true))
    }

    @Test
    fun `the buttons for playback are not the page's`() {
        for (key in listOf(
            Key.PLAY_PAUSE, Key.PLAY, Key.PAUSE, Key.STOP,
            Key.REWIND, Key.FAST_FORWARD, Key.NEXT, Key.PREVIOUS,
        )) {
            assertTrue(isMediaKey(key))
        }
        for (key in listOf(Key.OK, Key.BACK, Key.LEFT, Key.UP, null)) {
            assertFalse(isMediaKey(key))
        }
    }

    @Test
    fun `without the client the Snapshot is only read for the mode, seldom while a video plays`() {
        assertEquals(250L, followEveryMs(client = true, playing = true))
        assertEquals(1_000L, followEveryMs(client = false, playing = false))
        assertEquals(5_000L, followEveryMs(client = false, playing = true))
    }

    @Test
    fun `memory is given back when Android runs low or the screen is gone`() {
        // ComponentCallbacks2: running moderate, running low, UI hidden.
        assertFalse(givesMemoryBack(5))
        assertTrue(givesMemoryBack(10))
        assertTrue(givesMemoryBack(20))
    }
}
