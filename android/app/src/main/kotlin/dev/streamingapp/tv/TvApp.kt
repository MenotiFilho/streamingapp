package dev.streamingapp.tv

import android.app.Application
import androidx.annotation.OptIn
import androidx.media3.common.util.Log
import androidx.media3.common.util.UnstableApi
import dev.streamingapp.tv.host.HostProcess

class TvApp : Application() {
    @OptIn(UnstableApi::class)
    override fun onCreate() {
        super.onCreate()
        // Media3 writes a Stream's address to Android's log by itself.
        Log.setLogLevel(Log.LOG_LEVEL_OFF)
        HostProcess.start(this)
    }
}
