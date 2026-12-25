package dev.streamingapp.tv.idle

import android.annotation.SuppressLint
import android.content.Context
import android.view.Gravity
import android.view.View
import android.widget.TextView
import dev.streamingapp.tv.HostBridge
import dev.streamingapp.tv.R
import dev.streamingapp.tv.host.HostProcess

/** While nothing plays: where a phone reaches this Host. A placeholder for #561. */
@SuppressLint("ViewConstructor")
class IdleScreen(context: Context) : TextView(context), HostProcess.Watcher {
    private val demand = SnapshotDemand()
    private var playing = false
    private var words: IdleWords? = null

    init {
        textSize = 28f
        gravity = Gravity.CENTER
        setTextColor(0xffffffff.toInt())
        setBackgroundColor(0xff000000.toInt())
        draw()
    }

    fun show(videoOpen: Boolean) {
        playing = videoOpen
        visibility = if (videoOpen) View.GONE else View.VISIBLE
        look()
    }

    override fun hostChanged() {
        draw()
        look()
    }

    override fun published() {
        if (demand.published()) ask()
    }

    override fun onVisibilityAggregated(isVisible: Boolean) {
        super.onVisibilityAggregated(isVisible)
        look(isVisible)
    }

    private fun look(visible: Boolean = windowVisibility == View.VISIBLE) {
        if (demand.shown(visible && !playing && HostProcess.up)) ask()
    }

    private fun ask() {
        HostProcess.worker.execute {
            val read = idleWords(HostBridge.snapshot())
            post {
                if (read != null) {
                    words = read
                    draw()
                }
                if (demand.answered()) ask()
            }
        }
    }

    private fun draw() {
        val name = context.getString(R.string.app_name)
        val failure = HostProcess.failure
        text = when {
            failure != null -> "$name\n\n$failure"
            !HostProcess.up -> "$name\n\n${context.getString(R.string.starting)}"
            else -> listOfNotNull(
                name,
                words?.address,
                words?.pairingCode?.let { context.getString(R.string.pairing_code, it) },
            ).joinToString("\n\n")
        }
    }
}
