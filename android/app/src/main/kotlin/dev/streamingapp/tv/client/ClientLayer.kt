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
import dev.streamingapp.tv.controls.Controls
import dev.streamingapp.tv.controls.Key
import dev.streamingapp.tv.controls.Outbox
import dev.streamingapp.tv.controls.Signal
import dev.streamingapp.tv.controls.TvAction
import dev.streamingapp.tv.controls.keyOf
import dev.streamingapp.tv.controls.playing
import dev.streamingapp.tv.host.HostProcess
import dev.streamingapp.tv.idle.IdleWords
import dev.streamingapp.tv.idle.Marquee
import dev.streamingapp.tv.idle.SnapshotDemand
import dev.streamingapp.tv.idle.idleWords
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
    private val ok = OkPress()
    private var onField = false

    /**
     * The media buttons act as in Receiver mode. Nothing of it is drawn, and it
     * reads a Snapshot only when one of them is pressed.
     */
    private val media = Controls(::press)
    private val outbox = Outbox()
    private var read: String? = null
    private var held: Key? = null
    private val tick = Runnable(::heldOn)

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
            drop()
            media.left()
            read = null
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
        if (key != null && isMediaKey(key)) {
            media(key, event)
            return true
        }
        when (event.keyCode) {
            KeyEvent.KEYCODE_DPAD_CENTER -> {
                val press = when (event.action) {
                    KeyEvent.ACTION_DOWN ->
                        ok.down(event.repeatCount, event.eventTime - event.downTime, onField)
                    KeyEvent.ACTION_UP -> ok.up(event.isCanceled)
                    else -> null
                }
                when (press) {
                    Press.OK -> tap(view, event, KeyEvent.KEYCODE_ENTER)
                    Press.MENU -> menu(view, event)
                    Press.KEYBOARD -> view.showKeyboard()
                    null -> Unit
                }
                return true
            }
            KeyEvent.KEYCODE_MENU -> {
                if (event.action == KeyEvent.ACTION_DOWN && event.repeatCount == 0) menu(view, event)
                return true
            }
        }
        val code = clientKeyCode(event.keyCode) ?: return false
        give(view, event, event.action, code, event.repeatCount, event.metaState)
        return true
    }

    /** The window's Shift+F10, which opens the focused card's menu. */
    private fun menu(view: ClientView, from: KeyEvent) =
        tap(view, from, KeyEvent.KEYCODE_F10, KeyEvent.META_SHIFT_ON or KeyEvent.META_SHIFT_LEFT_ON)

    private fun tap(view: ClientView, from: KeyEvent, code: Int, meta: Int = 0) {
        give(view, from, KeyEvent.ACTION_DOWN, code, 0, meta)
        give(view, from, KeyEvent.ACTION_UP, code, 0, meta)
    }

    private fun give(view: ClientView, from: KeyEvent, action: Int, code: Int, repeat: Int, meta: Int) {
        view.dispatchKeyEvent(
            KeyEvent(
                from.downTime, from.eventTime, action, code, repeat,
                meta, from.deviceId, 0, from.flags, from.source,
            ),
        )
    }

    private fun media(key: Key, event: KeyEvent) {
        val now = SystemClock.uptimeMillis()
        when (event.action) {
            KeyEvent.ACTION_DOWN -> {
                // Whether there is an episode or a chapter to step to is in the Snapshot.
                if (event.repeatCount == 0) read?.let(::playing)?.let { media.snapshot(it, now) }
                media.down(key, event.repeatCount, now)
                if (event.repeatCount == 0) {
                    held = key
                    main.removeCallbacks(tick)
                    main.postDelayed(tick, HELD_TICK_MS)
                }
            }
            KeyEvent.ACTION_UP -> {
                if (held == key) letGo()
                media.up(key, event.isCanceled, now)
            }
        }
    }

    /** A seek held: its target moves on, and is sent when the button is let go. */
    private fun heldOn() {
        media.tick(SystemClock.uptimeMillis())
        main.postDelayed(tick, HELD_TICK_MS)
    }

    private fun letGo() {
        held = null
        main.removeCallbacks(tick)
    }

    /** Another window has the keys: what is held is never let go of here. */
    fun drop() {
        letGo()
        media.drop()
    }

    /** The page holds what it drew: it is made again when next shown. */
    fun forget() = close()

    /** The screen is gone for good. */
    fun close() {
        drop()
        client?.close()
        client = null
        onField = false
        read = null
    }

    override fun hostChanged() {
        look()
        decide()
    }

    override fun published() {
        if (demand.published()) ask()
    }

    override fun player(signal: Signal) {
        media.signal(signal, SystemClock.uptimeMillis())
    }

    override fun revised(answer: String) {
        client?.tell(eventMessage(REVISION_EVENT, answer))
    }

    override fun asked(request: PageRequest) {
        when (request) {
            is PageRequest.Snapshot -> answer(request.id) { HostBridge.snapshot() }
            is PageRequest.Dispatch -> answer(request.id) { HostBridge.dispatch(request.envelope) }
            PageRequest.Leave -> leave()
            is PageRequest.Field -> onField = request.on
            PageRequest.Keyboard -> client?.showKeyboard()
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
            val found = idleWords(snapshot)
            main.post {
                if (found != null) {
                    words = found
                    if (client != null && watching) read = snapshot
                    decide()
                    client?.tell(eventMessage(SNAPSHOT_EVENT, snapshot))
                }
                // Without the client only the mode is wanted.
                main.postDelayed(
                    { if (demand.answered()) ask() },
                    followEveryMs(client != null, playing),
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

    /** A media button's Action: what [media] believes of it rests on the answer. */
    private fun press(action: TvAction) {
        outbox.offer(action)?.let(::dispatch)
    }

    private fun dispatch(action: TvAction) {
        HostProcess.worker.execute {
            val refused = HostBridge.dispatch(action.envelope()).startsWith("{\"error\"")
            main.post {
                media.answered(action, refused, SystemClock.uptimeMillis())
                outbox.done(action)?.let(::dispatch)
            }
        }
    }

    private companion object {
        const val HELD_TICK_MS = 100L

        /** The client's calls block, some for seconds, and none may hold another. */
        val pages = Executors.newCachedThreadPool()
    }
}
