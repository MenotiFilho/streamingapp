package dev.streamingapp.tv.client

import dev.streamingapp.tv.start.FULL

/**
 * What draws the TV. [idle] and [controls] are the app's own views: Receiver
 * mode's, which also stand in where the client cannot run (ADR-0056 §2).
 */
enum class Stage(val idle: Boolean, val controls: Boolean) {
    NATIVE(idle = true, controls = true),
    CLIENT(idle = false, controls = false),
    TOO_OLD(idle = false, controls = true),
    NO_WEBVIEW(idle = false, controls = true),
    DIED(idle = false, controls = true),
}

/**
 * [support] loads the system's WebView to ask it, so it is called in Full mode
 * alone. [died] is a client that was lost and is not to be built again.
 */
fun stage(up: Boolean, chosen: String?, support: () -> ClientSupport, died: Boolean): Stage {
    if (!up || chosen != FULL) return Stage.NATIVE
    if (died) return Stage.DIED
    return when (support()) {
        ClientSupport.RUNS -> Stage.CLIENT
        ClientSupport.TOO_OLD -> Stage.TOO_OLD
        ClientSupport.NONE -> Stage.NO_WEBVIEW
    }
}

/** A renderer lost twice within this is not tried a third time. */
private const val AGAIN_AFTER_MS = 10 * 60_000L

/** Whether a client whose renderer died is built again. */
fun rebuildsClient(lastRebuildAt: Long?, now: Long): Boolean =
    lastRebuildAt == null || now - lastRebuildAt >= AGAIN_AFTER_MS
