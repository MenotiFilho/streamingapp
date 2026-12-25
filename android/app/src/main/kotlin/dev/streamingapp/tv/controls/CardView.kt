package dev.streamingapp.tv.controls

import android.annotation.SuppressLint
import android.content.Context
import android.widget.LinearLayout
import android.widget.TextView

/** A question and its answers: leaving, Up next, Still watching?. */
@SuppressLint("ViewConstructor")
class CardView(context: Context) : LinearLayout(context) {
    private val overline = label(context, 14f, MUTED, bold = true)
    private val title = label(context, 22f, bold = true, lines = 2)
    private val detail = label(context, 16f, MUTED, lines = 2)
    private val answers = LinearLayout(context)
    private val buttons = mutableListOf<TextView>()
    private val left = TrackLine(context, head = false)

    init {
        orientation = VERTICAL
        background = rounded(SURFACE, dp(14))
        setPadding(dp(20), dp(18), dp(20), dp(18))
        addView(overline)
        addView(title)
        addView(detail)
        addView(answers, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply { topMargin = dp(14) })
        addView(left, LayoutParams(LayoutParams.MATCH_PARENT, dp(3)).apply { topMargin = dp(14) })
    }

    fun show(card: Card) {
        overline.say(card.overline)
        title.say(card.title)
        detail.say(card.detail)
        while (buttons.size < card.choices.size) {
            val button = label(context, 16f, bold = true)
            button.setPadding(dp(18), dp(9), dp(18), dp(9))
            answers.addView(
                button,
                LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT).apply { marginEnd = dp(10) },
            )
            buttons += button
        }
        buttons.forEachIndexed { index, button ->
            button.say(card.choices.getOrNull(index))
            val focused = index == card.focused
            button.setTextColor(if (focused) INK else WHITE)
            button.background = rounded(if (focused) WHITE else GLASS, dp(24))
        }
        left.visibility = if (card.left == null) GONE else VISIBLE
        card.left?.let { left.show(it) }
    }
}
