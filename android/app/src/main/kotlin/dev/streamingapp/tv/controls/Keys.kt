package dev.streamingapp.tv.controls

import android.view.KeyEvent

/** What a button of the physical remote means. */
enum class Key { OK, PLAY_PAUSE, PLAY, PAUSE, STOP, REWIND, FAST_FORWARD, NEXT, PREVIOUS, LEFT, RIGHT, UP, DOWN, BACK }

/** Null for a button that is Android's: volume, home and the rest. */
fun keyOf(code: Int): Key? = when (code) {
    KeyEvent.KEYCODE_DPAD_CENTER, KeyEvent.KEYCODE_ENTER, KeyEvent.KEYCODE_NUMPAD_ENTER -> Key.OK
    KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE -> Key.PLAY_PAUSE
    KeyEvent.KEYCODE_MEDIA_PLAY -> Key.PLAY
    KeyEvent.KEYCODE_MEDIA_PAUSE -> Key.PAUSE
    KeyEvent.KEYCODE_MEDIA_STOP -> Key.STOP
    KeyEvent.KEYCODE_MEDIA_REWIND -> Key.REWIND
    KeyEvent.KEYCODE_MEDIA_FAST_FORWARD -> Key.FAST_FORWARD
    KeyEvent.KEYCODE_MEDIA_NEXT -> Key.NEXT
    KeyEvent.KEYCODE_MEDIA_PREVIOUS -> Key.PREVIOUS
    KeyEvent.KEYCODE_DPAD_LEFT -> Key.LEFT
    KeyEvent.KEYCODE_DPAD_RIGHT -> Key.RIGHT
    KeyEvent.KEYCODE_DPAD_UP -> Key.UP
    KeyEvent.KEYCODE_DPAD_DOWN -> Key.DOWN
    KeyEvent.KEYCODE_BACK -> Key.BACK
    else -> null
}
