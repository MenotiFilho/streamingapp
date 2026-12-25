package dev.streamingapp.tv

/** Called by Rust, by name, from any of its threads. Each must return at once. */
interface HostCallbacks {
    /** One command for the Player. */
    fun command(json: String)

    /** A Snapshot was published; `HostBridge.snapshot` answers it. */
    fun published(revision: Long)

    /** A revised Answer to an earlier question of this client's. */
    fun revised(answer: String)
}
