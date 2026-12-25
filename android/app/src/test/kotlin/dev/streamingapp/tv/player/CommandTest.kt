package dev.streamingapp.tv.player

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Test

class CommandTest {
    private fun read(json: String) = parseCommand(json)

    @Test
    fun `an open carries its number, address and start`() {
        assertEquals(
            Command.Open(3, "http://host/a.mkv", 12.5),
            read("""{"do":"open","open":3,"url":"http://host/a.mkv","start":12.5}"""),
        )
        assertEquals(
            Command.Open(4, "http://host/a.mkv", null),
            read("""{"do":"open","open":4,"url":"http://host/a.mkv","start":null}"""),
        )
    }

    @Test
    fun `an open never spells its address`() {
        assertFalse(Command.Open(1, "http://secret/x", null).toString().contains("secret"))
    }

    @Test
    fun `the controls`() {
        assertEquals(Command.Stop(2), read("""{"do":"stop","open":2}"""))
        assertEquals(Command.Pause(true), read("""{"do":"pause","on":true}"""))
        assertEquals(Command.SeekTo(10.0), read("""{"do":"seek_to","seconds":10}"""))
        assertEquals(Command.SeekBy(-5.0), read("""{"do":"seek_by","seconds":-5}"""))
        assertEquals(Command.AudioTrack(2), read("""{"do":"audio_track","id":2}"""))
        assertEquals(Command.SubtitleTrack(3), read("""{"do":"subtitle_track","id":3}"""))
        assertEquals(Command.SubtitleTrack(null), read("""{"do":"subtitle_track","id":null}"""))
        assertEquals(Command.SubtitleDelay(-1.0), read("""{"do":"subtitle_delay","seconds":-1}"""))
        assertEquals(Command.Speed(1.5), read("""{"do":"speed","rate":1.5}"""))
        assertEquals(Command.Volume(130.0), read("""{"do":"volume","level":130}"""))
        assertEquals(Command.Muted(true), read("""{"do":"muted","on":true}"""))
    }

    @Test
    fun `a chapter step is spelled as the Host spells it`() {
        assertEquals(Command.Chapter(ChapterStep.Next), read("""{"do":"chapter","to":{"kind":"next"}}"""))
        assertEquals(Command.Chapter(ChapterStep.Previous), read("""{"do":"chapter","to":{"kind":"previous"}}"""))
        assertEquals(Command.Chapter(ChapterStep.At(3)), read("""{"do":"chapter","to":{"kind":"at","index":3}}"""))
    }

    @Test
    fun `the picture and the preferences`() {
        assertEquals(
            Command.Crop(Rectangle(1920, 800, 0, 140)),
            read("""{"do":"crop","rectangle":{"width":1920,"height":800,"x":0,"y":140}}"""),
        )
        assertEquals(Command.Crop(null), read("""{"do":"crop","rectangle":null}"""))
        assertEquals(Command.Aspect(2.35), read("""{"do":"aspect","ratio":2.35}"""))
        assertEquals(Command.Aspect(null), read("""{"do":"aspect","ratio":null}"""))
        assertEquals(
            Command.SubtitleLanguages(listOf("pt-BR", "en")),
            read("""{"do":"subtitle_languages","languages":["pt-BR","en"]}"""),
        )
        assertEquals(Command.AudioLanguages(emptyList()), read("""{"do":"audio_languages","languages":[]}"""))
        assertEquals(Command.StreamBuffer(64, 60), read("""{"do":"stream_buffer","megabytes":64,"seconds":60}"""))
    }

    @Test
    fun `how subtitles are drawn`() {
        assertEquals(Command.SubtitleColor("#FFCC00"), read("""{"do":"subtitle_color","color":"#FFCC00"}"""))
        assertEquals(Command.SubtitleScale(1.25), read("""{"do":"subtitle_scale","scale":1.25}"""))
        assertEquals(Command.PictureCovered(0.2), read("""{"do":"picture_covered","bottom":0.2}"""))
    }

    @Test
    fun `an added subtitle carries its address, title and language`() {
        assertEquals(
            Command.AddSubtitle("http://host/a.srt", "id-1", "pob"),
            read("""{"do":"add_subtitle","url":"http://host/a.srt","title":"id-1","language":"pob"}"""),
        )
        assertEquals(
            Command.AddSubtitle("http://host/a.srt", null, null),
            read("""{"do":"add_subtitle","url":"http://host/a.srt","title":null,"language":null}"""),
        )
        assertFalse(Command.AddSubtitle("http://secret/x", null, null).toString().contains("secret"))
    }

    @Test
    fun `what cannot be read is ignored`() {
        assertNull(read("""{"do":"dance"}"""))
        assertNull(read("""{"do":"seek_to"}"""))
        assertNull(read("""{"do":"open","open":1}"""))
        assertNull(read("""not json"""))
        assertNull(read("""{"do":"chapter","to":{"kind":"last"}}"""))
    }
}
