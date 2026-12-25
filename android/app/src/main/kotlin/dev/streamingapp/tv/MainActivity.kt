package dev.streamingapp.tv

import android.app.Activity
import android.net.wifi.WifiManager
import android.os.Bundle
import dev.streamingapp.tv.host.HostProcess
import dev.streamingapp.tv.idle.IdleScreen

/** The one screen: the video, and what stands over it while nothing plays. */
class MainActivity : Activity() {
    private lateinit var video: VideoView
    private lateinit var idle: IdleScreen
    private var multicast: WifiManager.MulticastLock? = null

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        idle = IdleScreen(this)
        video = VideoView(this, HostProcess.player, idle::show)
        video.addView(idle)
        setContentView(video)
    }

    override fun onStart() {
        super.onStart()
        // The mDNS announcement is heard only while this is held.
        multicast = applicationContext.getSystemService(WifiManager::class.java)
            .createMulticastLock("streamingapp").apply { acquire() }
        HostProcess.watch(idle)
        idle.hostChanged()
        HostProcess.player.attach(video)
        HostProcess.cameBack()
    }

    override fun onStop() {
        HostProcess.player.attach(null)
        HostProcess.watch(null)
        multicast?.release()
        multicast = null
        super.onStop()
    }
}
