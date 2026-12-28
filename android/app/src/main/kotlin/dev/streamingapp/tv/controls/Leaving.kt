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
 * A countdown would play the next episode with nobody there. While the Host still
 * looks for that episode its Snapshot asks nothing, and only the Player's [signal]
 * says the Stream has ended.
 */
fun cancellingOnLeave(signal: Signal?, playing: Playing?): TvAction? = TvAction.CANCEL_AUTOPLAY.takeIf {
    when (playing?.autoplay) {
        is Autoplay.Countdown -> true
        null -> signal?.state == PlayState.ENDED
        is Autoplay.StillWatching, is Autoplay.NoStream -> false
    }
}
