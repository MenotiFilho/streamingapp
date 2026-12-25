package dev.streamingapp.tv.player

import kotlin.math.abs
import kotlin.math.roundToInt

/** One mode the display offers. */
data class DisplayMode(val id: Int, val width: Int, val height: Int, val rate: Float)

private val STANDARD = floatArrayOf(
    24000f / 1001, 24f, 25f, 30000f / 1001, 30f, 48f, 50f, 60000f / 1001, 60f, 120f,
)

/** Half of what tells 24 from 23.976. */
private const val EXACT = 0.0005f

/** Takes in that thousandth: a frame repeated now and then, not one in every two or three. */
private const val NEAR = 0.0015f

private const val NOT_STANDARD = 0.005f

/** The standard frame rate [rate] stands for, or 0 where it is none. */
fun standardRate(rate: Float): Float =
    STANDARD.minBy { abs(it - rate) }.takeIf { abs(it - rate) / it < NOT_STANDARD } ?: 0f

/** How well a display's rate shows a video's: 2 a whole multiple, 1 nearly one, 0 neither. */
private fun fit(video: Float, display: Float): Int {
    val times = (display / video).roundToInt()
    if (times < 1) return 0
    val off = abs(display - times * video) / (times * video)
    return if (off < EXACT) 2 else if (off < NEAR) 1 else 0
}

/**
 * The mode to ask the display for, among those of the resolution that is on, or
 * null where none shows [video] better than the one that is on.
 */
fun chooseMode(video: Float, current: DisplayMode, modes: List<DisplayMode>): Int? {
    if (video <= 0f) return null
    val best = modes
        .filter { it.width == current.width && it.height == current.height }
        .maxWithOrNull(compareBy<DisplayMode> { fit(video, it.rate) }.thenByDescending { it.rate })
        ?: return null
    return best.id.takeIf { fit(video, best.rate) > fit(video, current.rate) }
}

/** Matroska's times are whole milliseconds: over this long they err by 0.02 %. */
private const val SPAN_US = 5_000_000L

/**
 * The frame rate read from the frames' own times, for a container that names
 * none. A jump or a gap starts the measuring again.
 */
class FrameRateMeter {
    private var first = 0L
    private var last = 0L
    private var step = 0L
    private var count = 0

    /** Null until enough was seen; then the standard rate, or 0 where it is none. */
    fun frame(timeUs: Long): Float? {
        val delta = timeUs - last
        if (count > 0 && (delta <= 0 || step > 0 && (delta > step * 3 / 2 || delta < step * 2 / 3))) count = 0
        if (count == 0) {
            first = timeUs
            step = 0
        } else if (step == 0L) {
            step = delta
        }
        last = timeUs
        count++
        val span = timeUs - first
        return if (span < SPAN_US) null else standardRate((count - 1) * 1_000_000f / span)
    }
}
