package dev.streamingapp.tv.player

/** What becomes of a command while the app's screen is or is not shown (ADR-0056, #565). */
enum class Asked { TAKE, WAKE, REFUSE }

/** From Android 10 an app in the background may not open its screen. */
fun opensItself(sdk: Int) = sdk < 29

/** Only what would make sound asks for the screen. */
fun asked(command: Command, away: Boolean, sdk: Int): Asked {
    val sounds = command is Command.Open || command is Command.Pause && !command.on
    return when {
        !away || !sounds -> Asked.TAKE
        opensItself(sdk) -> Asked.WAKE
        else -> Asked.REFUSE
    }
}

/** Longer than Autoplay's countdown and the finding of the next episode's Stream. */
private const val ENDED_HOLD_MS = 60_000L

/**
 * Whether the screensaver is held off. An end still holds it for a while: let go
 * at once, it would start before the next episode, and that is leaving the app.
 */
fun keepsScreenOn(state: PlayState, endedMs: Long): Boolean = when (state) {
    PlayState.OPENING, PlayState.PLAYING -> true
    PlayState.ENDED -> endedMs < ENDED_HOLD_MS
    PlayState.PAUSED, PlayState.IDLE -> false
}
