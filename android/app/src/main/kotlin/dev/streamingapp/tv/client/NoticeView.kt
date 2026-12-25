package dev.streamingapp.tv.client

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.drawable.GradientDrawable
import android.os.Build
import android.view.Gravity
import android.view.View
import android.widget.LinearLayout
import dev.streamingapp.tv.R
import dev.streamingapp.tv.idle.Marquee

/** Why Full mode's client is not there, and what can be done from the sofa. */
@SuppressLint("ViewConstructor")
class NoticeView(
    context: Context,
    private val look: Marquee,
    again: () -> Unit,
    receiver: () -> Unit,
) : LinearLayout(context) {
    private val words = look.text("", 32f, Marquee.WHITE).apply { gravity = Gravity.CENTER }
    private val again = button(R.string.try_again, again)
    private val receiver = button(R.string.use_receiver_mode, receiver)

    init {
        orientation = VERTICAL
        gravity = Gravity.CENTER
        setBackgroundColor(Marquee.CANVAS)
        setPadding(look.px(320f), 0, look.px(320f), 0)
        addView(words)
        val choices = LinearLayout(context).apply {
            gravity = Gravity.CENTER
            setPadding(0, look.px(56f), 0, 0)
        }
        for (button in listOf(this.again, this.receiver)) {
            choices.addView(
                button,
                LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT).apply {
                    marginStart = look.px(20f)
                    marginEnd = look.px(20f)
                },
            )
        }
        addView(choices)
    }

    fun say(stage: Stage) {
        words.setText(
            when (stage) {
                Stage.TOO_OLD -> R.string.webview_too_old
                Stage.NO_WEBVIEW -> R.string.webview_missing
                else -> R.string.client_died
            },
        )
        again.visibility = if (stage == Stage.DIED) View.VISIBLE else View.GONE
        receiver.requestFocus()
    }

    private fun button(label: Int, press: () -> Unit): View =
        look.text(context.getString(label), 30f, Marquee.WHITE, bold = true).apply {
            setPadding(look.px(48f), look.px(24f), look.px(48f), look.px(24f))
            isFocusable = true
            isFocusableInTouchMode = true
            isClickable = true
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) defaultFocusHighlightEnabled = false
            // White with ink is focus, as on the first start.
            fun paint(focused: Boolean) {
                background = GradientDrawable().apply {
                    setColor(if (focused) Marquee.WHITE else Marquee.GLASS)
                    cornerRadius = look.px(20f).toFloat()
                }
                setTextColor(if (focused) Marquee.CANVAS else Marquee.WHITE)
            }
            paint(false)
            setOnFocusChangeListener { _, focused -> paint(focused) }
            setOnClickListener { press() }
        }
}
