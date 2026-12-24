import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode, type Ref } from "react";

import { explain, type ActionError } from "../../core/errors";
import { addonLabel } from "../../core/home";
import {
  addonFilterChips,
  filterStreamGroups,
  isPlayingStream,
  mergeRetryOutcome,
  resolveSelectedAddon,
  streamRowView,
  streamsEmptyState,
  streamsPanelSubtitle,
  streamsSubjectParts,
} from "../../core/marqueeStreams";
import { titleBackdropCandidates } from "../../core/marqueeTitle";
import { headingRepeatsLogo, titleLogoCandidates } from "../../core/title";
import { useDrawnStreams } from "../../core/react/useDrawnStreams";
import { useFoundStreams } from "../../core/react/useFoundStreams";
import { addonTextShown } from "../../core/controls";
import { streamFactsRow, streamFullText } from "../../core/streamFacts";
import { groupAnswerNote } from "../../core/streamsList";
import { waitingLine } from "../../core/streamsArriving";
import type { OpenablePreview } from "../../core/title";
import type { AddonStreams, Title, Video } from "../../core/wire";
import { AddonNotice } from "../../kit/AddonNotice";
import { Badge } from "../../kit/Badge";
import { useArtChain } from "../../kit/cards";
import { Chip } from "../../kit/Chip";
import { EmptyState } from "../../kit/EmptyState";
import { GroupLabel } from "../../kit/GroupLabel";
import { IconButton } from "../../kit/IconButton";
import { useLogoArt } from "../../kit/logoArt";
import { Panel } from "../../kit/Panel";
import { StreamRow } from "../../kit/StreamRow";
import { StreamTextStrip } from "../../kit/StreamTextStrip";
import { useShell } from "../context";
import { focusAndReveal } from "../reveal";
import { useStreamChoice } from "../streamChoice";
import "./title-streams.css";

const NO_GROUPS: AddonStreams[] = [];
const NO_ADDONS: readonly string[] = [];

/**
 * The Marquee Streams level loader: opens immediately over the Title backdrop
 * while the Host asks every configured Stream Addon, and fills in the list
 * (with per-Addon filter chips and per-Addon **Try again**) once answered. It is
 * one screen throughout: only what the panel holds changes.
 */
export function MarqueeStreamsLoader({
  title,
  preview,
  video,
  onOpened,
}: {
  title: Title;
  preview?: OpenablePreview | null;
  video: Video;
  onOpened?: () => void;
}) {
  const { ask, session } = useShell();
  const [retryingAddons, setRetryingAddons] = useState<ReadonlySet<string>>(() => new Set());
  const mounted = useRef(true);
  const [reloadCount, setReloadCount] = useState(0);
  const found = useFoundStreams(ask, session.onStreams, title.type, video.id, reloadCount);
  const { update } = found;

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  const retryAddon = useCallback(
    async (addonId: string) => {
      if (retryingAddons.has(addonId)) {
        return;
      }
      setRetryingAddons((current) => new Set(current).add(addonId));
      try {
        const { response, error } = await ask({
          type: "find_streams",
          video: { type: title.type, id: video.id },
        });
        if (!mounted.current) {
          return;
        }
        // Dropped where the Video changed meanwhile.
        update((groups) => mergeRetryOutcome(groups, addonId, { response, error }));
      } finally {
        if (mounted.current) {
          setRetryingAddons((current) => {
            const next = new Set(current);
            next.delete(addonId);
            return next;
          });
        }
      }
    },
    [ask, retryingAddons, title.type, update, video.id],
  );

  return (
    <MarqueeStreamsScreen
      title={title}
      preview={preview}
      video={video}
      groups={found.groups}
      waiting={found.waiting}
      failure={found.failure}
      onReload={() => setReloadCount((count) => count + 1)}
      retryingAddons={retryingAddons}
      onRetryAddon={(addonId) => void retryAddon(addonId)}
      onOpened={onOpened}
    />
  );
}

/**
 * Marquee Streams picker (`06.jpg`, `docs/design-system.md` §8–§9, #360):
 * - Left: Back, over Title backdrop + wordmark/name + Season/Episode heading.
 * - Right: 936×1032 side `Panel` with Addon filter Chips, verbatim Addon-grouped
 *   `StreamRow`s, and `AddonNotice` rows with **Try again**.
 */
