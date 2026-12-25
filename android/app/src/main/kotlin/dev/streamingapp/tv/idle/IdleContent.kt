package dev.streamingapp.tv.idle

import dev.streamingapp.tv.start.FULL
import dev.streamingapp.tv.start.asksMode

/** What the screen says while nothing plays. */
sealed interface IdleContent {
    data object Starting : IdleContent
    data class Failed(val why: String) : IdleContent
    data class ChooseMode(val offered: List<String>) : IdleContent
    data class NotServing(val name: String) : IdleContent
    data class Ready(val name: String, val address: String, val code: String, val link: String) : IdleContent
}

fun idleContent(failure: String?, up: Boolean, words: IdleWords?, name: String): IdleContent {
    if (failure != null) return IdleContent.Failed(failure)
    if (!up || words == null) return IdleContent.Starting
    if (asksMode(words.offered, words.chosen)) return IdleContent.ChooseMode(words.offered)
    // The client is on its way, and says how to pair in its own Settings.
    if (words.chosen == FULL) return IdleContent.Starting
    val address = words.address
    val code = words.pairingCode
    if (address == null || code == null) return IdleContent.NotServing(name)
    return IdleContent.Ready(name, pageUrl(address), code, pairingLink(address, code))
}
