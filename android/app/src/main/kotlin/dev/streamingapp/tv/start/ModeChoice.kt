package dev.streamingapp.tv.start

import org.json.JSONObject

/** The Host's words for the two modes. */
const val FULL = "full"
const val RECEIVER = "receiver"

/**
 * Below this a device was sold with under 2 GB: a system reports less than the
 * device holds (the Host's own line, `DeviceLimits`).
 */
private const val SMALL_BELOW_BYTES = 1_500_000_000L

/** The version of the Host's Action wire form (`ACTION_VERSION`). */
private const val ACTION_VERSION = 2

fun asksMode(offered: List<String>, chosen: String?): Boolean = offered.size > 1 && chosen == null

fun suggestedMode(memoryBytes: Long, offered: List<String>): String =
    if (memoryBytes < SMALL_BELOW_BYTES || FULL !in offered) RECEIVER else FULL

fun setModeEnvelope(mode: String): String = JSONObject()
    .put("version", ACTION_VERSION)
    .put("action", JSONObject().put("type", "set_mode").put("mode", mode))
    .toString()
