import { useEffect, useMemo, useRef, useState } from "react";

import { answeredStreams } from "../core/answers";
import { explain } from "../core/errors";
import { addonLabel } from "../core/home";
import {
  addonFilterChips,
  filterStreamGroups,
  isPlayingStream,
  mergeRetriedAddonGroup,
  resolveSelectedAddon,
  streamRowView,
  streamsEmptyState,
  streamsPanelSubtitle,
  streamsSubjectParts,
} from "../core/marqueeStreams";
import { useDrawnStreams } from "../core/react/useDrawnStreams";
import { useFoundStreams } from "../core/react/useFoundStreams";
import { addonTextShown } from "../core/controls";
import { streamFactsRow, streamFullText } from "../core/streamFacts";
import type { Session, SessionState } from "../core/session";
import {
  playStreamAction,
} from "../core/stream";
import { waitingLine } from "../core/streamsArriving";
import type { AddonStreams, Stream, Title, Video } from "../core/wire";
import { Chip } from "../kit/Chip";
import { EmptyState } from "../kit/EmptyState";
import { GroupLabel } from "../kit/GroupLabel";
import { PhoneAddonNotice } from "../kit/phone/PhoneAddonNotice";
import { PhoneHeader } from "../kit/phone/PhoneHeader";
import { PhoneStreamRow } from "../kit/phone/PhoneStreamRow";
import { streamsAsk } from "./streamsScreen";

const NO_GROUPS: AddonStreams[] = [];

export type StreamsScreenProps = {
  title: Title;
  video: Video;
  session: Session;
  state: SessionState;
  pop?: () => void;
  onOpened: () => void;
};

/**
 * Streams (`P6`): Addon filter `Chip`s, `GroupLabel` per Addon,
 * `PhoneStreamRow` candidates, every one pressable, and
 * `PhoneAddonNotice` with **Try again** per failing Addon.
 */
