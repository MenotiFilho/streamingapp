import { useEffect, useRef, useState, type ReactNode } from "react";

import { actionKey } from "../core/actionKey";
import { episodesOf } from "../core/episodes";
import { explain, type ActionError } from "../core/errors";
import { addonLabel } from "../core/home";
import { hasControl } from "../core/playerControls";
import {
  isPlayingStream,
  mergeRetryOutcome,
  streamRowView,
  streamsEmptyState,
} from "../core/marqueeStreams";
import {
  marqueeAudioOptions,
  marqueeChaptersPanel,
  marqueeDetailsPanel,
  marqueePicturePanel,
  marqueeSpeedOptions,
  marqueeSubtitleOptions,
  type MarqueeTrackOption,
} from "../core/playerPanels";
import { useDrawnStreams } from "../core/react/useDrawnStreams";
import { useFoundStreams } from "../core/react/useFoundStreams";
import { waitingLine } from "../core/streamsArriving";
import { usePlaybackView } from "../core/react/usePlaybackView";
import type { Session, SessionState } from "../core/session";
import { groupAnswerNote } from "../core/streamsList";
import { seasonName } from "../core/title";
import type {
  Action,
  AddonStreams,
  PlaybackSnapshot,
  Stream,
  Title,
  Video,
} from "../core/wire";
import { centreInTrack } from "../kit/centreInTrack";
import { Chip } from "../kit/Chip";
import { GroupLabel } from "../kit/GroupLabel";
import { BottomSheet } from "../kit/phone/BottomSheet";
import { controlState, PhoneButton } from "../kit/phone/controls";
import { PhoneAddonNotice } from "../kit/phone/PhoneAddonNotice";
import { PhoneEpisodeRow } from "../kit/phone/PhoneEpisodeRow";
import { PhoneStreamRow } from "../kit/phone/PhoneStreamRow";
import { addonTextShown, subtitleScaleRequest } from "../core/controls";
import { streamFactsRow, streamFullText } from "../core/streamFacts";
import { SizeStepper } from "../kit/SizeStepper";
import { StatList, StatRow } from "../kit/StatRow";
import { SyncControl } from "../kit/SyncControl";
import { TrackOption } from "../kit/TrackOption";
import {
  NO_EPISODES,
  SHEET_TITLES,
  sheetEpisode,
  type PlayerSheetName,
} from "./playerSheets";

export type PlayerSheetsProps = {
  /** Which menu the Remote opened. */
  plate: PlayerSheetName;
  /** The Title the player belongs to, which the Episodes sheet lists. */
  title: Title | null;
  /** The Session every row's Action goes through. */
  session: Session;
  /** What the Host last published: the playback facts and the pending keys. */
  state: SessionState;
  /** Put the sheet away: its close control, its scrim, a drag, or Back. */
  onClose: () => void;
  /**
   * Open the Streams list for one episode. An episode is a Video like any
   * other, so the sheet hands the pair to the room, which puts the sheet away
   * and pushes the Streams level the Title's Play pushes (#215).
   */
  onEpisode: (title: Title, video: Video) => void;
};

/** The sheets whose rows arrive later keep one height, so they do not jump. */
const SHEET_HEIGHTS: Partial<Record<PlayerSheetName, string>> = {
  streams: "min(620px, calc(100% - 92px))",
  episodes: "min(620px, calc(100% - 92px))",
};

type SheetProps = {
  playback: PlaybackSnapshot;
  state: SessionState;
  take: (action: Action) => void;
  pending: (action: Action) => boolean;
};

/**
 * The fullscreen Remote's one bottom sheet, one menu at a time (#364, `P4`–`P4d`,
 * ADR-0035 §2).
 *
 * Every row is the core's, the same decisions the window's menus draw; this
 * arranges them at hand scale and sends the Action the core chose.
 */