export function MarqueeStreamsScreen({
  title,
  preview,
  video,
  groups: answered,
  waiting = NO_ADDONS,
  failure = null,
  onReload,
  retryingAddons = new Set(),
  onRetryAddon,
  onOpened,
}: {
  title: Title;
  preview?: OpenablePreview | null;
  video: Video;
  /** What the Addons answered; null until there is something to show, or on failure. */
  groups: AddonStreams[] | null;
  /** The Addons still being asked. */
  waiting?: readonly string[];
  failure?: ActionError | null;
  onReload?: () => void;
  retryingAddons?: ReadonlySet<string>;
  onRetryAddon?: (addonId: string) => void;
  onOpened?: () => void;
}) {
  const { snapshot, pop } = useShell();
  const { opening, openingStream, choose } = useStreamChoice(
    title,
    preview,
    video,
    onOpened,
  );
  const [selectedAddon, setSelectedAddon] = useState<string | null>(null);
  const groups = answered ?? NO_GROUPS;
  const ownText = addonTextShown(snapshot);

  const addons = snapshot?.addons ?? [];
  const activeAddon = resolveSelectedAddon(selectedAddon, groups);
  const chips = useMemo(() => addonFilterChips(groups, addons), [addons, groups]);
  const visibleGroups = useMemo(
    () => filterStreamGroups(groups, activeAddon),
    [activeAddon, groups],
  );
  const loading = answered === null && failure === null;
  const owed = waitingLine(waiting.map((addon) => addonLabel(snapshot, addon)));
  const subtitle =
    owed ??
    (loading ? "Looking for Streams…" : streamsPanelSubtitle(groups, activeAddon, addons));
  const empty =
    answered !== null && waiting.length === 0 && activeAddon === null
      ? streamsEmptyState(groups)
      : null;
  const list = answered === null ? null : `from ${activeAddon ?? "every Addon"}`;
  const drawn = useDrawnStreams(visibleGroups, list, (addon, stream) =>
    isPlayingStream(snapshot?.playback, addon, video, stream),
  );

  const screen = useRef<HTMLElement | null>(null);
  const rootRef = useCallback(
    (node: HTMLElement | null) => {
      screen.current = node;
      drawn.ref.current = node;
    },
    [drawn.ref],
  );
  // Once per list, from Back, where the screen opens: a filter change must leave
  // focus on its chip.
  const arrived = answered !== null;
  useLayoutEffect(() => {
    if (arrived) {
      takeFocus(
        screen.current?.querySelector<HTMLElement>(".mq-streams-list button"),
        screen.current?.querySelector(".mq-streams-back button"),
      );
    }
  }, [arrived]);

  // The pressed row turns disabled and may drop focus; a refusal gives it back.
  const pressed = useRef<HTMLElement | null>(null);
  useLayoutEffect(() => {
    if (openingStream) {
      pressed.current =
        screen.current?.querySelector<HTMLElement>('[data-opening="true"]') ?? null;
      return;
    }
    takeFocus(pressed.current);
    pressed.current = null;
  }, [openingStream]);

  return (
    <MarqueeStreamsShell
      rootRef={rootRef}
      title={title}
      preview={preview}
      video={video}
      subtitle={subtitle}
      onBack={pop}
      footer={!ownText && drawn.groups.some((g) => g.streams.length > 0) ? <StreamTextStrip /> : null}
    >
      {loading ? (
        <p className="mq-streams-loading" role="status" data-testid="streams-loading">
          Looking for Streams…
        </p>
      ) : null}

      {/* Always there, so a screen reader hears it change and nothing else. */}
      <p className="mq-visually-hidden" role="status" data-testid="streams-waiting">
        {owed}
      </p>

      {failure ? (
        <div className="mq-streams-empty" role="alert" data-testid="streams-failure">
          <EmptyState
            icon="triangle-alert"
            title="Could not load Streams"
            body={explain(failure)}
            action={
              onReload
                ? { label: "Try again", icon: "arrow-clockwise", onPress: onReload }
                : undefined
            }
          />
        </div>
      ) : null}

      {chips.length > 0 ? (
        <div
          className="mq-streams-filter"
          data-testid="streams-filter"
          data-region="streams-filter"
          data-kind="row"
          data-label="Addon filter"
        >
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
        <div className="mq-streams-empty" data-testid="streams-none">
          <EmptyState icon="film" title={empty.title} body={empty.body} />
        </div>
      ) : (
        drawn.groups.map((group, place) => {
          const total = visibleGroups[place]!.streams.length;
          const addonName = addonLabel(snapshot, group.addon);
          const note = groupAnswerNote(group);
          const showLabel = group.streams.length > 0 || note !== null;
          return (
            <section
              key={group.addon}
              className="mq-streams-group"
              data-testid={`streams-${group.addon}`}
              data-region={`streams:${group.addon}`}
              // A column: Left leaves it for Back from any row.
              data-kind="branch"
              data-label={addonName}
            >
              {showLabel ? <GroupLabel>{addonName}</GroupLabel> : null}

              {group.streams.length > 0 ? (
                <ol className="mq-streams-list">
                  {group.streams.map((stream, index) => {
                    const view = streamRowView(stream);
                    const playing = isPlayingStream(
                      snapshot?.playback,
                      group.addon,
                      video,
                      stream,
                    );
                    const isOpening = openingStream === stream;
                    return (
                      <li
                        key={index}
                        data-testid={`candidate-${group.addon}-${index}`}
                        aria-posinset={index + 1}
                        aria-setsize={total}
                      >
                        <StreamRow
                          name={view.name}
                          facts={streamFactsRow(stream, {
                            ownText,
                            addon: addonName,
                            preferred: snapshot?.preferences,
                          })}
                          fullText={ownText ? undefined : streamFullText(stream)}
                          tier={view.tier}
                          peers={view.peers}
                          size={view.size}
                          source={view.source}
                          marks={view.marks}
                          playing={playing}
                          disabled={opening}
                          opening={isOpening}
                          onPlay={() => void choose(group.addon, stream)}
                        >
                          {isOpening ? (
                            <Badge tone="accent" data-testid="stream-opening">
                              Opening…
                            </Badge>
                          ) : null}
                        </StreamRow>
                      </li>
                    );
                  })}
                </ol>
              ) : null}

              {group.failure ? (
                <div role="alert" data-testid={`streams-failure-${group.addon}`}>
                  <AddonNotice
                    addon={addonName}
                    reason={explain(group.failure)}
                    pending={retryingAddons.has(group.addon)}
                    onRetry={onRetryAddon ? () => onRetryAddon(group.addon) : undefined}
                  />
                </div>
              ) : null}

              {note ? <p className="mq-streams-note">{note}</p> : null}
            </section>
          );
        })
      )}

    </MarqueeStreamsShell>
  );
}

