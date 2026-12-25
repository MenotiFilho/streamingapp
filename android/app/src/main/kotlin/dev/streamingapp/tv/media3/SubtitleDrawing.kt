package dev.streamingapp.tv.media3

import android.graphics.Color
import android.text.SpannableStringBuilder
import androidx.annotation.OptIn
import androidx.media3.common.text.Cue
import androidx.media3.common.util.UnstableApi
import androidx.media3.ui.CaptionStyleCompat
import dev.streamingapp.tv.player.CuePlace
import dev.streamingapp.tv.player.placeCue

/**
 * The desktop's look: the Host's colour with a black outline and no box. The
 * colour reaches only text that brings none of its own, so an ASS Track keeps
 * its colour and a bitmap is untouched (ADR-0024).
 */
@OptIn(UnstableApi::class)
internal fun subtitleStyle(color: Int) = CaptionStyleCompat(
    color,
    Color.TRANSPARENT,
    Color.TRANSPARENT,
    CaptionStyleCompat.EDGE_TYPE_OUTLINE,
    Color.BLACK,
    null,
)

@OptIn(UnstableApi::class)
internal fun placed(cue: Cue, lift: Float, scale: Double): Cue {
    val place = placeCue(
        CuePlace(
            line = cue.line.takeIf { it != Cue.DIMEN_UNSET },
            fractional = cue.lineType == Cue.LINE_TYPE_FRACTION,
            anchorEnd = cue.lineAnchor == Cue.ANCHOR_TYPE_END,
            textSize = cue.textSize.takeIf { it != Cue.DIMEN_UNSET },
            bitmap = cue.bitmap != null,
            height = cue.bitmapHeight.takeIf { it != Cue.DIMEN_UNSET },
        ),
        lift,
        scale,
    )
    val to = cue.buildUpon()
    place.line?.let { to.setLine(it, cue.lineType) }
    place.textSize?.let { to.setTextSize(it, cue.textSizeType) }
    return to.build()
}

/**
 * An added file's lines that name no place would be drawn over each other: they
 * are one text, the later above, as the desktop stacks them.
 */
internal fun stacked(cues: List<Cue>): List<Cue> {
    val (loose, placed) = cues.partition { it.line == Cue.DIMEN_UNSET && it.text != null }
    if (loose.size < 2) return cues
    val text = SpannableStringBuilder()
    for (cue in loose.asReversed()) {
        if (text.isNotEmpty()) text.append('\n')
        text.append(cue.text)
    }
    return placed + loose.first().buildUpon().setText(text).build()
}
