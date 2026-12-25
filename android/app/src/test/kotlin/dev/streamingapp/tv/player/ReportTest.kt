package dev.streamingapp.tv.player

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class ReportTest {
    /** Comparable: android.jar's org.json, which the tests compile against, has no equality. */
    private fun plain(value: Any): Any = when (value) {
        is JSONObject -> value.keys().asSequence().associateWith { plain(value.get(it)) }
        is JSONArray -> List(value.length()) { plain(value.get(it)) }
        is Number -> value.toDouble()
        else -> value.toString()
    }

    private fun read(report: Report) = JSONObject(report.toJson())

    @Test
    fun `an open not yet loaded says little, and its Tracks are unknown`() {
        val json = read(Report(open = 3, state = PlayState.OPENING))
        assertEquals(3L, json.getLong("open"))
        assertEquals("opening", json.getString("state"))
        assertTrue(json.isNull("tracks"))
        assertTrue(json.isNull("position"))
        assertTrue(json.isNull("failure"))
        assertEquals(0, json.getJSONArray("chapters").length())
    }

    @Test
    fun `everything known is told in the contract's words`() {
        val track = PlayerTrack(
            TrackRef("g", 0), TrackKind.SUBTITLE, true,
            language = "pt", title = "Full", codec = "text/x-ssa", selected = true, forced = true,
        )
        val json = read(
            Report(
                open = 1, state = PlayState.PLAYING, position = 10.0, duration = 100.0, bufferedEnd = 40.0,
                stalled = true, tracks = listOf(HostTrack(2, track)),
                chapters = listOf(ChapterMark(0.0, "Intro")), chapter = 0,
                speed = 1.5, sound = Sound(80.0, muted = true), subtitleDelay = -1.0,
                crop = Rectangle(1920, 800, 0, 140), aspect = 2.35, resolution = Size(1920, 1080),
                bitrate = 5_000_000, droppedFrames = 4, decoder = "OMX.x",
            ),
        )
        val expected = JSONObject(
            """{"open":1,"state":"playing","position":10.0,"duration":100.0,"buffered":{"start":10.0,"end":40.0},
            "stalled":true,
            "tracks":[{"id":2,"kind":"subtitle","language":"pt","title":"Full","codec":"text/x-ssa","embedded":true,
              "selected":true,"default":false,"forced":true,"hearingImpaired":false}],
            "chapters":[{"index":0,"title":"Intro","time":0.0}],"chapter":0,
            "speed":1.5,"volume":80.0,"muted":true,"subtitleDelay":-1.0,
            "crop":{"width":1920,"height":800,"x":0,"y":140},"aspect":2.35,
            "resolution":{"width":1920,"height":1080},
            "statistics":{"bitrate":5000000,"droppedFrames":4,"hardwareDecode":"OMX.x"}}""",
        )
        assertEquals(plain(expected), plain(json))
    }

    @Test
    fun `an added Track is told as not embedded`() {
        val track = PlayerTrack(TrackRef("", 4), TrackKind.SUBTITLE, true, embedded = false)
        val json = read(Report(open = 1, state = PlayState.PLAYING, tracks = listOf(HostTrack(4, track))))
        assertEquals(false, json.getJSONArray("tracks").getJSONObject(0).getBoolean("embedded"))
    }

    @Test
    fun `a failure is told in its words`() {
        val json = read(Report(open = 2, state = PlayState.IDLE, failure = "no"))
        assertEquals("idle", json.getString("state"))
        assertEquals("no", json.getString("failure"))
    }
}