/**
 * Focus a Stream row, unless the person holds focus somewhere other than `from`
 * or something on top has made the level inert.
 */
function takeFocus(row: HTMLElement | null | undefined, from?: Element | null) {
  if (!row?.isConnected || row.closest("[inert]")) {
    return;
  }
  const active = document.activeElement;
  if (active && active !== document.body && active !== from && !active.closest("[inert]")) {
    return;
  }
  focusAndReveal(row);
}

function MarqueeStreamsShell({
  rootRef,
  title,
  preview,
  video,
  subtitle,
  onBack,
  footer,
  children,
}: {
  rootRef?: Ref<HTMLElement>;
  title: Title;
  preview?: OpenablePreview | null;
  video: Video;
  subtitle?: string;
  onBack: () => void;
  footer?: ReactNode;
  children: ReactNode;
}) {
  const subject = streamsSubjectParts(title, preview, video);
  const [backdropSrc, failBackdrop] = useArtChain(titleBackdropCandidates(title, preview));
  const [logoSrc, failLogo] = useLogoArt(titleLogoCandidates(title, preview));
  // A film's heading is its name: it takes the logo's place only where there is none.
  const film = subject.heading === subject.titleName;
  const heading = (
    <h1
      className={
        headingRepeatsLogo(logoSrc?.src ?? null, subject) ? "mq-visually-hidden" : "mq-streams-heading"
      }
      data-testid="streams-heading"
    >
      {subject.heading}
    </h1>
  );

  return (
    <section
      ref={rootRef}
      className="mq-streams-screen"
      data-testid="streams"
      data-region="streams"
      data-kind="branch"
      data-label={`Streams — ${subject.heading}`}
      aria-label={`Streams — ${subject.heading}`}
    >
      <div className="mq-title-backdrop" aria-hidden="true">
        {backdropSrc ? (
          <img
            className="mq-title-backdrop-img"
            src={backdropSrc}
            alt=""
            draggable={false}
            onError={() => failBackdrop(backdropSrc)}
          />
        ) : null}
        <span className="mq-title-scrim mq-title-scrim--left" />
        <span className="mq-title-scrim mq-title-scrim--bottom" />
        <span className="mq-streams-dim" />
      </div>

      {/* The screen's own control, so Right leads into the panel. */}
      <div className="mq-streams-back">
        <IconButton icon="arrow-left" label="Back" kind="glass" size="sm" onClick={onBack} />
      </div>

      <div className="mq-streams-subject">
        {/* One box for the logo or the name, so nothing moves when it arrives or fails. */}
        <div className="mq-streams-logo-box">
          {logoSrc ? (
            <img
              className="mq-streams-logo"
              {...logoSrc}
              alt={subject.titleName}
              draggable={false}
              onError={() => failLogo(logoSrc.src)}
            />
          ) : film ? null : (
            <p className="mq-title-name">{subject.titleName}</p>
          )}
          {film ? heading : null}
        </div>
        {subject.overline ? (
          <p className="mq-streams-overline">{subject.overline}</p>
        ) : null}
        {film ? null : heading}
      </div>

      <div className="mq-streams-panel-slot">
        <Panel
          placement="side"
          title="Streams"
          subtitle={subtitle}
          data-region="streams-panel"
          data-kind="branch"
          data-label="Streams"
          footer={footer}
        >
          {children}
        </Panel>
      </div>
    </section>
  );
}
