package dev.streamingapp.tv.client

import android.view.KeyEvent
import dev.streamingapp.tv.controls.Key

/**
 * The key the client is given instead of [code], or null to give it [code].
 * The window reads Back as Escape.
 */
fun clientKeyCode(code: Int): Int? = when (code) {
    KeyEvent.KEYCODE_BACK -> KeyEvent.KEYCODE_ESCAPE
    else -> null
}

/** What OK, held or not, asks of the client. */
enum class Press { OK, MENU, KEYBOARD }

/** Android's own length of a long press. */
private const val HELD_MS = 500L

/**
 * A remote has no Menu key to count on, so OK held opens a card's menu, as
 * elsewhere on Android: OK itself is known only once it is let go. On a text
 * field it is the keyboard at once.
 */
class OkPress {
    private var armed = false

    fun down(repeat: Int, heldMs: Long, onField: Boolean): Press? {
        if (repeat == 0) {
            armed = !onField
            return if (onField) Press.KEYBOARD else null
        }
        if (!armed || heldMs < HELD_MS) return null
        armed = false
        return Press.MENU
    }

    fun up(canceled: Boolean): Press? {
        val press = if (armed && !canceled) Press.OK else null
        armed = false
        return press
    }
}

/** The buttons for playback, which the window has no key for (ADR-0056 §4). */
fun isMediaKey(key: Key?): Boolean = when (key) {
    Key.PLAY_PAUSE, Key.PLAY, Key.PAUSE, Key.STOP, Key.REWIND, Key.FAST_FORWARD, Key.NEXT, Key.PREVIOUS -> true
    else -> false
}

/**
 * How long after one Snapshot the next is read. Without the client only a
 * change of mode is looked for, and while a video plays that can wait.
 */
fun followEveryMs(client: Boolean, playing: Boolean): Long = when {
    client -> 250L
    playing -> 5_000L
    else -> 1_000L
}

/** `ComponentCallbacks2.TRIM_MEMORY_RUNNING_LOW`, and every level past it. */
fun givesMemoryBack(level: Int): Boolean = level >= 10
