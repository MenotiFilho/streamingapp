package dev.streamingapp.tv.idle

import dev.streamingapp.tv.start.FULL
import dev.streamingapp.tv.start.asksMode

/** What the screen says while nothing plays. */
sealed interface IdleContent {
    data object Starting : IdleContent
    data class Failed(val why: String) : IdleContent

    /** [chosen] is the mode it is in already, null on the first start. */
    data class ChooseMode(val offered: List<String>, val chosen: String?) : IdleContent

    /** [changes]: this TV has another mode to go to, here and in [Ready]. */
    data class NotServing(val name: String, val changes: Boolean) : IdleContent
    data class Ready(
        val name: String,
        val address: String,
        val code: String,
        val link: String,
        val changes: Boolean,
        val choosing: Boolean = false,
    ) : IdleContent
}

/** [changing]: the TV's own remote has asked for the question of the first start again. */
fun idleContent(
    failure: String?,
    up: Boolean,
    words: IdleWords?,
    name: String,
    changing: Boolean = false,
): IdleContent {
    if (failure != null) return IdleContent.Failed(failure)
    if (!up || words == null) return IdleContent.Starting
    if (asksMode(words.offered, words.chosen)) return IdleContent.ChooseMode(words.offered, null)
    // The client is on its way, and says how to pair in its own Settings.
    if (words.chosen == FULL) return IdleContent.Starting
    val changes = words.offered.size > 1
    if (changing && changes) return IdleContent.ChooseMode(words.offered, words.chosen)
    val address = words.address
    val code = words.pairingCode
    if (address == null || code == null) return IdleContent.NotServing(name, changes)
    return IdleContent.Ready(name, pageUrl(address), code, pairingLink(address, code), changes, words.choosing)
}
