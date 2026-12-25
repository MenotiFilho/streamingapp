package dev.streamingapp.tv.player

enum class TrackKind { AUDIO, SUBTITLE }

/** Where the Player keeps a track. */
data class TrackRef(val group: String, val index: Int)

data class PlayerTrack(
    val ref: TrackRef,
    val kind: TrackKind,
    val decodable: Boolean,
    val language: String? = null,
    val title: String? = null,
    val codec: String? = null,
    val selected: Boolean = false,
    val default: Boolean = false,
    val forced: Boolean = false,
    val hearingImpaired: Boolean = false,
    /** It came in the file; an added one did not. */
    val embedded: Boolean = true,
)

data class HostTrack(val id: Int, val track: PlayerTrack)

/** The Track ids of one open. */
class TrackBook {
    private val ids = mutableMapOf<Pair<TrackKind, TrackRef>, Int>()
    private var listed = emptyList<HostTrack>()
    private var last = 0

    /** An id for a Track that is not the file's. */
    fun reserve(): Int = ++last

    /**
     * What the Host is told: only what can be decoded, because it chooses among
     * them by language and one that cannot play ends the Stream (#556).
     */
    fun told(tracks: List<PlayerTrack>): List<HostTrack> {
        listed = tracks.filter { it.decodable }.map { track ->
            HostTrack(ids.getOrPut(track.kind to track.ref, ::reserve), track)
        }
        return listed
    }

    /** The player's track behind an id the Host names. */
    fun ref(kind: TrackKind, id: Int): TrackRef? =
        listed.firstOrNull { it.id == id && it.track.kind == kind }?.track?.ref
}
