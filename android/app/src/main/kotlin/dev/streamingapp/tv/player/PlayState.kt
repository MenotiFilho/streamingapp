package dev.streamingapp.tv.player

enum class PlayState { IDLE, OPENING, PLAYING, PAUSED, ENDED }

/** The state of an open: idle once it failed, opening until it has been ready once. */
fun playState(failed: Boolean, ended: Boolean, loaded: Boolean, playWhenReady: Boolean): PlayState = when {
    failed -> PlayState.IDLE
    ended -> PlayState.ENDED
    !loaded -> PlayState.OPENING
    playWhenReady -> PlayState.PLAYING
    else -> PlayState.PAUSED
}

/** Where a seek lands: a live Stream has no [duration]. */
fun landing(seconds: Double, duration: Double?): Double =
    seconds.coerceIn(0.0, duration ?: Double.MAX_VALUE)
