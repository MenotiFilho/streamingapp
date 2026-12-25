package dev.streamingapp.tv.client

import android.annotation.SuppressLint
import android.content.Context
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.view.KeyEvent
import android.view.View
import android.webkit.WebSettings
import android.widget.FrameLayout
import dev.streamingapp.tv.HostBridge
import dev.streamingapp.tv.controls.Key
import dev.streamingapp.tv.controls.Signal
import dev.streamingapp.tv.controls.TvAction
import dev.streamingapp.tv.controls.keyOf
import dev.streamingapp.tv.host.HostProcess
import dev.streamingapp.tv.idle.IdleWords
import dev.streamingapp.tv.idle.Marquee
import dev.streamingapp.tv.idle.SnapshotDemand
import dev.streamingapp.tv.idle.idleWords
import dev.streamingapp.tv.player.PlayState
import dev.streamingapp.tv.start.FULL
import dev.streamingapp.tv.start.RECEIVER
import dev.streamingapp.tv.start.setModeEnvelope
import java.util.concurrent.Executors

/**
 * Full mode: follows the mode the Host holds, and builds the client's WebView or
 * destroys it as that says. It also is the client's bridge to the Host. In
 * Receiver mode no WebView is ever made (ADR-0056 §2).
 */
@SuppressLint("ViewConstructor")
class ClientLayer(
    context: Context,
    private val staged: (Stage) -> Unit,
    private val leave: () -> Unit,
) : FrameLayout(context), HostProcess.Watcher, ClientView.Events {
    var stage = Stage.NATIVE
        private set

    private val main = Handler(Looper.getMainLooper())
    private val demand = SnapshotDemand()
    private var client: ClientView? = null
    private var words: IdleWords? = null
    private var watching = false
    private var playing = false
    private var player = PlayState.IDLE

    private var support: ClientSupport? = null
    private var died = false
    private var rebuiltAt: Long? = null

    private val notice = NoticeView(context, Marquee(context), ::tryAgain, ::useReceiverMode)

    init {
        notice.visibility = View.GONE
        addView(notice)
    }

    /** The screen is shown, or no longer is. */
    fun watching(on: Boolean) {
        watching = on
        if (on) {
            client?.onResume()
            // Whatever was published while away was not read.
            demand.published()
            HostProcess.watch(this)
            look()
            decide()
        } else {
            HostProcess.unwatch(this)
            demand.shown(false)
            client?.onPause()
        }
    }

    /** A video is open, or no longer is: the notice leaves it the screen. */
    fun playing(open: Boolean) {
        playing = open
        tellNotice()
    }

    /** False when the key is not the client's. */
    fun key(event: KeyEvent): Boolean {
        // A client still loading takes no keys, so that Back still leaves.
        val view = client?.takeIf { it.ready } ?: return false
        val key = keyOf(event.keyCode)
        if (key == Key.PLAY_PAUSE || key == Key.PLAY || key == Key.PAUSE || key == Key.STOP) {
            if (event.action == KeyEvent.ACTION_DOWN && event.repeatCount == 0) {
                mediaAction(key, player)?.let(::send)
            }
            return true
        }
        val code = clientKeyCode(event.keyCode) ?: return false
        view.dispatchKeyEvent(
            KeyEvent(
                event.downTime, event.eventTime, event.action, code, event.repeatCount,
                event.metaState, event.deviceId, 0, event.flags, event.source,
            ),
        )
        return true
    }

    /** The screen is gone for good. */
    fun close() {
        client?.close()
        client = null
    }

    override fun hostChanged() {
        look()
        decide()
    }

    override fun published() {
        if (demand.published()) ask()
    }

    override fun player(signal: Signal) {
        player = signal.state
    }

    override fun revised(answer: String) {
        client?.tell(eventMessage(REVISION_EVENT, answer))
    }

    override fun asked(request: PageRequest) {
        when (request) {
            is PageRequest.Snapshot -> answer(request.id) { HostBridge.snapshot() }
            is PageRequest.Dispatch -> answer(request.id) { HostBridge.dispatch(request.envelope) }
            PageRequest.Leave -> leave()
        }
    }

    override fun rendererGone() {
        close()
        val now = SystemClock.elapsedRealtime()
        if (rebuildsClient(rebuiltAt, now)) rebuiltAt = now else died = true
        // Posted: not from inside the dead view's own callback.
        main.post { decide() }
    }

    private fun answer(id: Int, ask: () -> String) {
        val to = client ?: return
        pages.execute {
            val json = ask()
            main.post { if (client === to) to.tell(replyMessage(id, json)) }
        }
    }

    private fun look() {
        if (demand.shown(watching && HostProcess.up)) ask()
    }

    private fun ask() {
        HostProcess.worker.execute {
            val snapshot = HostBridge.snapshot()
            val read = idleWords(snapshot)
            main.post {
                if (read != null) {
                    words = read
                    decide()
                    client?.tell(eventMessage(SNAPSHOT_EVENT, snapshot))
                }
                // Without the client only the mode is wanted.
                main.postDelayed(
                    { if (demand.answered()) ask() },
                    if (client != null) FOLLOW_EVERY_MS else MODE_EVERY_MS,
                )
            }
        }
    }

    private fun decide() {
        if (!watching) return
        val chosen = words?.chosen
        // Choosing Full mode again is asking to try again.
        if (chosen != null && chosen != FULL) forgetDeaths()
        var next = stage(HostProcess.up, chosen, ::support, died)
        if (next == Stage.CLIENT && client == null && !build()) next = Stage.NO_WEBVIEW
        if (next != Stage.CLIENT && client != null) {
            close()
            // The client's controls are gone, and the Host still holds the subtitles above them.
            send(TvAction.coverPicture(0.0))
        }
        if (next == stage) return
        stage = next
        tellNotice()
        staged(next)
    }

    private fun build(): Boolean {
        val view = try {
            ClientView(context, this)
        } catch (_: RuntimeException) {
            // Android has no one kind of failure for a WebView that cannot be made.
            return false
        }
        client = view
        addView(view, 0, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT))
        view.requestFocus()
        return true
    }

    private fun support(): ClientSupport = support ?: clientSupport(
        try {
            WebSettings.getDefaultUserAgent(context)
        } catch (_: RuntimeException) {
            null
        },
    ).also { support = it }

    private fun tellNotice() {
        val shown = !playing && (stage == Stage.TOO_OLD || stage == Stage.NO_WEBVIEW || stage == Stage.DIED)
        notice.visibility = if (shown) View.VISIBLE else View.GONE
        if (shown) notice.say(stage)
    }

    private fun forgetDeaths() {
        died = false
        rebuiltAt = null
    }

    private fun tryAgain() {
        forgetDeaths()
        decide()
    }

    private fun useReceiverMode() {
        HostProcess.worker.execute { HostBridge.dispatch(setModeEnvelope(RECEIVER)) }
    }

    private fun send(action: TvAction) {
        HostProcess.worker.execute { HostBridge.dispatch(action.envelope()) }
    }

    private companion object {
        const val FOLLOW_EVERY_MS = 250L
        const val MODE_EVERY_MS = 1_000L

        /** The client's calls block, some for seconds, and none may hold another. */
        val pages = Executors.newCachedThreadPool()
    }
}
