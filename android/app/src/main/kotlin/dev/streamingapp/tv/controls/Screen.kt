package dev.streamingapp.tv.controls

/** What stands over the video, and where focus is on it. Views only draw this. */
data class Screen(
    val bar: Bar? = null,
    val panel: Panel? = null,
    val card: Card? = null,
    val failure: String? = null,
)

data class Bar(
    val title: String,
    val subtitle: String?,
    /** Paused, Opening, Stalled, or why nothing comes next. */
    val status: String?,
    val position: Double?,
    val duration: Double?,
    val bufferedEnd: Double?,
)

data class Panel(val audio: Column, val subtitles: Column)

/** Only the rows that fit: [above] and [below] say there are more. */
data class Column(val heading: String, val rows: List<Row>, val above: Boolean, val below: Boolean)

data class Row(val name: TrackName, val chosen: Boolean, val focused: Boolean)

/** A question with two or more answers: leaving, or Autoplay's. */
data class Card(
    val overline: String?,
    val title: String,
    val detail: String?,
    val choices: List<String>,
    val focused: Int,
    /** What is left of a countdown, 1 at its start. */
    val left: Float? = null,
    /** In the middle of the screen, not at the bottom right. */
    val centred: Boolean = false,
)