export function StreamsScreen({
  title,
  video,
  session,
  state,
  pop,
  onOpened,
}: StreamsScreenProps) {
  const [selectedAddon, setSelectedAddon] = useState<string | null>(null);
  const [retryingAddons, setRetryingAddons] = useState<Set<string>>(() => new Set());
  const [opening, setOpening] = useState(false);
  const [attempt, setAttempt] = useState(0);

  const alive = useRef(true);
  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
    };
  }, []);

  const found = useFoundStreams(session.ask, session.onStreams, title.type, video.id, attempt);
  const groups = found.groups ?? NO_GROUPS;
  const { failure } = found;

  const retryAddon = async (addonId: string) => {
    setRetryingAddons((prev) => new Set(prev).add(addonId));
    const outcome = await session.ask(streamsAsk(title, video));
    if (!alive.current) {
      return;
    }
    setRetryingAddons((prev) => {
      const next = new Set(prev);
      next.delete(addonId);
      return next;
    });
    if (outcome.error) {
      return;
    }
    const answered = answeredStreams(outcome.response);
    found.update((current) => mergeRetriedAddonGroup(current, addonId, answered));
  };

  const play = async (addon: string, stream: Stream) => {
    if (opening) {
      return;
    }
    setOpening(true);
    try {
      const action = playStreamAction(title, video, addon, stream);
      if (await session.take(action)) {
        onOpened();
      }
    } finally {
      if (alive.current) {
        setOpening(false);
      }
    }
  };

  const ownText = addonTextShown(state.snapshot);
  const addons = state.snapshot?.addons ?? [];
  const activeAddon = resolveSelectedAddon(selectedAddon, groups);
  const chips = useMemo(() => addonFilterChips(groups, addons), [addons, groups]);
  const visibleGroups = useMemo(
    () => filterStreamGroups(groups, activeAddon),
    [activeAddon, groups],
  );
  const countSubtitle = streamsPanelSubtitle(groups, activeAddon, addons);
  const owed = waitingLine(found.waiting.map((addon) => addonLabel(state.snapshot, addon)));
  const parts = streamsSubjectParts(title, null, video);
  const subjectParts =
    parts.heading !== parts.titleName
      ? [parts.titleName, parts.overline, parts.heading]
      : [parts.titleName, parts.overline];
  const subjectSubtitle = subjectParts.filter(Boolean).join(" · ");
  const headerSubtitle = subjectSubtitle || countSubtitle;
  const empty =
    activeAddon === null && found.waiting.length === 0 ? streamsEmptyState(groups) : null;
  const drawn = useDrawnStreams(visibleGroups, activeAddon, (addon, stream) =>
    isPlayingStream(state.snapshot?.playback, addon, video, stream),
  );

  return (
    <section
      ref={(node) => {
        drawn.ref.current = node;
      }}
      className="mq-remote-streams"
      aria-label="Streams"
      data-testid="remote-streams-screen"
    >
      <PhoneHeader
        title="Streams"
        subtitle={headerSubtitle}
        onBack={pop ?? onOpened}
      />

      {/* Always there, so a screen reader hears it change and nothing else. */}
      <p className="mq-remote-visually-hidden" role="status" data-testid="streams-waiting">
        {owed}
      </p>

      {found.groups === null && !failure ? (
        <div className="mq-remote-waiting" data-testid="streams-loading">
          <p role="status">Looking for Streams…</p>
          {owed ? <p className="mq-remote-waiting-note">{owed}</p> : null}
        </div>
      ) : failure ? (
        <div className="mq-remote-streams-body" data-testid="streams-failure">
          <EmptyState
            icon="triangle-alert"
            title="Could not load Streams"
            body={explain(failure)}
            action={{ label: "Try again", onPress: () => setAttempt((held) => held + 1) }}
          />
        </div>
      ) : (
        <div className="mq-remote-streams-body">
          {subjectSubtitle ? (
            <p
              className="mq-remote-title-meta-note mq-remote-streams-summary"
              data-testid="streams-summary"
            >
              {owed ?? countSubtitle}
            </p>
          ) : null}

          {chips.length > 0 ? (
            <div className="mq-remote-chips" data-testid="streams-filter">
              {chips.map((chip) => (
                <Chip
                  key={chip.id ?? "__all__"}
                  selected={activeAddon === chip.id}
                  data-testid={`streams-filter-${chip.id ?? "all"}`}
                  onClick={() => setSelectedAddon(chip.id)}
                >
                  {chip.label}
                </Chip>
              ))}
            </div>
          ) : null}

          {empty ? (
            <div data-testid="streams-none">
              <EmptyState icon="film" title={empty.title} body={empty.body} />
            </div>
          ) : (
            drawn.groups.map((group, place) => {
              const total = visibleGroups[place]!.streams.length;
              const addonName = addonLabel(state.snapshot, group.addon);
              const note =
                group.streams.length === 0 && !group.failure
                  ? "No Streams from this Addon."
                  : null;
              const showLabel =
                group.streams.length > 0 || note !== null || group.failure !== null;

              return (
                <section
                  key={group.addon}
                  className="mq-remote-streams-group"
                  data-addon={group.addon}
                  data-testid={`streams-${group.addon}`}
                >
                  {showLabel ? <GroupLabel>{addonName}</GroupLabel> : null}

                  {group.streams.length > 0 ? (
                    <ol className="mq-remote-streams-list">
                      {group.streams.map((stream, index) => {
                        const view = streamRowView(stream);
                        const playing = isPlayingStream(
                          state.snapshot?.playback,
                          group.addon,
                          video,
                          stream,
                        );
                        const details =
                          [view.peers, view.size, view.source].filter(Boolean).join(" · ") ||
                          null;
                        const facts = streamFactsRow(stream, {
                          ownText,
                          addon: addonName,
                          preferred: state.snapshot?.preferences,
                        });
                        const tier = facts ? facts.tier : view.tier;
                        const tierKind: "4k" | "hd" = tier?.toUpperCase() === "4K" ? "4k" : "hd";
                        // A standard row says no resolution it did not read.
                        const qualityLabel = tier ?? (facts ? "" : "HD");

                        return (
                          <li
                            key={index}
                            className="mq-remote-stream-slot"
                            data-testid={`candidate-${group.addon}-${index}`}
                            aria-posinset={index + 1}
                            aria-setsize={total}
                          >
                            <PhoneStreamRow
                              tier={tierKind}
                              quality={qualityLabel}
                              name={view.name}
                              facts={facts}
                              fullText={ownText ? undefined : streamFullText(stream)}
                              details={details}
                              marks={view.marks}
                              playing={playing}
                              disabled={opening}
                              onPlay={() => void play(group.addon, stream)}
                            />
                          </li>
                        );
                      })}
                    </ol>
                  ) : null}

                  {group.failure ? (
                    <PhoneAddonNotice
                      title={addonName}
                      reason={explain(group.failure)}
                      disabled={retryingAddons.has(group.addon)}
                      onRetry={() => void retryAddon(group.addon)}
                    />
                  ) : note ? (
                    <p className="mq-remote-row-note">{note}</p>
                  ) : null}
                </section>
              );
            })
          )}
        </div>
      )}
    </section>
  );
}