export function PlayerSheets({
  plate,
  title,
  session,
  state,
  onClose,
  onEpisode,
}: PlayerSheetsProps) {
  const playback = state.snapshot?.playback ?? null;

  // The Remote is popped with the Stream, so a sheet over nothing is no sheet.
  if (!playback) {
    return null;
  }

  const sheet: SheetProps = {
    playback,
    state,
    take: (action) => void session.take(action),
    pending: (action) => state.pending.has(actionKey(action)),
  };

  return (
    <BottomSheet
      open
      title={SHEET_TITLES[plate]}
      onClose={onClose}
      height={SHEET_HEIGHTS[plate]}
      testId={`player-sheet-${plate}`}
    >
      <div className="mq-remote-sheet" data-sheet={plate}>
        {plate === "subtitles" ? (
          <SubtitlesSheet {...sheet} />
        ) : plate === "picture" ? (
          <PictureSheet {...sheet} />
        ) : plate === "streams" ? (
          <StreamsSheet {...sheet} session={session} onClose={onClose} />
        ) : plate === "episodes" ? (
          <EpisodesSheet {...sheet} title={title} session={session} onEpisode={onEpisode} />
        ) : plate === "speed" ? (
          <Options label="Playback speed" options={marqueeSpeedOptions(playback)} {...sheet} />
        ) : plate === "chapters" ? (
          <ChaptersSheet {...sheet} />
        ) : (
          <DetailsSheet {...sheet} session={session} />
        )}
      </div>
    </BottomSheet>
  );
}

/** The core's choices as one named list of rows, the chosen one checked. */
function Options({
  label,
  options,
  note,
  take,
  pending,
}: Pick<SheetProps, "take" | "pending"> & {
  label: string;
  options: MarqueeTrackOption[];
  /** The core's empty-list copy, where the Stream carries nothing to pick. */
  note?: string | null;
}) {
  return (
    <div className="mq-remote-sheet-list" role="group" aria-label={label}>
      {options.map((option) => (
        <TrackOption
          key={option.key}
          title={option.title}
          detail={option.detail}
          selected={option.selected}
          pending={pending(option.action)}
          onSelect={() => take(option.action)}
        />
      ))}
      {note ? <p className="mq-remote-sheet-note">{note}</p> : null}
    </div>
  );
}

/** Subtitles with their sync and size, then audio (`P4`, ADR-0044 §4–5, #442). */
function SubtitlesSheet(props: SheetProps) {
  const { playback, state, take, pending } = props;
  const subtitles = marqueeSubtitleOptions(playback);
  const audio = marqueeAudioOptions(playback);
  const scale = state.snapshot?.preferences.subtitleScale ?? 1;
  const resizing = Array.from(state.pending).some((key) =>
    key.includes('"set_subtitle_scale"'),
  );

  return (
    <>
      <GroupLabel>Subtitles</GroupLabel>
      <Options
        label="Subtitle tracks"
        options={subtitles.options}
        note={subtitles.emptyNote}
        take={take}
        pending={pending}
      />
      {hasControl(playback, "subtitle_delay") ? (
        <>
          <GroupLabel>Sync</GroupLabel>
          <SyncControl
            seconds={playback.subtitleDelay ?? 0}
            onChange={(seconds) => take({ type: "set_subtitle_delay", seconds })}
          />
        </>
      ) : null}
      <GroupLabel>Size</GroupLabel>
      <SizeStepper
        scale={scale}
        pending={resizing}
        onChange={(next) => take(subtitleScaleRequest(next))}
      />
      <GroupLabel>Audio</GroupLabel>
      <Options
        label="Audio tracks"
        options={audio.options}
        note={audio.emptyNote}
        take={take}
        pending={pending}
      />
    </>
  );
}

function Chips({
  label,
  options,
  take,
  pending,
}: Pick<SheetProps, "take" | "pending"> & {
  label: string;
  options: MarqueeTrackOption[];
}) {
  return (
    <div className="mq-remote-sheet-chips" role="group" aria-label={label}>
      {options.map((option) => (
        <Chip
          key={option.key}
          selected={option.selected}
          disabled={pending(option.action)}
          aria-busy={pending(option.action) || undefined}
          onClick={() => take(option.action)}
        >
          {option.title}
        </Chip>
      ))}
    </div>
  );
}

