package dev.streamingapp.tv.controls

import android.view.KeyEvent
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class KeysTest {
    @Test
    fun `the remote's buttons, and the media keys, each mean themselves`() {
        val meant = mapOf(
            KeyEvent.KEYCODE_DPAD_CENTER to Key.OK,
            KeyEvent.KEYCODE_ENTER to Key.OK,
            KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE to Key.PLAY_PAUSE,
            KeyEvent.KEYCODE_MEDIA_PLAY to Key.PLAY,
            KeyEvent.KEYCODE_MEDIA_PAUSE to Key.PAUSE,
            KeyEvent.KEYCODE_MEDIA_STOP to Key.STOP,
            KeyEvent.KEYCODE_MEDIA_REWIND to Key.REWIND,
            KeyEvent.KEYCODE_MEDIA_FAST_FORWARD to Key.FAST_FORWARD,
            KeyEvent.KEYCODE_MEDIA_NEXT to Key.NEXT,
            KeyEvent.KEYCODE_MEDIA_PREVIOUS to Key.PREVIOUS,
            KeyEvent.KEYCODE_DPAD_LEFT to Key.LEFT,
            KeyEvent.KEYCODE_DPAD_RIGHT to Key.RIGHT,
            KeyEvent.KEYCODE_DPAD_UP to Key.UP,
            KeyEvent.KEYCODE_DPAD_DOWN to Key.DOWN,
            KeyEvent.KEYCODE_BACK to Key.BACK,
        )
        meant.forEach { (code, key) -> assertEquals(key, keyOf(code)) }
    }

    @Test
    fun `the volume and the rest are Android's`() {
        assertNull(keyOf(KeyEvent.KEYCODE_VOLUME_UP))
        assertNull(keyOf(KeyEvent.KEYCODE_MENU))
    }
}
