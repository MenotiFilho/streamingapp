package dev.streamingapp.tv.media3

import android.content.Context
import android.os.Build
import android.os.Handler
import android.os.HandlerThread
import android.os.Looper
import android.view.Surface
import androidx.annotation.OptIn
import androidx.media3.common.util.UnstableApi
import androidx.media3.common.text.Cue
import dev.streamingapp.tv.R
import dev.streamingapp.tv.player.Asked
import dev.streamingapp.tv.player.Command
import dev.streamingapp.tv.player.PlayState
import dev.streamingapp.tv.player.Report
import dev.streamingapp.tv.player.asked
import dev.streamingapp.tv.player.bufferPlan
import dev.streamingapp.tv.player.parseCommand
import dev.streamingapp.tv.player.subtitleColor
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

/**
 * The Host's Player over Media3. Everything it does is on a thread of its own,
 * in the order asked, so that nothing here holds the interface.
 */
@OptIn(UnstableApi::class)
class Media3Player(
    private val context: Context,
    private val memoryBytes: Long,
    private val tell: (String) -> Unit,
    private val wake: () -> Unit,
) {
    /** What the screen draws of the Player. Told on the main thread. */
    interface Screen {
        fun picture(picture: Picture)

        fun cues(cues: List<Cue>)
    }

    private val thread = HandlerThread("player").apply { start() }
    private val handler = Handler(thread.looper)
    private val main = Handler(Looper.getMainLooper())

    /** The app was left and no screen is shown. Read by the Host's threads. */
    @Volatile
    private var away = false

    // The player thread's alone, all of what follows.
    private val settings = Settings()
    private var stream: OpenStream? = null
    private var surface: Surface? = null
    private var screen: Screen? = null
    private var shown = Picture()

    private val tick = object : Runnable {
        override fun run() {
            val open = stream ?: return
            open.watch()
            // The watch may have ended it.
            if (stream !== open) return
            changed()
            handler.postDelayed(this, REPORT_EVERY_MS)
        }
    }

    /** Empty when the command is taken, or else why not. */
    fun command(json: String): String {
        val command = parseCommand(json) ?: return ""
        when (asked(command, away, Build.VERSION.SDK_INT)) {
            Asked.REFUSE -> return context.getString(R.string.open_on_tv)
            Asked.WAKE -> main.post(wake)
            Asked.TAKE -> Unit
        }
        handler.post { take(command) }
        return ""
    }

    /** Null once the app is left: whatever plays is held, without waiting for the Host. */
    fun attach(screen: Screen?) {
        away = screen == null
        handler.post {
            if (screen == null) stream?.leave() else stream?.comeBack()
            this.screen = screen
            val picture = shown
            main.post { screen?.picture(picture) }
            stream?.redraw()
        }
    }

    fun surface(surface: Surface) {
        handler.post {
            this.surface = surface
            stream?.surface(surface)
        }
    }

    /**
     * Waits, briefly, until the player has let go of the surface, which is gone
     * when the caller's callback returns. The Stream and its position stay.
     */
    fun surfaceLost() {
        val let = CountDownLatch(1)
        handler.post {
            surface = null
            stream?.surface(null)
            let.countDown()
        }
        let.await(SURFACE_WAIT_MS, TimeUnit.MILLISECONDS)
    }

    private fun take(command: Command) {
        when (command) {
            is Command.Open -> open(command)
            is Command.Stop -> stop(command.open)
            is Command.SubtitleDelay -> settings.subtitleDelay = command.seconds
            is Command.Speed -> settings.speed = command.rate
            is Command.Volume -> settings.sound = settings.sound.at(command.level)
            is Command.Muted -> settings.sound = settings.sound.copy(muted = command.on)
            is Command.Crop -> settings.crop = command.rectangle
            is Command.Aspect -> settings.aspect = command.ratio
            is Command.SubtitleColor ->
                subtitleColor(command.color)?.let { settings.look = settings.look.copy(color = it) }
            is Command.SubtitleScale -> settings.look = settings.look.copy(scale = command.scale)
            is Command.PictureCovered -> settings.look = settings.look.copy(covered = command.bottom)
            is Command.SubtitleLanguages -> settings.subtitleLanguages = command.languages
            is Command.AudioLanguages -> settings.audioLanguages = command.languages
            // Takes effect with the next open: Media3 fixes it when it is made.
            is Command.StreamBuffer -> {
                settings.megabytes = command.megabytes
                settings.seconds = command.seconds
            }
            is Command.Pause, is Command.SeekTo, is Command.SeekBy, is Command.Chapter,
            is Command.AudioTrack, is Command.SubtitleTrack, is Command.AddSubtitle,
            -> Unit
        }
        stream?.let {
            it.take(command)
            changed()
        }
    }

    private fun open(command: Command.Open) {
        close()
        settings.newOpen()
        val plan = bufferPlan(settings.megabytes, settings.seconds, memoryBytes)
        stream = OpenStream(context, thread.looper, command, settings, plan, events).also {
            surface?.let(it::surface)
            it.start(away)
        }
        changed()
        handler.postDelayed(tick, REPORT_EVERY_MS)
    }

    private fun stop(number: Long) {
        close()
        tell(Report(open = number, state = PlayState.IDLE).toJson())
        show(Picture())
    }

    /** Lets the whole player go: its decoders and buffers are what memory is short of. */
    private fun close() {
        handler.removeCallbacks(tick)
        stream?.release()
        stream = null
        events.cues(emptyList())
    }

    private fun changed() {
        val open = stream ?: return
        tell(open.report().toJson())
        show(open.picture())
    }

    private fun show(picture: Picture) {
        if (picture == shown) return
        shown = picture
        val screen = screen
        main.post { screen?.picture(picture) }
    }

    private val events = object : OpenStream.Events {
        override fun moved() {
            // Posted: the player is not let go of from inside its own listener.
            handler.post { changed() }
        }

        override fun cues(cues: List<Cue>) {
            val screen = screen
            main.post { screen?.cues(cues) }
        }

        override fun failed(open: OpenStream) {
            handler.post {
                if (stream !== open) return@post
                // Said once: the Host drops what follows a failure.
                tell(open.report().toJson())
                close()
                show(Picture())
            }
        }
    }

    private companion object {
        const val REPORT_EVERY_MS = 250L
        const val SURFACE_WAIT_MS = 2_000L
    }
}
