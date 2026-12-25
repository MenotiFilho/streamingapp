package dev.streamingapp.tv.host

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.Service
import android.content.Context
import android.content.Intent
import android.net.wifi.WifiManager
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import dev.streamingapp.tv.R
import dev.streamingapp.tv.player.opensItself

/**
 * Holds the process, the CPU and Wi-Fi, so a Remote still reaches a TV that
 * sleeps (measured in #556). Only where the app may then open itself (ADR-0056):
 * elsewhere nothing could be played.
 */
class Keeper : Service() {
    private var cpu: PowerManager.WakeLock? = null
    private var wifi: WifiManager.WifiLock? = null
    private var multicast: WifiManager.MulticastLock? = null

    override fun onCreate() {
        super.onCreate()
        startForeground(1, notification())
        cpu = getSystemService(PowerManager::class.java)
            .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "streamingapp:host")
            .apply { acquire() }
        val network = applicationContext.getSystemService(WifiManager::class.java)
        @Suppress("DEPRECATION")
        wifi = network.createWifiLock(WifiManager.WIFI_MODE_FULL_HIGH_PERF, "streamingapp").apply { acquire() }
        multicast = network.createMulticastLock("streamingapp:host").apply { acquire() }
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int) = START_STICKY

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onDestroy() {
        multicast?.release()
        wifi?.release()
        cpu?.release()
        super.onDestroy()
    }

    private fun notification(): Notification {
        val builder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            getSystemService(NotificationManager::class.java).createNotificationChannel(
                NotificationChannel(CHANNEL, getString(R.string.host_channel), NotificationManager.IMPORTANCE_LOW),
            )
            Notification.Builder(this, CHANNEL)
        } else {
            @Suppress("DEPRECATION")
            Notification.Builder(this)
        }
        return builder.setSmallIcon(R.drawable.icon).setContentTitle(getString(R.string.app_name)).build()
    }

    companion object {
        private const val CHANNEL = "host"

        /** Called while the app is in front, where starting a service is allowed. */
        fun start(context: Context) {
            if (!opensItself(Build.VERSION.SDK_INT)) return
            val service = Intent(context, Keeper::class.java)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                context.startForegroundService(service)
            } else {
                context.startService(service)
            }
        }
    }
}
