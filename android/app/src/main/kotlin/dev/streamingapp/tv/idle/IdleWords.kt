package dev.streamingapp.tv.idle

import org.json.JSONException
import org.json.JSONObject

/** What the idle screen reads out of a Snapshot. */
data class IdleWords(
    val address: String?,
    val pairingCode: String?,
    val offered: List<String> = emptyList(),
    val chosen: String? = null,
)

/** Null before the Host has a Snapshot. */
fun idleWords(snapshot: String): IdleWords? = try {
    val json = JSONObject(snapshot)
    fun JSONObject.word(name: String) = if (isNull(name)) null else getString(name)
    val mode = json.optJSONObject("mode")
    val offered = mode?.getJSONArray("offered")
    IdleWords(
        json.word("address"),
        json.word("pairingCode"),
        List(offered?.length() ?: 0) { offered!!.getString(it) },
        mode?.word("chosen"),
    )
} catch (_: JSONException) {
    null
}
