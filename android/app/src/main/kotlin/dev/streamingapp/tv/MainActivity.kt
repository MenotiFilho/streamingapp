package dev.streamingapp.tv

import android.app.Activity
import android.net.wifi.WifiManager
import android.os.Bundle
import android.view.KeyEvent
import dev.streamingapp.tv.client.ClientLayer
import dev.streamingapp.tv.client.Stage
import dev.streamingapp.tv.controls.ControlsLayer
import dev.streamingapp.tv.controls.keyOf
import dev.streamingapp.tv.host.HostProcess
import dev.streamingapp.tv.host.Keeper
import dev.streamingapp.tv.idle.IdleScreen

/**
 * The one screen: the video, what stands over it while nothing plays, the
 * remote's controls and, in Full mode, the client in place of both.
 */
class MainActivity : Activity() {
    private lateinit var video: VideoView
    private lateinit var idle: IdleScreen
    private lateinit var controls: ControlsLayer
    private lateinit var client: ClientLayer
    private var started = false
    private var multicast: WifiManager.MulticastLock? = null

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        idle = IdleScreen(this)
        video = VideoView(this, HostProcess.player) { open ->
            idle.show(open)
            client.playing(open)
        }
        video.addView(idle)
        controls = ControlsLayer(this)
        video.addView(controls)
        client = ClientLayer(this, ::staged, ::finish)
        video.addView(client)
        setContentView(video)
    }

    override fun onStart() {
        super.onStart()
        // First of all: what another saw is let go before it is drawn again.
        if (HostProcess.cameBack()) {
            video.forget()
            controls.forget()
            client.forget()
        }
        // The mDNS announcement is heard only while this is held.
        multicast = applicationContext.getSystemService(WifiManager::class.java)
            .createMulticastLock("streamingapp").apply { acquire() }
        HostProcess.watch(idle)
        idle.hostChanged()
        started = true
        controls.watching(client.stage.controls)
        client.watching(true)
        HostProcess.player.attach(video)
        Keeper.start(this)
    }

    // HOME, or another app they opened: said at once, unlike the stop.
    override fun onUserLeaveHint() {
        HostProcess.leaving()
        super.onUserLeaveHint()
    }

    // Stopped, not merely paused or unfocused, is "left": HOME, another app, the screensaver, sleep.
    override fun onStop() {
        HostProcess.left()
        HostProcess.player.attach(null)
        HostProcess.unwatch(idle)
        started = false
        controls.watching(false)
        client.watching(false)
        multicast?.release()
        multicast = null
        super.onStop()
    }

    override fun onDestroy() {
        client.close()
        super.onDestroy()
    }

    private fun staged(stage: Stage) {
        idle.allowed(stage.idle)
        if (started) controls.watching(stage.controls)
    }

    // Before Android's focus search, which decides nothing here.
    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        if (client.stage == Stage.CLIENT) return client.key(event) || super.dispatchKeyEvent(event)
        val key = keyOf(event.keyCode)
        if (key != null && controls.key(key, event)) return true
        return super.dispatchKeyEvent(event)
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (!hasFocus) {
            controls.drop()
            client.drop()
        }
    }
}
