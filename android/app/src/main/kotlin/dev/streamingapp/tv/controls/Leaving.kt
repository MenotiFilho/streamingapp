package dev.streamingapp.tv.controls

import dev.streamingapp.tv.player.PlayState

/*
 * What the TV asks of the Host when the app is left (#565), through the one
 * Action surface so that a paired phone sees it too.
 */

/** A pause, which also has the Host write the position at once; asked of one already paused too. */
fun pausingOnLeave(signal: Signal?): TvAction? = when (signal?.state) {
    PlayState.PLAYING, PlayState.PAUSED, PlayState.OPENING -> TvAction.setPaused(true)
    PlayState.ENDED, PlayState.IDLE, null -> null
}

/**
 * A countdown would play the next episode with nobody there. The Host may still
 * be looking for that episode, with nothing in its Snapshot to say so, and it
 * ignores a cancel with nothing pending: only a question it shows is left alone.
 */
fun cancellingOnLeave(playing: Playing?): TvAction? = TvAction.CANCEL_AUTOPLAY.takeIf {
    when (playing?.autoplay) {
        is Autoplay.Countdown, null -> true
        is Autoplay.StillWatching, is Autoplay.NoStream -> false
    }
}
