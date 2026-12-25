package dev.streamingapp.tv.idle

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SnapshotDemandTest {
    private val demand = SnapshotDemand()

    @Test
    fun `nothing is asked while nothing shows it`() {
        assertFalse(demand.published())
        assertTrue(demand.shown(true))
    }

    @Test
    fun `shown again with nothing published, nothing is asked`() {
        demand.shown(true)
        demand.answered()
        assertFalse(demand.shown(false))
        assertFalse(demand.shown(true))
    }

    @Test
    fun `one question at a time, and one more for what moved meanwhile`() {
        assertTrue(demand.shown(true))
        assertFalse(demand.published())
        assertFalse(demand.published())
        assertTrue(demand.answered())
        assertFalse(demand.answered())
        assertTrue(demand.published())
    }
}
