package dev.streamingapp.tv.client

import org.json.JSONException
import org.json.JSONObject

/*
 * What goes over the port between the app and the client, one JSON text each
 * way. `src/window/tvLink.ts` is the other end.
 */

/** The message the port arrives with. */
const val PORT_MESSAGE = "streamingapp-port"

/** The Host's words for what it publishes (`src/core/wire.ts`). */
const val SNAPSHOT_EVENT = "host://snapshot"
const val REVISION_EVENT = "host://revision"

sealed interface PageRequest {
    data class Snapshot(val id: Int) : PageRequest

    /** [envelope] is the Action as the page wrote it, handed to the Host untouched. */
    data class Dispatch(val id: Int, val envelope: String) : PageRequest

    data object Leave : PageRequest

    /** Whether a text field has the focus. */
    data class Field(val on: Boolean) : PageRequest

    /** Android's keyboard is wanted now. */
    data object Keyboard : PageRequest
}

fun pageRequest(text: String): PageRequest? = try {
    val json = JSONObject(text)
    when (json.getString("command")) {
        "snapshot" -> PageRequest.Snapshot(json.getInt("id"))
        "dispatch" -> PageRequest.Dispatch(json.getInt("id"), json.getString("envelope"))
        "leave" -> PageRequest.Leave
        "field" -> PageRequest.Field(json.getBoolean("on"))
        "keyboard" -> PageRequest.Keyboard
        else -> null
    }
} catch (_: JSONException) {
    null
}

// What the Host wrote is JSON already, and large: it is not read again here.
fun replyMessage(id: Int, json: String): String = """{"id":$id,"reply":$json}"""

fun eventMessage(event: String, json: String): String = """{"event":"$event","payload":$json}"""
