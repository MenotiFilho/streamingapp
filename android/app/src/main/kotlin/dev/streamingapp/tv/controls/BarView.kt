package dev.streamingapp.tv.controls

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.drawable.GradientDrawable
import android.view.Gravity
import android.widget.FrameLayout
import android.widget.LinearLayout

/** The Title, the time and what is Buffered, over a scrim at the bottom. */
@SuppressLint("ViewConstructor")
class BarView(context: Context) : LinearLayout(context) {
    private val title = label(context, 24f, bold = true)
    private val subtitle = label(context, 18f, MUTED)
    private val status = label(context, 18f, ACCENT, bold = true, lines = 2)
    private val line = TrackLine(context, head = true)
    private val elapsed = label(context, 16f)
    private val remaining = label(context, 16f, MUTED)
    private val times = FrameLayout(context)

    /** Where the words begin, from the bar's own top: above it is only scrim. */
    val wordsTop: Int get() = paddingTop

    init {
        orientation = VERTICAL
        background = GradientDrawable(
            GradientDrawable.Orientation.TOP_BOTTOM,
            intArrayOf(0x00000000, 0xB3000000.toInt(), 0xE6000000.toInt()),
        )
        setPadding(dp(MARGIN_SIDE), dp(40), dp(MARGIN_SIDE), dp(MARGIN_END))
        addView(title)
        addView(subtitle)
        addView(status)
        addView(line, LayoutParams(LayoutParams.MATCH_PARENT, dp(14)).apply { topMargin = dp(8) })
        times.addView(elapsed)
        times.addView(
            remaining,
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.WRAP_CONTENT,
                FrameLayout.LayoutParams.WRAP_CONTENT,
                Gravity.END,
            ),
        )
        addView(times, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))
    }

    fun show(bar: Bar) {
        title.say(bar.title)
        subtitle.say(bar.subtitle)
        status.say(bar.status)
        val length = bar.duration?.takeIf { it > 0 }
        val position = bar.position
        line.visibility = if (length == null) GONE else VISIBLE
        if (length != null) {
            line.show(((position ?: 0.0) / length).toFloat(), ((bar.bufferedEnd ?: 0.0) / length).toFloat())
        }
        elapsed.say(position?.let(::formatTime))
        remaining.say(if (length != null && position != null) "−${formatTime(maxOf(0.0, length - position))}" else null)
    }
}
