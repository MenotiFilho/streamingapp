package dev.streamingapp.tv.client

import android.view.KeyEvent
import dev.streamingapp.tv.controls.Key
import dev.streamingapp.tv.controls.TvAction
import dev.streamingapp.tv.player.PlayState

/**
 * The key the client is given instead of [code], or null to give it [code].
 * The window reads Back as Escape, and a control takes OK as Enter.
 */
fun clientKeyCode(code: Int): Int? = when (code) {
    KeyEvent.KEYCODE_BACK -> KeyEvent.KEYCODE_ESCAPE
    KeyEvent.KEYCODE_DPAD_CENTER -> KeyEvent.KEYCODE_ENTER
    else -> null
}

/** The buttons for playback that the window has no key for (ADR-0056 §4). */
fun mediaAction(key: Key, state: PlayState): TvAction? {
    if (state == PlayState.IDLE) return null
    if (key == Key.STOP) return TvAction.STOP
    if (state == PlayState.ENDED) return null
    return when (key) {
        Key.PLAY -> TvAction.setPaused(false)
        Key.PAUSE -> TvAction.setPaused(true)
        Key.PLAY_PAUSE -> TvAction.setPaused(state != PlayState.PAUSED)
        else -> null
    }
}
