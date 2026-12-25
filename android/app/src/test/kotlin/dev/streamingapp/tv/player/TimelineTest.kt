package dev.streamingapp.tv.player

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class TimelineTest {
    private val timeline = Timeline(
        listOf(Timed(5_000, 8_000, "b"), Timed(1_000, 20_000, "sign"), Timed(10_000, 12_000, "c")),
    )

    @Test
    fun `the lines on screen at a moment, the earlier first`() {
        assertEquals(emptyList<String>(), timeline.at(999))
        assertEquals(listOf("sign"), timeline.at(1_000))
        assertEquals(listOf("sign", "b"), timeline.at(6_000))
        assertEquals(listOf("sign"), timeline.at(8_000))
        assertEquals(listOf("sign", "c"), timeline.at(11_000))
        assertEquals(emptyList<String>(), timeline.at(20_000))
    }

    @Test
    fun `when what is on screen next changes`() {
        assertEquals(1_000L, timeline.nextChange(0))
        assertEquals(8_000L, timeline.nextChange(5_000))
        assertNull(timeline.nextChange(20_000))
    }

    @Test
    fun `an empty one says nothing`() {
        val none = Timeline(emptyList<Timed<String>>())
        assertEquals(emptyList<String>(), none.at(0))
        assertNull(none.nextChange(0))
    }
}
