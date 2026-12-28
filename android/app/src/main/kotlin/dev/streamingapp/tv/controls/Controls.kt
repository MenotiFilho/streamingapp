package dev.streamingapp.tv.controls

import dev.streamingapp.tv.player.PlayState
import kotlin.math.abs
import kotlin.math.ceil

/**
 * What the physical remote does during playback (ADR-0056 §4), and what stands
 * over the video. Focus is kept here, never by Android's focus search.
 * Every method takes the time, in milliseconds of a clock that only goes on.
 */
class Controls(private val send: (TvAction) -> Unit) {
    /** A direction held: the target moves and nothing is sent until it is let go. */
    private class Hold(val key: Key, val direction: Int, var target: Double, var nextAt: Long) {
        var repeats = 0
    }

    /** What was asked of the Player and is shown until it says so itself. */
    private class Asked<T>(val value: T, var until: Long = Long.MAX_VALUE)

    /** A column's focus: by what it is on, and by place when that is gone. */
    private data class Spot(val id: Int, val index: Int)

    private class Focus(var onSubtitles: Boolean, var audio: Spot, var subtitle: Spot)

    private var playing = Playing()
    private var readAt = 0L
    private var state = PlayState.IDLE
    private var open = 0L
    private var reported = PlayState.IDLE
    private var position: Double? = null
    private var duration: Double? = null
    private var bufferedEnd: Double? = null
    private var stalledSince: Long? = null

    private var shownUntil = 0L
    private var refusedUntil = 0L
    private var hold: Hold? = null
    private var sought: Asked<Double>? = null
    private var paused: Asked<Boolean>? = null
    private var panel: Focus? = null

    /** The focused answer to "Stop watching?", or null when it is not asked. */
    private var leaving: Int? = null
    private var autoplayFocus = 0
    private var autoplayShown: Class<out Autoplay>? = null
    private var dismissed: String? = null

    /** Keys taken on the way down: their way up is taken too. */
    private val taken = mutableSetOf<Key>()

    fun signal(signal: Signal, now: Long) {
        if (signal.state != PlayState.IDLE && signal.open != open) {
            open = signal.open
            hold = null
            sought = null
            paused = null
            panel = null
            leaving = null
            refusedUntil = 0
            // What the last Stream's end asked is not this one's.
            playing = playing.copy(autoplay = null)
        }
        reported = signal.state
        position = signal.position
        duration = signal.duration
        bufferedEnd = signal.bufferedEnd
        become(signal.state, now)
        stalledSince = if (signal.stalled && state == PlayState.PLAYING) stalledSince ?: now else null
        settle(now)
    }

    fun snapshot(playing: Playing, now: Long) {
        this.playing = playing
        readAt = now
        if (playing.failure == null) dismissed = null
        // The Player's own word is fresher, but it has none before it opens and
        // for a torrent released while paused.
        if (reported == PlayState.IDLE) become(playing.state, now)
        if (state != PlayState.IDLE) {
            position = position ?: playing.position
            duration = duration ?: playing.duration
            bufferedEnd = bufferedEnd ?: playing.bufferedEnd
        }
        settle(now)
    }

    /** False when the key is Android's to act on. */
    fun down(key: Key, repeat: Int, now: Long): Boolean {
        settle(now)
        if (repeat > 0) {
            // A held seek goes by its own clock; a long list is walked by the system's repeats.
            if (key in taken && panel != null && (key == Key.UP || key == Key.DOWN)) walk(key)
            return key in taken
        }
        val handled = press(key, now)
        if (handled) taken += key else taken -= key
        return handled
    }

    fun up(key: Key, canceled: Boolean, now: Long): Boolean {
        if (!taken.remove(key)) return false
        val held = hold?.takeIf { it.key == key } ?: return true
        hold = null
        if (!canceled) {
            sought = Asked(held.target)
            shownUntil = now + SHOWN_MS
            send(TvAction.seekTo(held.target))
        }
        return true
    }

    /** Time passed. */
    fun tick(now: Long) {
        val held = hold
        val length = duration
        if (held != null && length != null && now >= held.nextAt) {
            held.repeats++
            held.target = heldSeekTarget(held.target, held.direction, held.repeats, length)
            // One step for each look: a busy screen makes no burst of them.
            held.nextAt = maxOf(held.nextAt + REPEAT_EVERY_MS, now)
        }
        settle(now)
    }

