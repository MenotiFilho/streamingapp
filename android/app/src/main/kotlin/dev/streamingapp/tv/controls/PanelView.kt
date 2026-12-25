package dev.streamingapp.tv.controls

import android.annotation.SuppressLint
import android.content.Context
import android.view.Gravity
import android.widget.LinearLayout

/** The Tracks: audio beside subtitles. */
@SuppressLint("ViewConstructor", "SetTextI18n")
class PanelView(context: Context) : LinearLayout(context) {
    private val audio = ColumnView(context)
    private val subtitles = ColumnView(context)

    init {
        orientation = HORIZONTAL
        background = rounded(SURFACE, dp(14))
        setPadding(dp(12), dp(16), dp(12), dp(12))
        addView(audio, LayoutParams(0, LayoutParams.MATCH_PARENT, 1f))
        addView(subtitles, LayoutParams(0, LayoutParams.MATCH_PARENT, 1f).apply { marginStart = dp(12) })
    }

    fun show(panel: Panel) {
        audio.show(panel.audio)
        subtitles.show(panel.subtitles)
    }

    private class ColumnView(context: Context) : LinearLayout(context) {
        private val heading = label(context, 14f, MUTED, bold = true)
        private val above = more("▲")
        private val rows = mutableListOf<RowView>()
        private val below = more("▼")
        private val none = label(context, 16f, FAINT)

        init {
            orientation = VERTICAL
            heading.setPadding(dp(12), 0, 0, dp(4))
            addView(heading)
            addView(above)
            addView(below)
            none.setPadding(dp(12), 0, 0, 0)
            none.text = "None"
            addView(none)
        }

        private fun more(mark: String) = label(context, 10f, FAINT).apply {
            text = mark
            gravity = Gravity.CENTER
        }

        fun show(column: Column) {
            heading.say(column.heading.uppercase())
            above.visibility = if (column.above) VISIBLE else INVISIBLE
            below.visibility = if (column.below) VISIBLE else GONE
            none.visibility = if (column.rows.isEmpty()) VISIBLE else GONE
            // Made once each, and filled again.
            while (rows.size < column.rows.size) {
                val row = RowView(context)
                addView(row, indexOfChild(below), LayoutParams(LayoutParams.MATCH_PARENT, dp(46)))
                rows += row
            }
            rows.forEachIndexed { index, view ->
                val row = column.rows.getOrNull(index)
                view.visibility = if (row == null) GONE else VISIBLE
                row?.let(view::show)
            }
        }
    }

    private class RowView(context: Context) : LinearLayout(context) {
        private val mark = label(context, 16f, ACCENT, bold = true)
        private val title = label(context, 16f, bold = true)
        private val detail = label(context, 12f, MUTED)
        private var shown: Row? = null

        init {
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dp(8), 0, dp(8), 0)
            addView(mark, LayoutParams(dp(22), LayoutParams.WRAP_CONTENT))
            val words = LinearLayout(context).apply { orientation = VERTICAL }
            words.addView(title)
            words.addView(detail)
            addView(words, LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f))
        }

        fun show(row: Row) {
            if (row == shown) return
            shown = row
            background = if (row.focused) rounded(WHITE, dp(10)) else null
            mark.text = if (row.chosen) "✓" else ""
            mark.setTextColor(if (row.focused) INK else ACCENT)
            title.text = row.name.title
            title.setTextColor(if (row.focused) INK else WHITE)
            detail.say(row.name.detail)
            detail.setTextColor(if (row.focused) INK else MUTED)
        }
    }
}
