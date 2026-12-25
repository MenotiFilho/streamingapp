package dev.streamingapp.tv.idle

import android.content.Context
import android.graphics.Typeface
import android.util.TypedValue
import android.widget.TextView
import kotlin.math.min
import kotlin.math.roundToInt

/**
 * `docs/design-system.md`'s palette, and its sizes on the 1920×1080 frame
 * scaled to this screen. The type is the system's: Android reads no woff2.
 */
class Marquee(private val context: Context) {
    private val unit = context.resources.displayMetrics.let {
        min(it.widthPixels / 1920f, it.heightPixels / 1080f)
    }

    fun px(frame: Float): Int = (frame * unit).roundToInt()

    fun text(words: String, size: Float, colour: Int, bold: Boolean = false) = TextView(context).apply {
        text = words
        setTextSize(TypedValue.COMPLEX_UNIT_PX, size * unit)
        setTextColor(colour)
        typeface = Typeface.create("sans-serif", if (bold) Typeface.BOLD else Typeface.NORMAL)
    }

    companion object {
        const val CANVAS = 0xff0a0b0f.toInt()
        const val WHITE = 0xffffffff.toInt()
        const val MUTED = 0xb8ffffff.toInt()
        const val FAINT = 0x80ffffff.toInt()
        const val GLASS = 0x24ffffff
        const val ACCENT = 0xffc4a7e7.toInt()
    }
}
