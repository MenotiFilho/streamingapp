package dev.streamingapp.tv.player

/** How subtitles are drawn: the Host's colour and size, and what covers the picture. */
data class Look(val color: Int = WHITE, val scale: Double = 1.0, val covered: Double = 0.0)

private const val WHITE = -1

/** `#RRGGBB` as an opaque Android colour. */
fun subtitleColor(spelled: String): Int? {
    if (spelled.length != 7 || spelled[0] != '#') return null
    val rgb = spelled.substring(1).toIntOrNull(16) ?: return null
    return rgb or (0xff shl 24)
}

/**
 * mpv's defaults, which the desktop keeps: a font of 38 on a screen 720 tall.
 * libass measures a line and Android an em, smaller by about the last factor.
 */
fun textPixels(screenHeight: Int, scale: Double): Float =
    (screenHeight * 38.0 / 720 / 1.17 * scale).toFloat()

/** mpv's `sub-margin-y`, as a share of the picture's height. */
const val BOTTOM_MARGIN = 34f / 720

/**
 * How much of the subtitles' own frame to move up by: [covered] is a share of
 * the screen's bottom, and a letterboxed frame ends above it.
 */
fun liftInFrame(covered: Double, screenHeight: Int, frameTop: Int, frameHeight: Int): Float {
    if (frameHeight <= 0 || covered <= 0) return 0f
    val below = screenHeight - frameTop - frameHeight
    return ((covered * screenHeight - below) / frameHeight).coerceIn(0.0, 1.0).toFloat()
}

/** Where a cue says it goes. A null [line] is left to the view. */
data class CuePlace(
    val line: Float? = null,
    /** [line] is a share of the frame and not a row's number. */
    val fractional: Boolean = false,
    /** [line] is where the cue's bottom goes. */
    val anchorEnd: Boolean = false,
    val textSize: Float? = null,
    val bitmap: Boolean = false,
    /** A bitmap's, as a share of the frame. */
    val height: Float? = null,
)

/**
 * As the desktop does with `sub-pos` and `sub-scale` (ADR-0024): lines at the
 * bottom go up by [lift] and lines placed elsewhere stay; a text's own size is
 * scaled, a bitmap's is not.
 */
fun placeCue(cue: CuePlace, lift: Float, scale: Double): CuePlace {
    val size = if (cue.bitmap) cue.textSize else cue.textSize?.let { (it * scale).toFloat() }
    val line = cue.line
    val moved = when {
        line == null || !cue.fractional || lift <= 0 -> line
        cue.bitmap -> {
            val height = cue.height
            when {
                line < 0.5f -> line
                height == null -> line - lift
                else -> minOf(line, maxOf(0f, 1 - lift - height))
            }
        }
        cue.anchorEnd && line >= LOW -> line - lift
        else -> line
    }
    return cue.copy(line = moved, textSize = size)
}

/** Below this a bottom-anchored line is at its default place, not a sign's. */
private const val LOW = 0.75f
