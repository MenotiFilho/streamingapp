package dev.streamingapp.tv.controls

import org.junit.Assert.assertEquals
import org.junit.Test

/** The window's rule (`src/core/seek.ts`). */
class SeekTest {
    @Test
    fun `the step grows with the hold`() {
        assertEquals(
            listOf(10.0, 10.0, 30.0, 60.0, 300.0),
            listOf(0, 6, 7, 16, 38).map(::heldSeekStep),
        )
    }

    @Test
    fun `a hold stops at the start, and short of the end`() {
        assertEquals(0.0, heldSeekTarget(4.0, -1, 0, 100.0), 0.0)
        assertEquals(100.0, heldSeekTarget(95.0, 1, 0, 100.0), 0.0)
        assertEquals(70.0, heldSeekTarget(65.0, 1, 1, 100.0), 0.0)
        assertEquals(95.0, heldSeekTarget(95.0, 1, 1, 100.0), 0.0)
    }
}
