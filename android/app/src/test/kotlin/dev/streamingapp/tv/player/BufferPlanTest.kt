package dev.streamingapp.tv.player

import org.junit.Assert.assertEquals
import org.junit.Test

class BufferPlanTest {
    private val oneGigabyte = 1L shl 30

    @Test
    fun `the Stream buffer is the Host's, bounded in bytes`() {
        assertEquals(BufferPlan(15_000, 60_000, 1_500, 3_000, 48_000_000), bufferPlan(48, 60, oneGigabyte))
    }

    @Test
    fun `untold, it fits the device`() {
        assertEquals(64_000_000, bufferPlan(null, null, oneGigabyte).bytes)
        assertEquals(128_000_000, bufferPlan(null, null, 4 * oneGigabyte).bytes)
    }

    @Test
    fun `the durations stay in the order Media3 demands`() {
        assertEquals(BufferPlan(5_000, 5_000, 1_500, 3_000, 64_000_000), bufferPlan(64, 5, oneGigabyte))
        assertEquals(BufferPlan(3_000, 3_000, 1_500, 3_000, 64_000_000), bufferPlan(64, 0, oneGigabyte))
    }
}