    /** The screen is no longer the one being looked at. */
    fun drop() {
        hold = null
    }

    /**
     * The app was left, which cancels Autoplay: what it asked is forgotten until
     * read again, so that no first key back answers a card that is gone.
     */
    fun left() {
        drop()
        playing = playing.copy(autoplay = null)
    }

    /** [action] came back from the Host, refused or not. */
    fun answered(action: TvAction, refused: Boolean, now: Long) {
        sought?.takeIf { action == TvAction.seekTo(it.value) }?.let {
            if (refused) sought = null else it.until = now + BELIEVED_MS
        }
        paused?.takeIf { action == TvAction.setPaused(it.value) }?.let {
            if (refused) paused = null else it.until = now + BELIEVED_MS
        }
        if (refused && action.opens) refusedUntil = now + SHOWN_MS
    }

    fun screen(now: Long): Screen {
        failure()?.let { return Screen(failure = it) }
        if (state == PlayState.IDLE) return Screen()
        card(now)?.let { return Screen(card = it) }
        panel?.let { return Screen(panel = panel(it)) }
        return Screen(bar = if (barShown(now)) bar(now) else null)
    }

    /** Whether what is shown, or could appear, comes from a Snapshot. */
    fun wantsSnapshot(now: Long): Boolean = state != PlayState.PLAYING || screen(now) != Screen()

    private fun become(next: PlayState, now: Long) {
        if (next == state) return
        // The bar a pause or an opening held goes by itself from here.
        if (next == PlayState.PLAYING && (state == PlayState.PAUSED || state == PlayState.OPENING)) {
            shownUntil = now + SHOWN_MS
        }
        state = next
        if (next == PlayState.IDLE) {
            hold = null
            sought = null
            paused = null
            panel = null
            leaving = null
            position = null
            duration = null
            bufferedEnd = null
        } else {
            dismissed = null
        }
    }

    private fun settle(now: Long) {
        sought?.let {
            val there = position?.let { at -> abs(at - it.value) < NEAR_SECONDS } == true
            if (now > it.until || (it.until != Long.MAX_VALUE && there)) sought = null
        }
        paused?.let {
            val there = it.value == (state == PlayState.PAUSED)
            if (now > it.until || (it.until != Long.MAX_VALUE && there)) paused = null
        }
        // A card that appears takes over from whatever was open.
        val asked = autoplay()?.javaClass
        if (asked != autoplayShown) {
            autoplayShown = asked
            if (asked != null) {
                panel = null
                leaving = null
                hold = null
                // On Cancel for Up next, on Keep watching for Still watching?.
                autoplayFocus = if (asked == Autoplay.Countdown::class.java) 1 else 0
            }
        }
    }

    /** Autoplay's question, where it has one to ask. */
    private fun autoplay(): Autoplay? = playing.autoplay?.takeIf {
        it !is Autoplay.NoStream && (state == PlayState.ENDED || state == PlayState.IDLE)
    }

    private fun failure(): String? =
        playing.failure?.takeIf { state == PlayState.IDLE && it != dismissed }

    private fun press(key: Key, now: Long): Boolean {
        failure()?.let {
            dismissed = it
            return true
        }
        if (state == PlayState.IDLE) return false
        val asked = autoplay()
        when {
            leaving != null -> leavingPress(key, now)
            asked != null -> autoplayPress(key, asked)
            panel != null -> panelPress(key, now)
            else -> barePress(key, now)
        }
        return true
    }

    private fun leavingPress(key: Key, now: Long) {
        when (key) {
            Key.LEFT -> leaving = 0
            Key.RIGHT -> leaving = 1
            Key.UP, Key.DOWN -> Unit
            Key.BACK -> leaving = null
            Key.OK -> {
                if (leaving == 1) send(TvAction.STOP)
                leaving = null
            }
            // A media key answers by doing what it says.
            else -> {
                leaving = null
                press(key, now)
            }
        }
    }

