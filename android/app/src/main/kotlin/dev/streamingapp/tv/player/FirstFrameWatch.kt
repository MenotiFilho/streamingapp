package dev.streamingapp.tv.player

/**
 * A decoder that takes the bytes and never draws raises no error: it is found by
 * waiting (#556). One per open.
 */
class FirstFrameWatch {
    private var since: Long? = null
    private var drew = false

    /** True when this open should be called a failure. */
    fun look(nowMs: Long, shouldPlay: Boolean, hasVideo: Boolean, bufferedMs: Long, drawn: Boolean): Boolean {
        drew = drew || drawn
        if (drew || !shouldPlay || !hasVideo || bufferedMs < ENOUGH_MS) {
            since = null
            return false
        }
        val start = since ?: nowMs.also { since = it }
        return nowMs - start >= PATIENCE_MS
    }

    private companion object {
        const val ENOUGH_MS = 3_000L
        const val PATIENCE_MS = 6_000L
    }
}
