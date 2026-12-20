/**
 * The stream model: the candidates one Addon offered for a Video, as the window
 * draws them, and the pure decisions that go with them.
 *
 * The Host does the deciding — which Addons are asked, which candidates exist,
 * what can be played — and this module only says how those facts are drawn. The
 * Addon's own words arrive verbatim (its badge line and the release line under
 * it), so nothing here re-words or re-orders a Stream: what a person configured
 * their Addon to say is what the list shows.
 *
 * Choosing a candidate asks the Host to play it (#27). Every candidate is listed
 * and every one can be pressed: whether the Host will open it is the Host's
 * decision, and a candidate it refuses says why and stays in the list.
 */

import type { Action, Stream, Title, Video } from "./wire";
import {
  isSeries,
  labelOf,
  nameOf,
  titleStubOf,
  tmdbFilmId,
  type OpenablePreview,
  type TitlePreview,
} from "./title";

/**
 * The Video a film is watched as: the film itself. A film's Title lists no
 * Videos, so pressing play on it asks for the Streams of one Video.
 *
 * A Title a TMDB record met is played in TMDB's spelling, which is what unifies
 * it in Continue watching with the same film opened as a Discovered Title: the
 * Host keys progress by the Video, and `tmdb:<id>` is the spelling both paths
 * share (ADR-0020). A Title keyed by its Addon keeps the id its Addon indexes.
 * The Host does not renumber the Video a client named.
 */
export function theFilm(title: Title): Video {
  const id = title.key.kind === "tmdb" ? tmdbFilmId(title.key.id) : title.id;
  return { id, name: null, season: null, episode: null, thumbnail: null, airDate: null };
}

/**
 * A candidate's badge lines: the Addon's name for it, split on its own line
 * breaks. An Addon may write several badges in one string (`4k DV | HDR` under
 * `Torrentio`), and each line is drawn as its own. Takes anything with a name —
 * a candidate in a list, and the Stream that is playing.
 */
export function badgeLines(named: { name: string | null }): string[] {
  return (named.name ?? "")
    .split("\n")
    .map((line) => line.trim())
    .filter(Boolean);
}

/**
 * What the Streams are Streams *of*: a series' episode by the number and name
 * its Addon listed, or the Title a film is. Both surfaces name the level with
 * this, so the waiting line and the list cannot drift.
 */
export function streamsSubject(
  title: Title,
  preview: OpenablePreview | null | undefined,
  video: Video,
): string {
  if (!isSeries(title)) {
    return nameOf(title, preview);
  }

  const episode = labelOf(video);
  if (!episode) {
    return video.name ?? video.id;
  }
  return video.name ? `${episode} — ${video.name}` : episode;
}

/**
 * The one Action a chosen Stream is: the Video asked about, the Addon that
 * offered the candidate, the candidate itself, and the least of the Title the
 * Host records Watch progress against (#29, #27).
 *
 * Both clients build it here rather than in their own drawing, so the Action a
 * window and a phone send for the same candidate cannot differ. The card stands
 * in for what a sparse meta answer left out, which is the same fallback the
 * Title screen draws from (ADR-0011).
 */
export function playStreamAction(
  title: Title,
  video: Video,
  addon: string,
  stream: Stream,
  preview?: TitlePreview | null,
): Extract<Action, { type: "play_stream" }> {
  return {
    type: "play_stream",
    video: { type: title.type, id: video.id },
    addon,
    stream,
    title: titleStubOf(title, preview),
  };
}

/**
 * How a candidate is named in a sentence: the first of its badge lines, its
 * filename, or the least that says which one it is.
 */
export function streamName(stream: Stream): string {
  const [first] = badgeLines(stream);
  return first ?? stream.filename ?? "this Stream";
}
