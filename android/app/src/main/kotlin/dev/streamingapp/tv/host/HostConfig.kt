package dev.streamingapp.tv.host

import org.json.JSONObject

/** What `HostBridge.start` is given. */
fun hostConfig(
    dataDir: String,
    localDataDir: String,
    version: String,
    deviceName: String?,
    memoryBytes: Long,
    torrentEngine: String?,
): String =
    JSONObject()
        .put("dataDir", dataDir)
        .put("localDataDir", localDataDir)
        .put("version", version)
        .put("deviceName", deviceName ?: JSONObject.NULL)
        .put("memoryBytes", memoryBytes)
        .put("torrentEngine", torrentEngine ?: JSONObject.NULL)
        .toString()
