package dev.streamingapp.tv.idle

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.drawable.GradientDrawable
import android.os.Build
import android.os.SystemClock
import android.provider.Settings
import android.view.Gravity
import android.view.KeyEvent
import android.view.View
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
import dev.streamingapp.tv.HostBridge
import dev.streamingapp.tv.R
import dev.streamingapp.tv.host.HostProcess
import dev.streamingapp.tv.start.FirstStartScreen

/**
 * While nothing plays: that this TV is ready, and how a phone pairs with it
 * (ADR-0056 §3). It dims and drifts when left alone, and holds nothing on: the
 * system's screensaver starts as usual.
 */
@SuppressLint("ViewConstructor")
class IdleScreen(context: Context) : FrameLayout(context), HostProcess.Watcher {
    private val demand = SnapshotDemand()
    private var playing = false

    /** False where the client draws the TV. */
    private var allowed = true
    private var words: IdleWords? = null
    private var content: IdleContent? = null

    /** The TV's own remote has asked to change the mode. */
    private var changing = false
    private var quietSince = SystemClock.elapsedRealtime()

    private val look = Marquee(context)
    private val name = Settings.Global.getString(context.contentResolver, Settings.Global.DEVICE_NAME)
        ?: Build.MODEL

    // The notice alone while there is nothing to pair with.
    private val notice = look.text("", 36f, Marquee.MUTED).apply { gravity = Gravity.CENTER }
    private val title = look.text(name, 56f, Marquee.WHITE, bold = true)
    private val address = look.text("", 44f, Marquee.WHITE, bold = true)
    private val code = look.text("", 112f, Marquee.WHITE, bold = true).apply { letterSpacing = 0.18f }
    private val state = look.text("", 28f, Marquee.MUTED)
    private val qr = QrView(context)
    private val change = look.text(context.getString(R.string.change_mode), 22f, Marquee.FAINT).apply {
        setPadding(0, look.px(56f), 0, 0)
    }
    private val ready = pairing()
    private val firstStart = FirstStartScreen(context, look) { changing(false) }

    private val drift = object : Runnable {
        override fun run() {
            settle()
            postDelayed(this, DRIFT_EVERY_MS)
        }
    }

    init {
        setBackgroundColor(Marquee.CANVAS)
        // It takes the keys, to wake by them, and shows no focus of its own.
        isFocusable = true
        setOnClickListener { changing(true) }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) defaultFocusHighlightEnabled = false
        addView(notice, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT))
        addView(ready, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT))
        addView(firstStart, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT))
        draw()
    }

    fun show(videoOpen: Boolean) {
        playing = videoOpen
        place()
    }

    fun allowed(on: Boolean) {
        allowed = on
        place()
    }

    private fun place() {
        visibility = if (playing || !allowed) View.GONE else View.VISIBLE
        look()
    }

    override fun hostChanged() {
        draw()
        look()
    }

    override fun published() {
        if (demand.published()) ask()
    }

    override fun onVisibilityAggregated(isVisible: Boolean) {
        super.onVisibilityAggregated(isVisible)
        removeCallbacks(drift)
        if (isVisible) {
            // Back from the screensaver, from a video, or from elsewhere.
            changing(false)
            wake()
            postDelayed(drift, DRIFT_EVERY_MS)
            focus()
        }
        look(isVisible)
    }

    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        if (event.action == KeyEvent.ACTION_DOWN) wake()
        if (changing && event.keyCode == KeyEvent.KEYCODE_BACK) {
            if (event.action == KeyEvent.ACTION_UP && !event.isCanceled) changing(false)
            return true
        }
        return super.dispatchKeyEvent(event)
    }

    private fun changing(on: Boolean) {
        changing = on
        draw()
    }

    private fun wake() {
        quietSince = SystemClock.elapsedRealtime()
        settle()
    }

    private fun settle() {
        val rest = rest(SystemClock.elapsedRealtime() - quietSince)
        val reach = look.px(DRIFT_REACH).toFloat()
        // A question waiting for an answer is left as it is.
        val asking = content is IdleContent.ChooseMode
        for (view in listOf(notice, ready)) {
            view.alpha = if (asking) 1f else rest.alpha
            view.translationX = rest.x * reach
            view.translationY = rest.y * reach
        }
    }

    private fun focus() {
        if (content !is IdleContent.ChooseMode) requestFocus()
    }

    private fun look(visible: Boolean = windowVisibility == View.VISIBLE) {
        if (demand.shown(visible && !playing && allowed && HostProcess.up)) ask()
    }

    private fun ask() {
        HostProcess.worker.execute {
            val read = idleWords(HostBridge.snapshot())
            post {
                if (read != null) {
                    words = read
                    draw()
                }
                if (demand.answered()) ask()
            }
        }
    }

    private fun draw() {
        val next = idleContent(HostProcess.failure, HostProcess.up, words, name, changing)
        if (next == content) return
        content = next
        notice.visibility = View.GONE
        ready.visibility = View.GONE
        firstStart.visibility = View.GONE
        when (next) {
            is IdleContent.Starting -> say(context.getString(R.string.starting))
            is IdleContent.Failed -> say(next.why)
            is IdleContent.NotServing -> say(
                listOfNotNull(
                    next.name,
                    context.getString(R.string.not_serving),
                    if (next.changes) context.getString(R.string.change_mode) else null,
                ).joinToString("\n\n"),
            )
            is IdleContent.ChooseMode -> {
                firstStart.visibility = View.VISIBLE
                firstStart.offer(next.offered, next.chosen)
            }
            is IdleContent.Ready -> {
                ready.visibility = View.VISIBLE
                address.text = next.address
                code.text = next.code
                state.setText(if (next.choosing) R.string.choose_on_phone else R.string.ready)
                change.visibility = if (next.changes) View.VISIBLE else View.GONE
                qr.show(next.link)
                qr.contentDescription = context.getString(R.string.qr_code, next.address)
            }
        }
        wake()
        focus()
    }

    private fun say(words: String) {
        notice.visibility = View.VISIBLE
        notice.text = words
    }

    private fun pairing(): View {
        fun line(id: Int, size: Float, colour: Int, gap: Float = 0f, bold: Boolean = false): TextView =
            look.text(context.getString(id), size, colour, bold).apply { setPadding(0, look.px(gap), 0, 0) }

        val told = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            addView(title)
            addView(state)
            addView(line(R.string.scan_or_open, 28f, Marquee.MUTED, gap = 72f))
            addView(address)
            addView(line(R.string.pairing_code, 22f, Marquee.FAINT, gap = 56f, bold = true))
            addView(code)
            addView(change)
        }
        val inside = look.px(12f)
        qr.setPadding(inside, inside, inside, inside)
        qr.background = GradientDrawable().apply {
            setColor(Marquee.WHITE)
            cornerRadius = look.px(20f).toFloat()
        }
        return LinearLayout(context).apply {
            gravity = Gravity.CENTER_VERTICAL
            // Past the 5 % a TV may cut off, with room to drift.
            setPadding(look.px(160f), look.px(100f), look.px(160f), look.px(100f))
            addView(told, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f))
            addView(qr, LinearLayout.LayoutParams(look.px(440f), look.px(440f)))
        }
    }

    private companion object {
        const val DRIFT_EVERY_MS = 1_000L

        /** On the 1920 frame: with the padding, never nearer an edge than 5 %. */
        const val DRIFT_REACH = 40f
    }
}
