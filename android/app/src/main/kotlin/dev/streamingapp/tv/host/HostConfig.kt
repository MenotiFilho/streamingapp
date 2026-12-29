package dev.streamingapp.tv.host

import dev.streamingapp.tv.start.FULL
import dev.streamingapp.tv.start.RECEIVER
import org.json.JSONArray
import org.json.JSONObject

/** The modes this app has (ADR-0056 §2). */
val MODES = listOf(FULL, RECEIVER)

/** What `HostBridge.start` is given. */
fun hostConfig(
    dataDir: String,
    localDataDir: String,
    version: String,
    deviceName: String?,
    memoryBytes: Long,
    torrentEngine: String?,
    bootCount: Int? = null,
): String =
    JSONObject()
        .put("dataDir", dataDir)
        .put("localDataDir", localDataDir)
        .put("version", version)
        .put("deviceName", deviceName ?: JSONObject.NULL)
        .put("memoryBytes", memoryBytes)
        .put("torrentEngine", torrentEngine ?: JSONObject.NULL)
        .put("modes", JSONArray(MODES))
        .put("bootCount", bootCount ?: JSONObject.NULL)
        .toString()
