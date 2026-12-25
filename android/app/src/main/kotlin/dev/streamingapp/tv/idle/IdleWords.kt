package dev.streamingapp.tv.idle

import org.json.JSONException
import org.json.JSONObject

/** What the idle screen reads out of a Snapshot. */
data class IdleWords(val address: String?, val pairingCode: String?)

/** Null before the Host has a Snapshot. */
fun idleWords(snapshot: String): IdleWords? = try {
    val json = JSONObject(snapshot)
    fun word(name: String) = if (json.isNull(name)) null else json.getString(name)
    IdleWords(word("address"), word("pairingCode"))
} catch (_: JSONException) {
    null
}