/** Aspect, crop and Autocrop (`P4b`). Statistics are the Details sheet's. */
function PictureSheet({ playback, take, pending }: SheetProps) {
  const picture = marqueePicturePanel(playback);
  const autocrop: Action = { type: "autocrop" };

  return (
    <>
      {hasControl(playback, "aspect") ? (
        <>
          <GroupLabel>Aspect</GroupLabel>
          <Chips label="Aspect" options={picture.aspect} take={take} pending={pending} />
        </>
      ) : null}
      {hasControl(playback, "crop") ? (
        <>
          <GroupLabel>Crop</GroupLabel>
          <Chips label="Crop" options={picture.crop} take={take} pending={pending} />
        </>
      ) : null}
      {hasControl(playback, "autocrop") ? (
        <>
          <PhoneButton
            kind="secondary"
            icon="maximize"
            className="mq-remote-sheet-button"
            {...controlState({ pending: pending(autocrop) })}
            onClick={() => take(autocrop)}
          >
            {picture.autocropLabel}
          </PhoneButton>
          <p className="mq-remote-sheet-note">{picture.autocropNote}</p>
        </>
      ) : null}
    </>
  );
}

/**
 * The other Streams of the Video playing (`P4d`): a tap sends `switch_stream`,
 * so the Host keeps the position and the Hand pick (ADR-0044 §3). Every Stream
 * is listed and every one can be pressed: one the Host refuses says why, and
 * stays. An Addon that did not answer offers **Try again** on its own group.
 */
