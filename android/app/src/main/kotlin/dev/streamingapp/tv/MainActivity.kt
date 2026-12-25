package dev.streamingapp.tv

import android.app.Activity
import android.net.wifi.WifiManager
import android.os.Bundle
import android.view.KeyEvent
import dev.streamingapp.tv.controls.ControlsLayer
import dev.streamingapp.tv.controls.keyOf
import dev.streamingapp.tv.host.HostProcess
import dev.streamingapp.tv.host.Keeper
import dev.streamingapp.tv.idle.IdleScreen

/** The one screen: the video, what stands over it while nothing plays, and the remote's controls. */
class MainActivity : Activity() {
    private lateinit var video: VideoView
    private lateinit var idle: IdleScreen
    private lateinit var controls: ControlsLayer
    private var multicast: WifiManager.MulticastLock? = null

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        idle = IdleScreen(this)
        video = VideoView(this, HostProcess.player, idle::show)
        video.addView(idle)
        controls = ControlsLayer(this)
        video.addView(controls)
        setContentView(video)
    }

    override fun onStart() {
        super.onStart()
        // The mDNS announcement is heard only while this is held.
        multicast = applicationContext.getSystemService(WifiManager::class.java)
            .createMulticastLock("streamingapp").apply { acquire() }
        HostProcess.watch(idle)
        idle.hostChanged()
        controls.watching(true)
        HostProcess.player.attach(video)
        HostProcess.cameBack()
        Keeper.start(this)
    }

    // Stopped, not merely paused or unfocused, is "left": HOME, another app, the screensaver, sleep.
    override fun onStop() {
        HostProcess.left()
        HostProcess.player.attach(null)
        HostProcess.unwatch(idle)
        controls.watching(false)
        multicast?.release()
        multicast = null
        super.onStop()
    }

    // Before Android's focus search, which decides nothing here.
    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        val key = keyOf(event.keyCode)
        if (key != null && controls.key(key, event)) return true
        return super.dispatchKeyEvent(event)
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (!hasFocus) controls.drop()
    }
}
