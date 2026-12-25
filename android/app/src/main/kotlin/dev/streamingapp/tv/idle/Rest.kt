package dev.streamingapp.tv.idle

import kotlin.math.abs

/** How the idle screen stands: its opacity, and where it drifted, -1 to 1 each way. */
data class Rest(val alpha: Float, val x: Float, val y: Float)

private const val DIM_AFTER_MS = 60_000L
private const val DIMMED = 0.4f

// Out of step with each other, so the drift does not trace one line again and again.
private const val ACROSS_MS = 240_000L
private const val DOWN_MS = 170_000L

/** What [quietMillis] without a key or a change does, against burn-in. */
fun rest(quietMillis: Long): Rest {
    if (quietMillis < DIM_AFTER_MS) return Rest(1f, 0f, 0f)
    val drifting = quietMillis - DIM_AFTER_MS
    return Rest(DIMMED, swing(drifting, ACROSS_MS), swing(drifting, DOWN_MS))
}

/** 0, up to 1, down to -1 and back, at one speed. */
private fun swing(at: Long, period: Long): Float {
    val turn = (at % period).toFloat() / period
    return 1f - 4f * abs((turn + 0.25f) % 1f - 0.5f)
}
