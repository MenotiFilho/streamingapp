package dev.streamingapp.tv.start

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ModeChoiceTest {
    private val both = listOf(FULL, RECEIVER)

    @Test
    fun `asked only with more than one offered and none chosen`() {
        assertTrue(asksMode(both, null))
        assertFalse(asksMode(both, RECEIVER))
        assertFalse(asksMode(listOf(RECEIVER), null))
        assertFalse(asksMode(emptyList(), null))
    }

    @Test
    fun `Receiver mode is suggested under 2 GB, as the system counts it`() {
        // About what a stick sold with 1 GB reports, and one sold with 2.
        assertEquals(RECEIVER, suggestedMode(967_000_000, both))
        assertEquals(FULL, suggestedMode(1_900_000_000, both))
        assertEquals(RECEIVER, suggestedMode(8_000_000_000, listOf(RECEIVER)))
    }

    @Test
    fun `choosing is one Action`() {
        val envelope = JSONObject(setModeEnvelope(RECEIVER))
        assertEquals(2, envelope.getInt("version"))
        assertEquals("set_mode", envelope.getJSONObject("action").getString("type"))
        assertEquals("receiver", envelope.getJSONObject("action").getString("mode"))
    }
}