function StreamsSheet({
  playback,
  state,
  session,
  onClose,
}: SheetProps & { session: Session; onClose: () => void }) {
  const [retrying, setRetrying] = useState<ReadonlySet<string>>(() => new Set());
  const [switching, setSwitching] = useState(false);
  const [refusal, setRefusal] = useState<ActionError | null>(null);
  const [attempt, setAttempt] = useState(0);
  const mounted = useRef(true);

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  const videoType = playback.nowPlaying?.video.type ?? null;
  const videoId = playback.nowPlaying?.video.id ?? null;
  const found = useFoundStreams(session.ask, session.onStreams, videoType, videoId, attempt);
  const owed = waitingLine(found.waiting.map((addon) => addonLabel(state.snapshot, addon)));

  useEffect(() => {
    setRefusal(null);
    setRetrying(new Set());
  }, [videoType, videoId, attempt]);

  const retry = async (addon: string) => {
    if (!videoType || !videoId || retrying.has(addon)) {
      return;
    }
    setRetrying((held) => new Set(held).add(addon));
    const { response, error } = await session.ask({
      type: "find_streams",
      video: { type: videoType, id: videoId },
    });
    if (!mounted.current) {
      return;
    }
    setRetrying((held) => {
      const next = new Set(held);
      next.delete(addon);
      return next;
    });
    // Dropped where the Video changed meanwhile.
    found.update((current) => mergeRetryOutcome(current, addon, { response, error }));
  };

  const choose = async (addon: string, stream: Stream) => {
    if (switching) {
      return;
    }
    setSwitching(true);
    setRefusal(null);
    const { error } = await session.ask({ type: "switch_stream", addon, stream });
    // A sheet already put away takes nothing else off the stack.
    if (!mounted.current) {
      return;
    }
    setSwitching(false);
    if (error) {
      setRefusal(error);
    } else {
      onClose();
    }
  };

  if (found.failure) {
    return (
      <>
        <p className="mq-remote-inline-error" role="alert" data-testid="streams-failure">
          {explain(found.failure)}
        </p>
        <PhoneButton
          kind="secondary"
          icon="arrow-clockwise"
          className="mq-remote-sheet-button"
          onClick={() => setAttempt((held) => held + 1)}
        >
          Try again
        </PhoneButton>
      </>
    );
  }

  const groups = found.groups;
  // Always there, so a screen reader hears it change and nothing else.
  const heard = (
    <p className="mq-remote-visually-hidden" role="status" data-testid="streams-waiting">
      {owed}
    </p>
  );
  if (groups === null) {
    return (
      <>
        {heard}
        <p className="mq-remote-sheet-note" role="status" data-testid="streams-loading">
          Looking for Streams…
        </p>
        {owed ? <p className="mq-remote-sheet-note">{owed}</p> : null}
      </>
    );
  }

  const empty = found.waiting.length === 0 ? streamsEmptyState(groups) : null;
  const ownText = addonTextShown(state.snapshot);
  const video: Video | null = playback.nowPlaying
    ? {
        id: playback.nowPlaying.video.id,
        name: null,
        season: null,
        episode: null,
        thumbnail: null,
        airDate: null,
      }
    : null;

  return (
    <>
      {heard}
      {refusal ? (
        <p className="mq-remote-inline-error" role="alert" data-testid="streams-switch-refusal">
          {explain(refusal)}
        </p>
      ) : null}

      {empty ? (
        <p className="mq-remote-sheet-note" data-testid="streams-none">
          {empty.body}
        </p>
      ) : (
        <SheetStreams
          groups={groups}
          list={videoId}
          isPlaying={(addon, stream) =>
            video !== null && isPlayingStream(playback, addon, video, stream)
          }
          render={(group) => {
            const name = addonLabel(state.snapshot, group.addon);
            const note = groupAnswerNote(group);

            return (
              <section
                key={group.addon}
                className="mq-remote-sheet-list"
                aria-label={name}
                data-testid={`streams-${group.addon}`}
              >
                <GroupLabel>{name}</GroupLabel>
                {group.streams.map((stream, index) => {
                  const row = streamRowView(stream);
                  const facts = streamFactsRow(stream, {
                    ownText,
                    addon: name,
                    preferred: state.snapshot?.preferences,
                  });
                  return (
                    <PhoneStreamRow
                      key={index}
                      tier={(facts ? facts.tier : row.tier) === "4K" ? "4k" : "hd"}
                      quality={facts ? (facts.tier ?? "") : (row.tier ?? "HD")}
                      name={row.name}
                      facts={facts}
                      fullText={ownText ? undefined : streamFullText(stream)}
                      details={
                        [row.peers && `${row.peers} peers`, row.size, row.source]
                          .filter(Boolean)
                          .join(" · ") || null
                      }
                      marks={row.marks}
                      playing={
                        video !== null &&
                        isPlayingStream(playback, group.addon, video, stream)
                      }
                      disabled={switching}
                      onPlay={() => void choose(group.addon, stream)}
                    />
                  );
                })}
                {group.failure ? (
                  <PhoneAddonNotice
                    title={`${name} did not answer`}
                    reason={explain(group.failure)}
                    disabled={retrying.has(group.addon)}
                    onRetry={() => void retry(group.addon)}
                  />
                ) : note ? (
                  <p className="mq-remote-sheet-note">{note}</p>
                ) : null}
              </section>
            );
          }}
        />
      )}
      {owed ? <p className="mq-remote-sheet-note">{owed}</p> : null}
    </>
  );
}

/** The sheet's groups, drawn as far as the scroll has reached (#436). */
function SheetStreams({
  groups,
  list,
  isPlaying,
  render,
}: {
  groups: AddonStreams[];
  list: string | null;
  isPlaying: (addon: string, stream: Stream) => boolean;
  render: (group: AddonStreams) => ReactNode;
}) {
  const drawn = useDrawnStreams(groups, list, isPlaying);
  return (
    <div
      ref={(node) => {
        drawn.ref.current = node;
      }}
      // Laid out as the sheet lays out its own children.
      className="mq-remote-sheet"
    >
      {drawn.groups.map(render)}
    </div>
  );
}

/**
 * The Title's seasons and episodes (`P4c`). A press opens that episode's Streams
 * list; it picks no candidate behind the person's back (#215). A Title that
 * lists none says so, and nothing is asked of the Host.
 */
