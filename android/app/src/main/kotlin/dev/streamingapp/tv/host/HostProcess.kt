package dev.streamingapp.tv.host

import android.app.ActivityManager
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import android.os.SystemClock
import android.provider.Settings
import dev.streamingapp.tv.HostBridge
import dev.streamingapp.tv.HostCallbacks
import dev.streamingapp.tv.MainActivity
import dev.streamingapp.tv.controls.Signal
import dev.streamingapp.tv.controls.cancellingOnLeave
import dev.streamingapp.tv.controls.pausingOnLeave
import dev.streamingapp.tv.controls.playing
import dev.streamingapp.tv.controls.signal
import dev.streamingapp.tv.media3.Media3Player
import java.util.concurrent.Executors

/**
 * The Host and its Player, with the process's life: turning an Activity over
 * starts neither again. Its public members are the main thread's.
 */
object HostProcess {
    private const val WAKE_MS = 10_000L

    /** What a screen is told while it is shown. */
    interface Watcher {
        fun hostChanged()

        fun published()

        /** What the Player reports, four times a second while something is open. */
        fun player(signal: Signal) = Unit

        /** A revised Answer, or what has been found so far, to the client's Question. */
        fun revised(answer: String) = Unit
    }

    var up = false
        private set

    /** Why the Host is not up, where it could not start. */
    var failure: String? = null
        private set

    lateinit var player: Media3Player
        private set

    private var started = false

    /** A screen is shown, whether or not the Host was up to be told. */
    private var shown = false
    private val watchers = mutableSetOf<Watcher>()
    private var last: Signal? = null
    private val main = Handler(Looper.getMainLooper())

    /**
     * For the calls into the Host that may block. More than one thread: an
     * episode step blocks while Streams are found, and a Stop must still go.
     */
    val worker = Executors.newFixedThreadPool(3)

    private val callbacks = object : HostCallbacks {
        override fun command(json: String): String = player.command(json)

        override fun published(revision: Long) {
            main.post { tell { it.published() } }
        }

        override fun revised(answer: String) {
            main.post { tell { it.revised(answer) } }
        }

        // Not `uptimeMillis`, which stands still in sleep, nor the wall clock,
        // which the network sets.
        override fun sinceBoot(): Long = SystemClock.elapsedRealtime()
    }

    fun start(context: Context) {
        if (started) return
        started = true
        val app = context.applicationContext
        val memory = ActivityManager.MemoryInfo().also {
            app.getSystemService(ActivityManager::class.java).getMemoryInfo(it)
        }.totalMem
        // Before `start`: the Host tells the Player its preferences from inside it.
        player = Media3Player(app, memory, ::reported) { wake(app) }
        Thread({ bringUp(app, memory) }, "host-start").start()
    }

    fun watch(watcher: Watcher) {
        watchers += watcher
        last?.let(watcher::player)
    }

    fun unwatch(watcher: Watcher) {
        watchers -= watcher
    }

    private fun tell(what: (Watcher) -> Unit) = watchers.toList().forEach(what)

    /** Called on the Player's thread, where reading a report holds no screen. */
    private fun reported(report: String) {
        HostBridge.report(report)
        val read = signal(report) ?: return
        main.post {
            last = read
            tell { it.player(read) }
        }
    }

    /**
     * The person chose to leave. Android stops the screen most of a second
     * later, long enough for a countdown to run out and the next episode to
     * open behind the home screen: Autoplay is cancelled now.
     */
    fun leaving() {
        if (!up) return
        Thread(::cancelAutoplay, "leaving").start()
    }

    /** The app is left: playback is held. The Host stays up. */
    fun left() {
        shown = false
        if (!up) return
        // Here, not on a thread: written before the system can end the process,
        // and before a return that follows at once.
        HostBridge.left()
        val signal = last
        // A thread of its own: the workers may all be busy, and the system may kill what was left.
        Thread({
            pausingOnLeave(signal)?.let { HostBridge.dispatch(it.envelope()) }
            cancelAutoplay()
        }, "leaving").start()
    }

    private fun cancelAutoplay() {
        cancellingOnLeave(playing(HostBridge.snapshot()))?.let { HostBridge.dispatch(it.envelope()) }
    }

    /** A Remote plays while the app is not shown, where Android still lets it open (#556). */
    private fun wake(app: Context) {
        @Suppress("DEPRECATION")
        app.getSystemService(PowerManager::class.java)
            .newWakeLock(PowerManager.SCREEN_BRIGHT_WAKE_LOCK or PowerManager.ACQUIRE_CAUSES_WAKEUP, "streamingapp:wake")
            .acquire(WAKE_MS)
        app.startActivity(
            Intent(app, MainActivity::class.java)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_REORDER_TO_FRONT),
        )
    }

    /**
     * The screen is back. True where nothing drawn before may be shown again: a
     * TV left too long asks who is watching (ADR-0063). Here, not on a thread,
     * so that it is known before a frame is drawn.
     */
    fun cameBack(): Boolean {
        shown = true
        if (!up || !HostBridge.cameBack()) return false
        last = null
        return true
    }

    private fun bringUp(app: Context, memory: Long) {
        // The credentials file is in the data directory in the clear: nothing of
        // it may be backed up.
        val data = app.noBackupFilesDir.path
        val why = try {
            System.loadLibrary("host_android")
            HostBridge.start(
                hostConfig(
                    dataDir = data,
                    localDataDir = data,
                    version = app.packageManager.getPackageInfo(app.packageName, 0).versionName.orEmpty(),
                    deviceName = Settings.Global.getString(app.contentResolver, Settings.Global.DEVICE_NAME)
                        ?: Build.MODEL,
                    memoryBytes = memory,
                    // Extracted at install: Android runs a program only from there.
                    torrentEngine = "${app.applicationInfo.nativeLibraryDir}/libstreamingapp_torrent.so",
                    bootCount = Settings.Global.getInt(app.contentResolver, Settings.Global.BOOT_COUNT, -1)
                        .takeIf { it >= 0 },
                ),
                callbacks,
            )
        } catch (_: UnsatisfiedLinkError) {
            "This build holds no Host for this device."
        }
        main.post {
            up = why.isEmpty()
            failure = why.ifEmpty { null }
            // A screen shown while the Host was coming up.
            if (up && shown) HostBridge.cameBack()
            tell { it.hostChanged() }
        }
    }
}
