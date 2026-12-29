package dev.streamingapp.tv.idle

import org.json.JSONException
import org.json.JSONObject

/** What the idle screen reads out of a Snapshot. */
data class IdleWords(
    val address: String?,
    val pairingCode: String?,
    val offered: List<String> = emptyList(),
    val chosen: String? = null,
    /** Two or more Account profiles and none open: a phone has to say who (ADR-0063). */
    val choosing: Boolean = false,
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
        // Signed out, the Host refuses every choice. An older Host sends neither.
        (json.optJSONArray("profiles")?.length() ?: 0) >= 2 &&
            json.isNull("openProfile") &&
            json.optJSONObject("protection")?.optBoolean("stremioHeld") == true,
    )
} catch (_: JSONException) {
    null
}