function EpisodesSheet({
  playback,
  state,
  title,
  session,
  onEpisode,
}: SheetProps & {
  title: Title | null;
  session: Session;
  onEpisode: (title: Title, video: Video) => void;
}) {
  const [chosen, setChosen] = useState<number | null | undefined>(undefined);
  const position = usePlaybackView(session, true)?.position ?? null;
  const seasons = title ? episodesOf(title) : [];
  const wanted = chosen === undefined ? (playback.episode?.season ?? null) : chosen;
  const shown = seasons.find((season) => season.season === wanted) ?? seasons[0] ?? null;

  if (!title || !shown) {
    return (
      <p className="mq-remote-sheet-note" role="status" data-testid="episode-note">
        {NO_EPISODES}
      </p>
    );
  }

  const today = new Date();

  return (
    <>
      <div className="mq-remote-sheet-seasons" role="group" aria-label="Seasons">
        {seasons.map(({ season }) => (
          <Chip
            key={season ?? "none"}
            ref={shown.season === season ? centreInTrack : undefined}
            selected={shown.season === season}
            onClick={() => setChosen(season)}
          >
            {seasonName(season)}
          </Chip>
        ))}
      </div>
      <ol className="mq-remote-sheet-list" aria-label={seasonName(shown.season)}>
        {shown.videos.map((video) => {
          const row = sheetEpisode(
            video,
            playback,
            state.snapshot?.watchProgress ?? [],
            position,
            today,
          );
          return (
            <li
              key={video.id}
              aria-current={row.playing ? "true" : undefined}
              data-testid={`episode-${video.id}`}
            >
              <PhoneEpisodeRow
                number={row.number}
                title={row.title}
                date={row.date}
                description={row.description}
                still={row.still}
                code={row.code}
                progress={row.progress}
                onPress={() => onEpisode(title, video)}
              />
            </li>
          );
        })}
      </ol>
    </>
  );
}

/** The two chapter steps, then the container's chapters in its own order. */
function ChaptersSheet({ playback, take, pending }: SheetProps) {
  const chapters = marqueeChaptersPanel(playback);
  const previous: Action = { type: "previous_chapter" };
  const next: Action = { type: "next_chapter" };

  return (
    <>
      <div className="mq-remote-sheet-steps">
        <PhoneButton
          kind="secondary"
          icon="skip-back"
          filled
          aria-label="Previous chapter"
          {...controlState({ pending: pending(previous) }, chapters.previousDisabled)}
          onClick={() => take(previous)}
        >
          Previous
        </PhoneButton>
        <PhoneButton
          kind="secondary"
          icon="skip-forward"
          filled
          aria-label="Next chapter"
          {...controlState({ pending: pending(next) }, chapters.nextDisabled)}
          onClick={() => take(next)}
        >
          Next
        </PhoneButton>
      </div>
      <Options
        label="Chapters"
        options={chapters.chapters}
        note={chapters.emptyNote}
        take={take}
        pending={pending}
      />
    </>
  );
}

/** The Torrent status and the Statistics (ADR-0043 §4). Nothing here is pressed. */
function DetailsSheet({ playback, session }: SheetProps & { session: Session }) {
  const position = usePlaybackView(session, true)?.position ?? null;
  const details = marqueeDetailsPanel(playback, position);

  return (
    <>
      <GroupLabel>Torrent</GroupLabel>
      {details.torrentRows ? (
        <StatList label="Torrent">
          {details.torrentRows.map((row) => (
            <StatRow key={row.label} label={row.label} value={row.value} />
          ))}
        </StatList>
      ) : (
        <p className="mq-remote-sheet-note" data-testid="details-direct-note">
          Direct stream · not using torrent engine
        </p>
      )}
      <GroupLabel>Playback</GroupLabel>
      <StatList label="Playback">
        {details.playbackRows.map((row) => (
          <StatRow key={row.label} label={row.label} value={row.value} />
        ))}
      </StatList>
    </>
  );
}
