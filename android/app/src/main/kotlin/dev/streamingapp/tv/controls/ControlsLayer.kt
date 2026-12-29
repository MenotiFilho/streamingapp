package dev.streamingapp.tv.controls

import android.annotation.SuppressLint
import android.content.Context
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.view.Gravity
import android.view.KeyEvent
import android.view.View
import android.widget.FrameLayout
import android.widget.LinearLayout
import dev.streamingapp.tv.HostBridge
import dev.streamingapp.tv.host.HostProcess
import dev.streamingapp.tv.idle.SnapshotDemand

/**
 * Everything the physical remote acts on, over the video: keys in, Actions to
 * the Host, and the views of what [Controls] says stands on screen. Nothing here
 * takes Android's focus.
 */
@SuppressLint("ViewConstructor", "SetTextI18n")
class ControlsLayer(context: Context) : FrameLayout(context), HostProcess.Watcher {
    private var controls = Controls(::send)
    private val outbox = Outbox()
    private val demand = SnapshotDemand()
    private val main = Handler(Looper.getMainLooper())

    private val bar = BarView(context)
    private val panel = PanelView(context)
    private val card = CardView(context)
    private val failure = LinearLayout(context)
    private val failureWords = label(context, 20f, lines = 6)

    private var shown = Screen()
    private var watching = false
    private var open = 0L

    /** What the Host was last told the bar covers, and of which open. */
    private var covered = 0.0 to 0L

    private var ticking = false
    private val tick = Runnable {
        ticking = false
        controls.tick(now())
        render()
    }

    init {
        add(bar, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT, Gravity.BOTTOM))
        add(
            panel,
            LayoutParams(dp(520), LayoutParams.MATCH_PARENT, Gravity.END).apply {
                setMargins(0, dp(MARGIN_END), dp(MARGIN_SIDE), dp(MARGIN_END))
            },
        )
        add(card, LayoutParams(dp(380), LayoutParams.WRAP_CONTENT))
        failure.orientation = LinearLayout.VERTICAL
        failure.gravity = Gravity.CENTER
        failure.setBackgroundColor(0xF2000000.toInt())
        failure.setPadding(dp(MARGIN_SIDE * 2), dp(MARGIN_END), dp(MARGIN_SIDE * 2), dp(MARGIN_END))
        failure.addView(label(context, 24f, DANGER, bold = true).apply { text = "Playback failed" })
        failureWords.gravity = Gravity.CENTER
        failureWords.setPadding(0, dp(12), 0, 0)
        failure.addView(failureWords)
        add(failure, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT))
        // The bar's height is known only once it is laid out.
        bar.addOnLayoutChangeListener { _, _, _, _, _, _, _, _, _ -> post { cover() } }
    }

    private fun add(view: View, params: LayoutParams) {
        view.visibility = GONE
        addView(view, params)
    }

    /** False when the key is Android's to act on. */
    fun key(key: Key, event: KeyEvent): Boolean {
        val handled = when (event.action) {
            KeyEvent.ACTION_DOWN -> controls.down(key, event.repeatCount, now())
            KeyEvent.ACTION_UP -> controls.up(key, event.isCanceled, now())
            else -> false
        }
        render()
        return handled
    }

    /** The screen is shown, or no longer is. */
    fun watching(on: Boolean) {
        watching = on
        if (on) {
            HostProcess.watch(this)
            // Whatever was published while away was not read.
            if (demand.published()) ask()
            render()
        } else {
            HostProcess.unwatch(this)
            controls.left()
            tickWhile(false)
            demand.shown(false)
            // Drawn again when the screen comes back.
            shown = Screen()
            draw(shown)
            cover()
        }
    }

    /** Lets go of everything read, and takes it off the screen at once. */
    fun forget() {
        controls = Controls(::send)
        for (view in listOf(bar, panel, card, failure)) {
            view.animate().cancel()
            view.visibility = GONE
        }
    }

    /** Another window has the keys: what is held is never let go of here. */
    fun drop() {
        controls.drop()
        render()
    }

    override fun hostChanged() = render()

    override fun published() {
        if (demand.published()) ask()
    }

    override fun player(signal: Signal) {
        open = signal.open
        controls.signal(signal, now())
        render()
    }

    private fun ask() {
        HostProcess.worker.execute {
            val read = playing(HostBridge.snapshot())
            main.post {
                if (read != null && watching) {
                    controls.snapshot(read, now())
                    render()
                }
                // One a moment is plenty: the Player's reports move the bar.
                main.postDelayed({ if (demand.answered()) ask() }, ASK_AGAIN_MS)
            }
        }
    }

    private fun send(action: TvAction) {
        outbox.offer(action)?.let(::dispatch)
    }

    private fun dispatch(action: TvAction) {
        HostProcess.worker.execute {
            // The Response holds whole Snapshots: only a refusal is looked for.
            val refused = HostBridge.dispatch(action.envelope()).startsWith("{\"error\"")
            main.post {
                controls.answered(action, refused, now())
                outbox.done(action)?.let(::dispatch)
                render()
            }
        }
    }

    private fun render() {
        if (!watching) return
        val now = now()
        val screen = controls.screen(now)
        if (screen != shown) {
            draw(screen)
            shown = screen
            cover()
        }
        if (demand.shown(HostProcess.up && controls.wantsSnapshot(now))) ask()
        tickWhile(screen != Screen())
    }

    // A tick already due is left alone: a held key repeats faster than it, and would put it off for ever.
    private fun tickWhile(on: Boolean) {
        if (on == ticking) return
        ticking = on
        if (on) main.postDelayed(tick, TICK_MS) else main.removeCallbacks(tick)
    }

    private fun draw(screen: Screen) {
        screen.bar?.let(bar::show)
        bar.fade(screen.bar != null)
        screen.panel?.let(panel::show)
        panel.fade(screen.panel != null)
        screen.card?.let {
            placeCard(it.centred)
            card.show(it)
        }
        card.fade(screen.card != null)
        screen.failure?.let(failureWords::say)
        failure.fade(screen.failure != null)
    }

    private fun placeCard(centred: Boolean) {
        val params = card.layoutParams as LayoutParams
        val gravity = if (centred) Gravity.CENTER else Gravity.BOTTOM or Gravity.END
        if (params.gravity == gravity) return
        params.gravity = gravity
        params.setMargins(0, 0, if (centred) 0 else dp(MARGIN_SIDE), if (centred) 0 else dp(MARGIN_END))
        card.layoutParams = params
    }

    /** Tells the Host how much of the picture the bar covers, when that changes. */
    private fun cover() {
        if (!HostProcess.up) return
        val up = watching && shown.bar != null && bar.height > 0
        val bottom = if (up) coveredBottom(bar.top + bar.wordsTop, height) else 0.0
        val said = bottom to if (bottom > 0) open else 0L
        if (said == covered) return
        covered = said
        send(TvAction.coverPicture(bottom))
    }

    private fun now() = SystemClock.uptimeMillis()

    private companion object {
        const val TICK_MS = 100L
        const val ASK_AGAIN_MS = 300L
    }
}