    private fun autoplayPress(key: Key, asked: Autoplay) {
        val counting = asked is Autoplay.Countdown
        when (key) {
            Key.LEFT -> autoplayFocus = 0
            Key.RIGHT -> autoplayFocus = 1
            Key.OK -> send(
                when {
                    autoplayFocus == 0 -> TvAction.NEXT_EPISODE
                    counting -> TvAction.CANCEL_AUTOPLAY
                    else -> TvAction.STOP
                },
            )
            Key.BACK -> if (counting) send(TvAction.CANCEL_AUTOPLAY) else leaving = 0
            Key.PLAY, Key.PLAY_PAUSE, Key.NEXT -> send(TvAction.NEXT_EPISODE)
            Key.PAUSE -> if (counting) send(TvAction.CANCEL_AUTOPLAY)
            Key.PREVIOUS -> send(TvAction.PREVIOUS_EPISODE)
            Key.STOP -> send(TvAction.STOP)
            Key.UP, Key.DOWN, Key.REWIND, Key.FAST_FORWARD -> Unit
        }
    }

    private fun panelPress(key: Key, now: Long) {
        val focus = panel ?: return
        when (key) {
            Key.UP, Key.DOWN -> walk(key)
            Key.LEFT -> focus.onSubtitles = false
            Key.RIGHT -> focus.onSubtitles = true
            Key.BACK -> panel = null
            Key.OK -> if (onSubtitles(focus)) {
                send(TvAction.subtitleTrack(focus.subtitle.resolved(subtitleIds()).id.takeIf { it != OFF }))
            } else {
                send(TvAction.audioTrack(focus.audio.resolved(audioIds()).id))
            }
            else -> barePress(key, now)
        }
    }

    private fun barePress(key: Key, now: Long) {
        val ended = state == PlayState.ENDED
        when (key) {
            Key.OK, Key.PLAY_PAUSE -> if (!ended) pause(!(paused?.value ?: (state == PlayState.PAUSED)))
            Key.PLAY -> if (!ended) pause(false)
            Key.PAUSE -> if (!ended) pause(true)
            Key.STOP -> {
                panel = null
                send(TvAction.STOP)
            }
            Key.LEFT, Key.REWIND -> seek(key, -1, now)
            Key.RIGHT, Key.FAST_FORWARD -> seek(key, 1, now)
            Key.NEXT -> step(TvAction.NEXT_EPISODE, TvAction.NEXT_CHAPTER)
            Key.PREVIOUS -> step(TvAction.PREVIOUS_EPISODE, TvAction.PREVIOUS_CHAPTER)
            Key.UP, Key.DOWN -> if (state == PlayState.PLAYING || state == PlayState.PAUSED) openPanel()
            Key.BACK -> leaving = 0
        }
        if (key != Key.BACK) shownUntil = now + SHOWN_MS
    }

    private fun pause(on: Boolean) {
        paused = Asked(on)
        send(TvAction.setPaused(on))
    }

    private fun step(episode: TvAction, chapter: TvAction) {
        if (playing.episode) {
            panel = null
            send(episode)
        } else if (playing.chapters && state != PlayState.ENDED) {
            send(chapter)
        }
    }

    private fun seek(key: Key, direction: Int, now: Long) {
        // The Host takes no seek of a finished Stream, and a live one has no place to go.
        if (state != PlayState.PLAYING && state != PlayState.PAUSED) return
        val length = duration?.takeIf { it > 0 } ?: return
        val from = hold?.target ?: sought?.value ?: position ?: return
        hold = Hold(key, direction, heldSeekTarget(from, direction, 0, length), now + REPEAT_AFTER_MS)
    }

    private fun tracks(subtitle: Boolean): List<TvTrack> =
        if (subtitle) playing.subtitles else playing.audio

    private fun audioIds() = tracks(false).map { it.id }

    private fun subtitleIds() = listOf(OFF) + tracks(true).map { it.id }

    private fun Spot.resolved(ids: List<Int>): Spot {
        val found = ids.indexOf(id)
        val at = if (found >= 0) found else index.coerceIn(0, maxOf(0, ids.lastIndex))
        return Spot(ids.getOrElse(at) { id }, at)
    }

    private fun onSubtitles(focus: Focus) = focus.onSubtitles || audioIds().isEmpty()

