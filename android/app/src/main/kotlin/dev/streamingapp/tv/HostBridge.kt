package dev.streamingapp.tv

/**
 * The Host, over JNI: `crates/host-android` exports these. The library is loaded
 * before [start]. Only [report] is for a thread that must not wait.
 */
object HostBridge {
    /** Brings the Host up once. Empty when it is up, or why it is not. */
    @JvmStatic external fun start(config: String, callbacks: HostCallbacks): String

    /** One Action envelope in; the Response, or `{"error": …}`, out. Blocks. */
    @JvmStatic external fun dispatch(envelope: String): String

    /** The Snapshot as JSON; empty before the Host is up. */
    @JvmStatic external fun snapshot(): String

    /** What Media3 is doing. Never waits for the Host's lock. */
    @JvmStatic external fun report(observation: String)

    @JvmStatic external fun cameBack()

    @JvmStatic external fun shutdown()
}
