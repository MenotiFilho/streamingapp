package dev.streamingapp.tv.start

import android.annotation.SuppressLint
import android.app.ActivityManager
import android.content.Context
import android.graphics.drawable.GradientDrawable
import android.os.Build
import android.view.Gravity
import android.view.View
import android.widget.LinearLayout
import dev.streamingapp.tv.HostBridge
import dev.streamingapp.tv.R
import dev.streamingapp.tv.host.HostProcess
import dev.streamingapp.tv.idle.Marquee

/** Which mode this TV is used in, asked once (ADR-0056 §2). */
@SuppressLint("ViewConstructor")
class FirstStartScreen(context: Context, private val look: Marquee) : LinearLayout(context) {
    private val choices = LinearLayout(context)
    private var offered = emptyList<String>()

    init {
        orientation = VERTICAL
        gravity = Gravity.CENTER
        addView(
            look.text(context.getString(R.string.mode_question), 44f, Marquee.WHITE, bold = true)
                .apply { gravity = Gravity.CENTER },
        )
        choices.gravity = Gravity.CENTER
        choices.setPadding(0, look.px(56f), 0, 0)
        addView(choices)
    }

    /** Draws the offered modes, the suggested one focused. Once for a set of them. */
    fun offer(modes: List<String>) {
        // Redrawn only for another set, so that focus is not moved under a thumb.
        if (modes == offered) return
        offered = modes
        val memory = ActivityManager.MemoryInfo().also {
            context.getSystemService(ActivityManager::class.java).getMemoryInfo(it)
        }.totalMem
        val suggested = suggestedMode(memory, modes)
        choices.removeAllViews()
        for (mode in modes) {
            val button = button(mode, mode == suggested)
            choices.addView(
                button,
                LayoutParams(look.px(640f), LayoutParams.MATCH_PARENT).apply {
                    marginStart = look.px(20f)
                    marginEnd = look.px(20f)
                },
            )
            if (mode == suggested) button.post { button.requestFocus() }
        }
    }

    private fun button(mode: String, suggested: Boolean): View {
        val full = mode == FULL
        val name = look.text("", 36f, Marquee.WHITE, bold = true).apply {
            setText(if (full) R.string.full_mode else R.string.receiver_mode)
        }
        val what = look.text("", 22f, Marquee.MUTED).apply {
            setText(if (full) R.string.full_mode_what else R.string.receiver_mode_what)
        }
        val mark = look.text("", 18f, Marquee.FAINT, bold = true).apply {
            if (suggested) setText(R.string.suggested)
        }
        return LinearLayout(context).apply {
            orientation = VERTICAL
            val inside = look.px(32f)
            setPadding(inside, inside, inside, inside)
            isFocusable = true
            isClickable = true
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) defaultFocusHighlightEnabled = false
            listOf(name, what, mark).forEach(::addView)
            // White with ink is focus; lavender, the one expected to be pressed.
            fun paint(focused: Boolean) {
                val fill = when {
                    focused -> Marquee.WHITE
                    suggested -> Marquee.ACCENT
                    else -> Marquee.GLASS
                }
                val ink = focused || suggested
                background = GradientDrawable().apply {
                    setColor(fill)
                    cornerRadius = look.px(24f).toFloat()
                }
                name.setTextColor(if (ink) Marquee.CANVAS else Marquee.WHITE)
                what.setTextColor(if (ink) Marquee.CANVAS else Marquee.MUTED)
                mark.setTextColor(if (ink) Marquee.CANVAS else Marquee.FAINT)
            }
            paint(false)
            setOnFocusChangeListener { _, focused -> paint(focused) }
            setOnClickListener { choose(mode) }
        }
    }

    // Taken, the Host publishes and this screen goes; refused, it stays.
    private fun choose(mode: String) {
        HostProcess.worker.execute { HostBridge.dispatch(setModeEnvelope(mode)) }
    }
}
