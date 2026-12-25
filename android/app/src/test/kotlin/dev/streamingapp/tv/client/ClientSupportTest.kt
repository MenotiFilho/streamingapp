package dev.streamingapp.tv.client

import org.junit.Assert.assertEquals
import org.junit.Test

class ClientSupportTest {
    private fun agent(chrome: String) =
        "Mozilla/5.0 (Linux; Android 9; AFTSS Build/PS7233; wv) AppleWebKit/537.36 " +
            "(KHTML, like Gecko) Version/4.0 Chrome/$chrome Mobile Safari/537.36"

    @Test
    fun `the client runs from the version its build is made for`() {
        assertEquals(ClientSupport.RUNS, clientSupport(agent("111.0.5563.116")))
        assertEquals(ClientSupport.RUNS, clientSupport(agent("138.0.0.0")))
        assertEquals(ClientSupport.TOO_OLD, clientSupport(agent("110.0.5481.153")))
        assertEquals(ClientSupport.TOO_OLD, clientSupport(agent("55.0.2883.91")))
    }

    @Test
    fun `an engine that does not say what it is cannot be counted on`() {
        assertEquals(ClientSupport.TOO_OLD, clientSupport("Mozilla/5.0"))
    }

    @Test
    fun `no WebView installed is said apart`() {
        assertEquals(ClientSupport.NONE, clientSupport(null))
    }
}
