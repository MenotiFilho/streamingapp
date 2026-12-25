package dev.streamingapp.tv.client

import dev.streamingapp.tv.start.FULL
import dev.streamingapp.tv.start.RECEIVER
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class StageTest {
    private fun stage(
        chosen: String?,
        support: ClientSupport = ClientSupport.RUNS,
        died: Boolean = false,
        up: Boolean = true,
    ) = stage(up, chosen, { support }, died)

    @Test
    fun `Full mode is the client`() {
        assertEquals(Stage.CLIENT, stage(FULL))
    }

    @Test
    fun `Receiver mode, a mode not chosen yet and a Host not up are the app's own views`() {
        assertEquals(Stage.NATIVE, stage(RECEIVER))
        assertEquals(Stage.NATIVE, stage(null))
        assertEquals(Stage.NATIVE, stage(FULL, up = false))
    }

    @Test
    fun `outside Full mode the WebView is not even asked what it is`() {
        for (chosen in listOf(RECEIVER, null)) {
            stage(true, chosen, { error("asked") }, false)
        }
    }

    @Test
    fun `where the client cannot run it is said, and why`() {
        assertEquals(Stage.TOO_OLD, stage(FULL, ClientSupport.TOO_OLD))
        assertEquals(Stage.NO_WEBVIEW, stage(FULL, ClientSupport.NONE))
        assertEquals(Stage.DIED, stage(FULL, died = true))
    }

    @Test
    fun `the native idle screen and controls are not there under the client`() {
        assertTrue(Stage.NATIVE.idle)
        assertTrue(Stage.NATIVE.controls)
        assertFalse(Stage.CLIENT.idle)
        assertFalse(Stage.CLIENT.controls)
        // Told why it cannot run, the TV still plays what a phone sends it.
        for (stage in listOf(Stage.TOO_OLD, Stage.NO_WEBVIEW, Stage.DIED)) {
            assertFalse(stage.idle)
            assertTrue(stage.controls)
        }
    }

    @Test
    fun `a lost renderer is rebuilt once, and not in a loop`() {
        assertTrue(rebuildsClient(lastRebuildAt = null, now = 5_000))
        assertFalse(rebuildsClient(lastRebuildAt = 5_000, now = 6_000))
        assertFalse(rebuildsClient(lastRebuildAt = 5_000, now = 5_000 + 10 * 60_000 - 1))
        assertTrue(rebuildsClient(lastRebuildAt = 5_000, now = 5_000 + 10 * 60_000))
    }
}