    private fun openPanel() {
        fun spot(ids: List<Int>, chosen: Int?) = Spot(chosen ?: ids.firstOrNull() ?: OFF, 0).resolved(ids)
        hold = null
        panel = Focus(
            onSubtitles = false,
            audio = spot(audioIds(), tracks(false).firstOrNull { it.selected }?.id),
            subtitle = spot(subtitleIds(), tracks(true).firstOrNull { it.selected }?.id ?: OFF),
        )
    }

    private fun walk(key: Key) {
        val focus = panel ?: return
        val subtitles = onSubtitles(focus)
        val ids = if (subtitles) subtitleIds() else audioIds()
        val at = (if (subtitles) focus.subtitle else focus.audio).resolved(ids).index
        val next = (at + if (key == Key.UP) -1 else 1).coerceIn(0, ids.lastIndex)
        val spot = Spot(ids[next], next)
        if (subtitles) focus.subtitle = spot else focus.audio = spot
    }

    private fun panel(focus: Focus): Panel {
        val audio = tracks(false)
        val subtitles = tracks(true)
        val onSubtitles = onSubtitles(focus)
        return Panel(
            audio = column(
                "Audio",
                playing.audioNames,
                audio.map { it.selected },
                focus.audio.resolved(audioIds()).index,
                !onSubtitles,
            ),
            subtitles = column(
                "Subtitles",
                listOf(TrackName("Off", null)) + playing.subtitleNames,
                listOf(subtitles.none { it.selected }) + subtitles.map { it.selected },
                focus.subtitle.resolved(subtitleIds()).index,
                onSubtitles,
            ),
        )
    }

    private fun column(
        heading: String,
        names: List<TrackName>,
        chosen: List<Boolean>,
        at: Int,
        focused: Boolean,
    ): Column {
        val first = (at - ROWS / 2).coerceIn(0, maxOf(0, names.size - ROWS))
        val past = minOf(names.size, first + ROWS)
        return Column(
            heading,
            (first until past).map { Row(names[it], chosen[it], focused && it == at) },
            above = first > 0,
            below = past < names.size,
        )
    }

    private fun card(now: Long): Card? {
        leaving?.let {
            return Card(null, "Stop watching?", null, listOf("Keep watching", "Stop"), it, centred = true)
        }
        return when (val asked = autoplay()) {
            is Autoplay.Countdown -> {
                val left = maxOf(0.0, asked.remaining - (now - readAt) / 1000.0)
                Card(
                    "Up next in ${maxOf(1, ceil(left).toInt())}",
                    asked.episode,
                    null,
                    listOf("Play now", "Cancel"),
                    autoplayFocus,
                    left = if (asked.duration > 0) (left / asked.duration).toFloat().coerceAtMost(1f) else 0f,
                )
            }
            is Autoplay.StillWatching -> Card(
                "Three episodes in a row",
                "Still watching?",
                "Next: ${asked.episode}",
                listOf("Keep watching", "Stop"),
                autoplayFocus,
            )
            else -> null
        }
    }

    private fun stallShown(now: Long) = stalledSince?.let { now - it >= STALL_GRACE_MS } == true

    private fun barShown(now: Long) = state != PlayState.PLAYING ||
        hold != null || stallShown(now) || now < shownUntil || now < refusedUntil

    private fun bar(now: Long): Bar {
        val nothingNext = (playing.autoplay as? Autoplay.NoStream)?.takeIf { state == PlayState.ENDED }
        return Bar(
            title = playing.title,
            subtitle = playing.subtitle,
            status = when {
                now < refusedUntil -> "That could not be done."
                nothingNext != null -> "No Stream for the next episode. ${nothingNext.detail}".trim()
                stallShown(now) -> "Waiting for the Stream…"
                state == PlayState.OPENING -> "Opening…"
                state == PlayState.PAUSED -> "Paused"
                else -> null
            },
            position = hold?.target ?: sought?.value ?: position,
            duration = duration,
            bufferedEnd = bufferedEnd,
        )
    }

    private companion object {
        /** After a key, as long as the window's (`src/core/osd.ts`). */
        const val SHOWN_MS = 5_000L
        const val STALL_GRACE_MS = 1_000L

        /** How long an answered request is believed over the Player. */
        const val BELIEVED_MS = 2_000L
        const val NEAR_SECONDS = 3.0

        /** Subtitles off, in a column of Track ids: a Player's start at one. */
        const val OFF = 0
        const val ROWS = 7
    }
}
