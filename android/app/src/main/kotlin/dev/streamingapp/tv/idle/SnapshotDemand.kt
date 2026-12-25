package dev.streamingapp.tv.idle

/**
 * When the Snapshot is worth asking for: it is large, and during playback one is
 * published all the time. Each method answers whether to ask now.
 */
class SnapshotDemand {
    private var shown = false
    private var moved = true
    private var asking = false

    fun published(): Boolean {
        moved = true
        return ask()
    }

    fun shown(on: Boolean): Boolean {
        shown = on
        return ask()
    }

    fun answered(): Boolean {
        asking = false
        return ask()
    }

    private fun ask(): Boolean {
        if (!shown || !moved || asking) return false
        moved = false
        asking = true
        return true
    }
}
