package dev.streamingapp.tv.client

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class PageMessagesTest {
    @Test
    fun `the page asks for the Snapshot, sends an Action, or asks to be left`() {
        assertEquals(PageRequest.Snapshot(1), pageRequest("""{"id":1,"command":"snapshot"}"""))
        assertEquals(
            PageRequest.Dispatch(2, """{"version":2,"action":{"type":"library"}}"""),
            pageRequest(
                """{"id":2,"command":"dispatch","envelope":"{\"version\":2,\"action\":{\"type\":\"library\"}}"}""",
            ),
        )
        assertEquals(PageRequest.Leave, pageRequest("""{"command":"leave"}"""))
    }

    @Test
    fun `what is none of these is not acted on`() {
        for (text in listOf("", "x", "{}", """{"command":"export_data","id":1}""", """{"command":"snapshot"}""", """{"id":1,"command":"dispatch"}""")) {
            assertNull(text, pageRequest(text))
        }
    }

    @Test
    fun `a reply and an event carry what the Host wrote, under the request's id or its name`() {
        val reply = JSONObject(replyMessage(7, """{"snapshots":[],"answer":null}"""))
        assertEquals(7, reply.getInt("id"))
        assertEquals(0, reply.getJSONObject("reply").getJSONArray("snapshots").length())

        val event = JSONObject(eventMessage(SNAPSHOT_EVENT, """{"revision":3}"""))
        assertEquals("host://snapshot", event.getString("event"))
        assertEquals(3, event.getJSONObject("payload").getInt("revision"))
        assertEquals("host://revision", REVISION_EVENT)
    }

    @Test
    fun `the page says when a text field has the focus, and asks for the keyboard`() {
        assertEquals(PageRequest.Field(true), pageRequest("""{"command":"field","on":true}"""))
        assertEquals(PageRequest.Field(false), pageRequest("""{"command":"field","on":false}"""))
        assertEquals(PageRequest.Keyboard, pageRequest("""{"command":"keyboard"}"""))
    }
}
