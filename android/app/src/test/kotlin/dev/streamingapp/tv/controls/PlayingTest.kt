package dev.streamingapp.tv.controls

import dev.streamingapp.tv.player.PlayState
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class PlayingTest {
    private val snapshot = """
        {"playback":{"state":"playing","failure":null,
          "nowPlaying":{"video":{"type":"series","id":"tt1:1:1"},"addon":"a","name":"1080p","filename":"file.mkv"},
          "episode":{"season":1,"episode":1},"position":61.5,"duration":2700,
          "buffered":{"start":60,"end":360},"stalled":true,
          "tracks":[{"id":2,"kind":"subtitle","language":"en","title":null,"codec":"subrip","embedded":false,
                     "selected":true,"default":false,"forced":true,"hearingImpaired":false}],
          "chapters":[{"index":0,"title":null,"time":0}],"autoplay":null},
         "watchProgress":[{"video":{"id":"tt1:1:1","name":"First"},"title":{"name":"A Series"}}]}
    """

    @Test
    fun `the Title and the episode come from the Video's progress`() {
        assertEquals(
            Playing(
                state = PlayState.PLAYING,
                title = "A Series",
                subtitle = "S1 E1 · First",
                episode = true,
                chapters = true,
                position = 61.5,
                duration = 2700.0,
                bufferedEnd = 360.0,
                tracks = listOf(
                    TvTrack(
                        id = 2, subtitle = true, language = "en", codec = "subrip",
                        embedded = false, selected = true, forced = true,
                    ),
                ),
            ),
            playing(snapshot),
        )
    }

    @Test
    fun `with no progress yet, the Stream names itself`() {
        val bare = JSONObject(snapshot).apply { put("watchProgress", org.json.JSONArray()) }
        assertEquals("file.mkv", playing(bare.toString())?.title)
        assertEquals("S1 E1", playing(bare.toString())?.subtitle)
    }

    @Test
    fun `Autoplay, in each of its phases`() {
        fun phase(words: String) = playing(
            """{"playback":{"state":"ended","autoplay":{"next":{"episode":{"season":1,"episode":2},"name":"Second"},$words}}}""",
        )?.autoplay

        assertEquals(
            Autoplay.Countdown("S1 E2 · Second", 7.5, 10.0),
            phase(""""phase":"countdown","remaining":7.5,"duration":10"""),
        )
        assertEquals(Autoplay.StillWatching("S1 E2 · Second"), phase(""""phase":"unattended_limit""""))
        assertEquals(Autoplay.NoStream("none"), phase(""""phase":"no_stream","detail":"none""""))
    }

    @Test
    fun `no Snapshot, nothing`() {
        assertNull(playing(""))
    }

    @Test
    fun `a report says what the Player is doing`() {
        assertEquals(
            Signal(3, PlayState.PAUSED, 5.0, 100.0, 40.0, false),
            signal("""{"open":3,"state":"paused","position":5,"duration":100,"buffered":{"start":5,"end":40},"stalled":false}"""),
        )
        assertEquals(Signal(3, PlayState.IDLE), signal("""{"open":3,"state":"idle"}"""))
        assertNull(signal("not a report"))
    }

    @Test
    fun `an Action travels in the Host's envelope, a null Track and all`() {
        val off = JSONObject(TvAction.subtitleTrack(null).envelope())
        assertEquals(2, off.getInt("version"))
        assertEquals("set_subtitle_track", off.getJSONObject("action").getString("type"))
        assertEquals(true, off.getJSONObject("action").has("track") && off.getJSONObject("action").isNull("track"))
        val seek = JSONObject(TvAction.seekTo(12.5).envelope()).getJSONObject("action").getJSONObject("target")
        assertEquals("to", seek.getString("kind"))
        assertEquals(12.5, seek.getDouble("seconds"), 0.0)
    }
}
