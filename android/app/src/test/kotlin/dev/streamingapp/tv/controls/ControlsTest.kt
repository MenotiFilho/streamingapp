package dev.streamingapp.tv.controls

import dev.streamingapp.tv.player.PlayState
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ControlsTest {
    private val sent = mutableListOf<TvAction>()
    private val controls = Controls { sent += it }
    private var now = 1_000L

    private val film = Playing(
        state = PlayState.PLAYING,
        title = "A Film",
        position = 100.0,
        duration = 1000.0,
        tracks = listOf(
            TvTrack(1, false, language = "en", selected = true),
            TvTrack(2, false, language = "pt"),
            TvTrack(3, true, language = "en"),
            TvTrack(4, true, language = "pt", selected = true),
        ),
    )
    private val series = film.copy(episode = true)

    private fun at(state: PlayState, position: Double? = 100.0, open: Long = 1, stalled: Boolean = false) =
        controls.signal(Signal(open, state, position, 1000.0, 200.0, stalled), now)

    private fun play(playing: Playing = film) {
        controls.snapshot(playing, now)
        at(playing.state, playing.position)
    }

    private fun press(key: Key): Boolean {
        val down = controls.down(key, 0, now)
        val up = controls.up(key, false, now)
        assertEquals("$key down and up", down, up)
        return down
    }

    private fun pass(ms: Long) {
        val end = now + ms
        while (now < end) {
            now += 20
            controls.tick(now)
        }
    }

    private fun screen() = controls.screen(now)

    private fun ended(autoplay: Autoplay?) {
        play(series)
        controls.snapshot(series.copy(state = PlayState.ENDED, autoplay = autoplay), now)
        at(PlayState.ENDED, 1000.0)
    }

    private val countdown = Autoplay.Countdown("S1 E2", 10.0, 10.0)
    private val still = Autoplay.StillWatching("S1 E2")

    // The app was left.

    @Test
    fun `a play key just after the app was left and shown again does not step to the next episode`() {
        ended(countdown)
        controls.left()
        press(Key.PLAY)
        press(Key.PLAY_PAUSE)
        press(Key.OK)
        assertEquals(emptyList<TvAction>(), sent)
    }

    @Test
    fun `what Autoplay still asks is answered again once it is read again`() {
        ended(still)
        controls.left()
        controls.snapshot(series.copy(state = PlayState.ENDED, autoplay = still), now)
        press(Key.OK)
        assertEquals(listOf(TvAction.NEXT_EPISODE), sent)
    }

    // Hold and resume.

    @Test
    fun `OK and Play-Pause hold and resume`() {
        play()
        press(Key.OK)
        at(PlayState.PAUSED)
        press(Key.PLAY_PAUSE)
        assertEquals(listOf(TvAction.setPaused(true), TvAction.setPaused(false)), sent)
    }

    @Test
    fun `a second press before the Player has said undoes the first`() {
        play()
        press(Key.OK)
        press(Key.OK)
        assertEquals(listOf(TvAction.setPaused(true), TvAction.setPaused(false)), sent)
    }

    @Test
    fun `the media keys say what they do`() {
        play()
        press(Key.PLAY)
        press(Key.PAUSE)
        press(Key.STOP)
        assertEquals(listOf(TvAction.setPaused(false), TvAction.setPaused(true), TvAction.STOP), sent)
    }

    @Test
    fun `next and previous step episodes, or a film's chapters`() {
        play(series)
        press(Key.NEXT)
        press(Key.PREVIOUS)
        play(film.copy(chapters = true))
        press(Key.NEXT)
        press(Key.PREVIOUS)
        play(film)
        press(Key.NEXT)
        assertEquals(
            listOf(TvAction.NEXT_EPISODE, TvAction.PREVIOUS_EPISODE, TvAction.NEXT_CHAPTER, TvAction.PREVIOUS_CHAPTER),
            sent,
        )
    }

    // Seeking.

    @Test
    fun `a press is ten seconds, sent when let go`() {
        play()
        controls.down(Key.RIGHT, 0, now)
        assertTrue(sent.isEmpty())
        assertEquals(110.0, screen().bar?.position)
        controls.up(Key.RIGHT, false, now)
        assertEquals(listOf(TvAction.seekTo(110.0)), sent)
    }

    @Test
    fun `a hold moves the target and sends one seek, on release`() {
        play()
        controls.down(Key.RIGHT, 0, now)
        repeat(20) { controls.down(Key.RIGHT, it + 1, now) }
        assertEquals("the system's repeats count for nothing", 110.0, screen().bar?.position)
        pass(2_000)
        assertTrue(sent.isEmpty())
        val target = screen().bar!!.position!!
        assertTrue(target > 200.0)
        controls.up(Key.RIGHT, false, now)
        assertEquals(listOf(TvAction.seekTo(target)), sent)
        pass(5_000)
        assertEquals("nothing runs on after release", 1, sent.size)
    }

    @Test
    fun `presses add up before the Player has moved`() {
        play()
        press(Key.RIGHT)
        at(PlayState.PLAYING, 100.0)
        press(Key.RIGHT)
        press(Key.FAST_FORWARD)
        press(Key.REWIND)
        assertEquals(listOf(110.0, 120.0, 130.0, 120.0).map(TvAction::seekTo), sent)
    }

    @Test
    fun `the Player's position takes over once the seek is answered and reached`() {
        play()
        press(Key.RIGHT)
        controls.answered(sent.last(), false, now)
        at(PlayState.PLAYING, 110.5)
        assertEquals(110.5, screen().bar?.position)
    }

    @Test
    fun `a hold that is canceled, dropped or outlived by its Stream seeks nothing`() {
        play()
        controls.down(Key.LEFT, 0, now)
        controls.up(Key.LEFT, true, now)
        controls.down(Key.LEFT, 0, now)
        controls.drop()
        controls.up(Key.LEFT, false, now)
        controls.down(Key.LEFT, 0, now)
        at(PlayState.OPENING, null, open = 2)
        controls.up(Key.LEFT, false, now)
        assertTrue(sent.isEmpty())
    }

    @Test
    fun `turning round starts again at ten seconds from where the hold was`() {
        play()
        controls.down(Key.RIGHT, 0, now)
        controls.down(Key.LEFT, 0, now)
        assertEquals(100.0, screen().bar?.position)
        controls.up(Key.RIGHT, false, now)
        assertTrue(sent.isEmpty())
        controls.up(Key.LEFT, false, now)
        assertEquals(listOf(TvAction.seekTo(100.0)), sent)
    }

    // The bar.

    @Test
    fun `the bar comes on a key and goes by itself while playing`() {
        play()
        assertNull(screen().bar)
        assertFalse(controls.wantsSnapshot(now))
        press(Key.RIGHT)
        controls.answered(sent.last(), false, now)
        at(PlayState.PLAYING, 110.0)
        assertNotNull(screen().bar)
        assertTrue(controls.wantsSnapshot(now))
        pass(6_000)
        assertNull(screen().bar)
    }

    @Test
    fun `it stays while paused, however the pause came, and says so`() {
        play()
        at(PlayState.PAUSED)
        pass(60_000)
        assertEquals("Paused", screen().bar?.status)
        at(PlayState.PLAYING)
        pass(6_000)
        assertNull(screen().bar)
    }

    @Test
    fun `it shows a Stream opening, and one Stalled for a second`() {
        play()
        at(PlayState.OPENING, null, open = 2)
        assertEquals("Opening…", screen().bar?.status)
        at(PlayState.PLAYING, open = 2)
        pass(6_000)
        at(PlayState.PLAYING, open = 2, stalled = true)
        assertNull(screen().bar)
        pass(1_100)
        assertEquals("Waiting for the Stream…", screen().bar?.status)
        at(PlayState.PLAYING, open = 2)
        pass(6_000)
        assertNull(screen().bar)
    }

    @Test
    fun `while the Player is on a Stream, a Snapshot behind it moves nothing`() {
        play()
        at(PlayState.PAUSED)
        controls.snapshot(film, now)
        assertEquals("Paused", screen().bar?.status)
        press(Key.OK)
        assertEquals(listOf(TvAction.setPaused(false)), sent)
    }

    // The panel.

    @Test
    fun `Up or Down opens the panel on the audio Track that plays`() {
        play()
        press(Key.DOWN)
        val panel = screen().panel!!
        assertNull(screen().bar)
        assertEquals(listOf(true, false), panel.audio.rows.map { it.focused })
        assertEquals(listOf(false, false, true), panel.subtitles.rows.map { it.chosen })
    }

    @Test
    fun `the panel is walked and picked from, and stays open`() {
        play()
        press(Key.UP)
        press(Key.DOWN)
        press(Key.OK)
        press(Key.RIGHT)
        assertEquals("on the subtitle that is on", true, screen().panel!!.subtitles.rows[2].focused)
        press(Key.UP)
        press(Key.UP)
        press(Key.UP)
        press(Key.OK)
        assertEquals(listOf(TvAction.audioTrack(2), TvAction.subtitleTrack(null)), sent)
        assertNotNull(screen().panel)
    }

    @Test
    fun `a long list shows the rows around focus`() {
        play(film.copy(tracks = (1..20).map { TvTrack(it, true, title = "Sub $it") }))
        press(Key.DOWN)
        repeat(30) { press(Key.DOWN) }
        val column = screen().panel!!.subtitles
        assertTrue(column.above)
        assertFalse(column.below)
        assertEquals("Sub 20", column.rows.single { it.focused }.name.title)
        assertTrue(column.rows.size <= 7)
    }

    @Test
    fun `focus stays on a Track that is still there when the list changes`() {
        play()
        press(Key.DOWN)
        press(Key.DOWN)
        controls.snapshot(film.copy(tracks = film.tracks.reversed()), now)
        press(Key.OK)
        controls.snapshot(film.copy(tracks = emptyList()), now)
        assertEquals("focus is never lost", 1, screen().panel!!.subtitles.rows.count { it.focused })
        assertEquals(listOf(TvAction.audioTrack(2)), sent)
    }

    // Back.

    @Test
    fun `Back closes the panel, then asks, and goes on watching`() {
        play()
        press(Key.DOWN)
        assertTrue(press(Key.BACK))
        assertNull(screen().panel)
        assertNull(screen().card)
        press(Key.BACK)
        assertEquals(0, screen().card?.focused)
        press(Key.BACK)
        assertNull(screen().card)
        press(Key.BACK)
        press(Key.OK)
        assertNull(screen().card)
        assertTrue(sent.isEmpty())
    }

    @Test
    fun `asked before leaving, Stop stops`() {
        play()
        press(Key.BACK)
        press(Key.RIGHT)
        press(Key.OK)
        assertEquals(listOf(TvAction.STOP), sent)
        assertNull(screen().card)
    }

    @Test
    fun `with nothing playing, keys are Android's`() {
        assertFalse(press(Key.BACK))
        play()
        at(PlayState.IDLE, null)
        assertFalse(press(Key.BACK))
        assertFalse(press(Key.OK))
        assertTrue(sent.isEmpty())
        assertTrue("a failure or a resume is heard of", controls.wantsSnapshot(now))
    }

    @Test
    fun `a Stream released while paused still resumes`() {
        play(film.copy(state = PlayState.PAUSED))
        at(PlayState.IDLE, null)
        controls.snapshot(film.copy(state = PlayState.PAUSED), now)
        press(Key.OK)
        assertEquals(listOf(TvAction.setPaused(false)), sent)
    }

    // Autoplay.

    @Test
    fun `the countdown starts on Cancel, runs by the clock, and is answered`() {
        ended(countdown)
        assertEquals(1, screen().card?.focused)
        assertNull(screen().bar)
        assertEquals("Up next in 10", screen().card?.overline)
        pass(3_000)
        assertEquals("Up next in 7", screen().card?.overline)
        press(Key.OK)
        press(Key.LEFT)
        press(Key.OK)
        assertEquals(listOf(TvAction.CANCEL_AUTOPLAY, TvAction.NEXT_EPISODE), sent)
    }

    @Test
    fun `Back cancels the countdown, and the next one asks`() {
        ended(countdown)
        press(Key.BACK)
        assertEquals(listOf(TvAction.CANCEL_AUTOPLAY), sent)
        controls.snapshot(series.copy(state = PlayState.ENDED), now)
        assertNotNull(screen().bar)
        press(Key.BACK)
        assertEquals("Stop watching?", screen().card?.title)
    }

    @Test
    fun `a card takes over from the panel`() {
        play(series)
        press(Key.DOWN)
        controls.snapshot(series.copy(state = PlayState.ENDED, autoplay = countdown), now)
        at(PlayState.ENDED)
        assertNull(screen().panel)
        assertNotNull(screen().card)
    }

    @Test
    fun `Still watching goes on or stops`() {
        ended(still)
        assertEquals("Still watching?", screen().card?.title)
        assertEquals(0, screen().card?.focused)
        press(Key.OK)
        press(Key.RIGHT)
        press(Key.OK)
        assertEquals(listOf(TvAction.NEXT_EPISODE, TvAction.STOP), sent)
    }

    @Test
    fun `Back on Still watching asks, and staying returns to it`() {
        ended(still)
        press(Key.BACK)
        assertEquals("Stop watching?", screen().card?.title)
        press(Key.BACK)
        assertEquals("Still watching?", screen().card?.title)
    }

    @Test
    fun `no Stream for the next episode is said on the bar`() {
        ended(Autoplay.NoStream("None fits."))
        assertNull(screen().card)
        assertEquals("No Stream for the next episode. None fits.", screen().bar?.status)
    }

    // Failure.

    private fun failed(words: String = "The Stream could not be played.") {
        controls.snapshot(Playing(state = PlayState.IDLE, failure = words), now)
    }

    @Test
    fun `a failure is said until a key`() {
        failed()
        at(PlayState.IDLE, null)
        pass(60_000)
        assertEquals("The Stream could not be played.", screen().failure)
        assertTrue(press(Key.BACK))
        assertNull(screen().failure)
        failed()
        assertNull("the same one is not said again", screen().failure)
        assertFalse(press(Key.BACK))
        assertTrue(sent.isEmpty())
    }

    @Test
    fun `or until the next Stream, whose own failure is said again`() {
        failed()
        at(PlayState.OPENING, null, open = 2)
        assertNull(screen().failure)
        at(PlayState.IDLE, null, open = 2)
        failed()
        assertNotNull(screen().failure)
    }

    @Test
    fun `a refused episode step is said for a while`() {
        play(series)
        at(PlayState.PAUSED)
        press(Key.NEXT)
        controls.answered(TvAction.NEXT_EPISODE, true, now)
        assertEquals("That could not be done.", screen().bar?.status)
        pass(6_000)
        assertEquals("Paused", screen().bar?.status)
    }
}
