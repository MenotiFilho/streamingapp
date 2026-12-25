package dev.streamingapp.tv.controls

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.text.TextUtils
import android.view.View
import android.widget.TextView

// The design system's palette (§2), at sizes read from across a room.
const val INK = 0xFF0A0B0F.toInt()
const val SURFACE = 0xEB14161D.toInt()
const val WHITE = Color.WHITE
const val MUTED = 0xB8FFFFFF.toInt()
const val FAINT = 0x80FFFFFF.toInt()
const val GLASS = 0x24FFFFFF
const val ACCENT = 0xFFC4A7E7.toInt()
const val DANGER = 0xFFFF5C66.toInt()

/** The overscan margins of a 960×540 dp screen: 5 % of each side. */
const val MARGIN_SIDE = 48
const val MARGIN_END = 27

private const val FADE_MS = 150L

fun View.dp(value: Int): Int = (value * resources.displayMetrics.density).toInt()

fun label(context: Context, size: Float, color: Int = WHITE, bold: Boolean = false, lines: Int = 1) =
    TextView(context).apply {
        textSize = size
        setTextColor(color)
        typeface = Typeface.create(Typeface.SANS_SERIF, if (bold) Typeface.BOLD else Typeface.NORMAL)
        maxLines = lines
        ellipsize = TextUtils.TruncateAt.END
    }

fun rounded(color: Int, radius: Int) = GradientDrawable().apply {
    setColor(color)
    cornerRadius = radius.toFloat()
}

/** Words, or nothing and no room for them. */
fun TextView.say(words: String?) {
    visibility = if (words.isNullOrEmpty()) View.GONE else View.VISIBLE
    if (words != null && text.toString() != words) text = words
}

/** Comes and goes by opacity alone. */
fun View.fade(shown: Boolean) {
    val going = tag == false
    if (shown == (visibility == View.VISIBLE && !going)) return
    tag = shown
    animate().cancel()
    if (shown) {
        if (visibility != View.VISIBLE) alpha = 0f
        visibility = View.VISIBLE
        animate().alpha(1f).setDuration(FADE_MS).withEndAction(null)
    } else {
        animate().alpha(0f).setDuration(FADE_MS).withEndAction { visibility = View.GONE }
    }
}

/** A line with what is read ahead and what is played of it. */
@SuppressLint("ViewConstructor")
class TrackLine(context: Context, private val head: Boolean) : View(context) {
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG)
    private var played = 0f
    private var buffered = 0f

    fun show(played: Float, buffered: Float = 0f) {
        if (played == this.played && buffered == this.buffered) return
        this.played = played
        this.buffered = buffered
        invalidate()
    }

    override fun onDraw(canvas: Canvas) {
        val radius = if (head) height / 2f else 0f
        val half = if (head) height / 6f else height / 2f
        val middle = height / 2f
        val from = radius
        val length = width - radius * 2
        fun line(to: Float, color: Int) {
            paint.color = color
            val end = from + length * to.coerceIn(0f, 1f)
            canvas.drawRoundRect(from, middle - half, end, middle + half, half, half, paint)
        }
        line(1f, 0x47FFFFFF)
        line(buffered, 0x73FFFFFF)
        line(played, ACCENT)
        if (head) {
            paint.color = WHITE
            canvas.drawCircle(from + length * played.coerceIn(0f, 1f), middle, radius, paint)
        }
    }
}
