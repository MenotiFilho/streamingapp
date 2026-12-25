package dev.streamingapp.tv.controls

// The window's rule (`src/core/seek.ts`).

/** How long a direction is held before it repeats, and how often then. */
const val REPEAT_AFTER_MS = 400L
const val REPEAT_EVERY_MS = 160L

/** Short of the end: a seek onto it ends the Stream, which starts Autoplay. */
private const val HELD_END_MARGIN = 30.0

/** Seconds the [repeats]-th repeat of a hold moves; the press itself is 0. */
fun heldSeekStep(repeats: Int): Double = when {
    repeats >= 38 -> 300.0
    repeats >= 16 -> 60.0
    repeats >= 7 -> 30.0
    else -> 10.0
}

/** Where that repeat lands, going back (-1) or forward (1) from [from]. */
fun heldSeekTarget(from: Double, direction: Int, repeats: Int, duration: Double): Double {
    val wanted = from + direction * heldSeekStep(repeats)
    if (direction < 0) return maxOf(0.0, wanted)
    val end = if (repeats == 0) duration else maxOf(from, duration - HELD_END_MARGIN)
    return minOf(end, wanted)
}
