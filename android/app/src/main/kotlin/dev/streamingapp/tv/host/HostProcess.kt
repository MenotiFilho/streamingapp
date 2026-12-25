package dev.streamingapp.tv.host

import android.app.ActivityManager
import android.content.Context
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import dev.streamingapp.tv.HostBridge
import dev.streamingapp.tv.HostCallbacks
import dev.streamingapp.tv.media3.Media3Player
import java.util.concurrent.Executors

/**
 * The Host and its Player, with the process's life: turning an Activity over
 * starts neither again. Its public members are the main thread's.
 */
object HostProcess {
    /** What a screen is told while it is shown. */
    interface Watcher {
        fun hostChanged()

        fun published()
    }

    var up = false
        private set

    /** Why the Host is not up, where it could not start. */
    var failure: String? = null
        private set

    lateinit var player: Media3Player
        private set

    private var started = false
    private var watcher: Watcher? = null
    private val main = Handler(Looper.getMainLooper())

    /** For the calls into the Host that may block. */
    val worker = Executors.newSingleThreadExecutor()

    private val callbacks = object : HostCallbacks {
        override fun command(json: String) = player.command(json)

        override fun published(revision: Long) {
            main.post { watcher?.published() }
        }

        // Nothing on this TV asks the Host a Question yet.
        override fun revised(answer: String) = Unit
    }

    fun start(context: Context) {
        if (started) return
        started = true
        val app = context.applicationContext
        val memory = ActivityManager.MemoryInfo().also {
            app.getSystemService(ActivityManager::class.java).getMemoryInfo(it)
        }.totalMem
        // Before `start`: the Host tells the Player its preferences from inside it.
        player = Media3Player(app, memory, HostBridge::report)
        Thread({ bringUp(app, memory) }, "host-start").start()
    }

    fun watch(watcher: Watcher?) {
        this.watcher = watcher
    }

    fun cameBack() {
        if (up) worker.execute { HostBridge.cameBack() }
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
                ),
                callbacks,
            )
        } catch (_: UnsatisfiedLinkError) {
            "This build holds no Host for this device."
        }
        main.post {
            up = why.isEmpty()
            failure = why.ifEmpty { null }
            watcher?.hostChanged()
        }
    }
}
