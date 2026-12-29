package dev.streamingapp.tv.host

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class HostConfigTest {
    @Test
    fun `the Host is told where to keep things and what the device has`() {
        val json = JSONObject(hostConfig("/d", "/l", "1.2.3", "Living room", 1_000_000_000, "/n/engine.so"))
        assertEquals("/d", json.getString("dataDir"))
        assertEquals("/l", json.getString("localDataDir"))
        assertEquals("1.2.3", json.getString("version"))
        assertEquals("Living room", json.getString("deviceName"))
        assertEquals(1_000_000_000L, json.getLong("memoryBytes"))
        assertEquals("/n/engine.so", json.getString("torrentEngine"))
    }

    @Test
    fun `a device with no name says null`() {
        val json = JSONObject(hostConfig("/d", "/l", "1", null, 1, null))
        assertTrue(json.has("deviceName") && json.isNull("deviceName"))
    }

    @Test
    fun `an app with no Torrent engine says null`() {
        val json = JSONObject(hostConfig("/d", "/l", "1", null, 1, null))
        assertTrue(json.has("torrentEngine") && json.isNull("torrentEngine"))
    }

    @Test
    fun `the Host is told how many times the device has started, where Android says`() {
        val counted = JSONObject(hostConfig("/d", "/l", "1", null, 1, null, bootCount = 7))
        assertEquals(7, counted.getInt("bootCount"))
        val unknown = JSONObject(hostConfig("/d", "/l", "1", null, 1, null))
        assertTrue(unknown.has("bootCount") && unknown.isNull("bootCount"))
    }

    @Test
    fun `the Host is told which modes the app has`() {
        val modes = JSONObject(hostConfig("/d", "/l", "1", null, 1, null)).getJSONArray("modes")
        assertEquals("""["full","receiver"]""", modes.toString())
    }
}
