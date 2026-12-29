import { useCallback, useEffect, useRef, useState, useSyncExternalStore, type FormEvent } from "react";

import tmdbLogo from "../assets/tmdb-logo.svg";
import { actionKey } from "../core/actionKey";
import type { Destination } from "../core/destinations";
import { explain, type ActionError } from "../core/errors";
import { isTypingTarget, keyIntent } from "../core/input";
import type { HostLink } from "../core/link";
import type { NewLevel } from "../core/navigation";
import { pageAttrs } from "../core/pageLayout";
import { profileGate } from "../core/profileGate";
import { watching } from "../core/playback";
import { useNavigation, type NavigationReads } from "../core/react/useNavigation";
import { useSession } from "../core/react/useSession";
import type { Session, SessionState } from "../core/session";
import { TMDB_NOTICE } from "../core/settingsRegister";
import {
  TMDB_GATE_EMPTY,
  TMDB_GATE_SAVE,
  TMDB_GATE_SAVING,
  TMDB_GATE_TITLE,
  TMDB_GATE_WHERE,
  TMDB_GATE_WHY,
  TMDB_KEY_FIELD_LABEL,
  TMDB_KEY_FIELD_PLACEHOLDER,
  TMDB_KEY_SETTINGS_URL,
  tmdbGate,
  tmdbKeyRequest,
} from "../core/tmdbGate";
import type { DeviceSummary } from "../core/wire";
import { deviceName } from "./deviceName";
import { BrandMark } from "../kit/BrandMark";
import { TextField } from "../kit/TextField";
import { CodeInput } from "../kit/phone/CodeInput";
import { TabBar } from "../kit/phone/TabBar";
import { PhoneButton } from "../kit/phone/controls";
import { Addons } from "./Addons";
import { Discover } from "./Discover";
import { Home } from "./Home";
import { Library } from "./Library";
import { ProfileChooser } from "./Profiles";
import { BackHold } from "./backHold";
import { PlayerStrip } from "./Player";
import { Search } from "./Search";
import { Settings } from "./Settings";
import { armSentinel, decideHistory } from "./history";
import {
  heldTitle,
  isSheetPayload,
  RemoteLevel,
  stremioSignInLevel,
  type RemotePayload,
} from "./levels";
import { pageSurface } from "./pageSurface";
import { failedOpen, playerLevelStale, stripDrawn } from "./playerScreen";
import { sheetLevelStale } from "./playerSheets";
import { cardTitleOf, useMissingStreamPicker } from "./useMissingStreamPicker";

export type RemoteAppProps = {
  /**
   * The Host's one door. The entry point builds it — one socket per page, not
   * one per render — and a test hands in its own.
   */
  link: HostLink;
  /** The Pairing code the page's address carried, when it was scanned. */
  scannedCode?: string;
};

/**
 * The served Remote (ADR-0035 §1, Marquee design-system §11).
 */
export function RemoteApp({ link, scannedCode = "" }: RemoteAppProps) {
  const subscribe = useCallback(
    (handler: () => void) => link.onState(handler),
    [link],
  );
  const read = useCallback(() => link.state(), [link]);
  const linkState = useSyncExternalStore(subscribe, read, read);
  const { session, state } = useSession(link);

  // Kept here so a code is remembered across the gate coming and going.
  const sentCodes = useRef(new Set<string>());

  const [everPaired, setEverPaired] = useState(false);
  useEffect(() => {
    if (linkState.kind === "ready") {
      setEverPaired(true);
    }
  }, [linkState.kind]);

  return <div className="mq-root mq-remote-root">{renderLinkState()}</div>;

  function renderLinkState() {
    switch (linkState.kind) {
      case "connecting":
        return <RemoteNotice title="Connecting" note="Waiting for the Host…" />;
      case "unpaired":
        return (
          <PairingGate
            session={session}
            sessionState={state}
            notice={linkState.notice}
            // Spent once this page has paired with it.
            scannedCode={everPaired ? "" : scannedCode}
            sentCodes={sentCodes.current}
          />
        );
      case "closed":
        return <RemoteNotice title="Not connected" note={linkState.reason} />;
      case "ready":
      case "reconnecting":
        if (linkState.kind === "reconnecting" && !everPaired) {
          return <RemoteNotice title="Connecting" note="Waiting for the Host…" />;
        }
        // Another profile's Remote is a new one: no Level or screen carries over.
        return (
          <PairedRemote
            key={state.person}
            session={session}
            sessionState={state}
            device={linkState.kind === "ready" ? linkState.device : null}
            reconnecting={linkState.kind === "reconnecting"}
          />
        );
    }
  }
}

function PairedRemote({
  session,
  sessionState,
  device,
  reconnecting,
}: {
  session: Session;
  sessionState: SessionState;
  device: DeviceSummary | null;
  reconnecting: boolean;
}) {
  const nav = useNavigation<RemotePayload>();

  // Set-up goes on to the account once this phone has given the key.
  const gate = reconnecting ? "waiting" : tmdbGate(sessionState.snapshot);
  const stremioHeld = sessionState.snapshot?.protection.stremioHeld ?? false;
  const keyAsked = useRef(false);
  useEffect(() => {
    if (gate === "gate") {
      keyAsked.current = true;
    } else if (gate === "ready" && keyAsked.current) {
      keyAsked.current = false;
      if (!stremioHeld) {
        nav.push(stremioSignInLevel());
      }
    }
  }, [gate, stremioHeld, nav]);

  return tmdbGate(sessionState.snapshot) === "gate" ? (
    <TmdbKeyGate session={session} />
  ) : (
    <RemoteRoom
      session={session}
      nav={nav}
      sessionState={sessionState}
      device={device}
      reconnecting={reconnecting}
    />
  );
}

function PairingGate({
  session,
  sessionState,
  notice,
  scannedCode,
  sentCodes,
}: {
  session: Session;
  sessionState: SessionState;
  notice: string;
  scannedCode: string;
  sentCodes: Set<string>;
}) {
  const [code, setCode] = useState(scannedCode);
  const host =
    typeof window !== "undefined" && window.location.host
      ? window.location.host
      : "this Host";

  const pairing = (entry: string) =>
    ({
      type: "pair_device",
      code: entry.trim(),
      name: deviceName(navigator.userAgent, navigator.maxTouchPoints),
    }) as const;
  const waiting = sessionState.pending.has(actionKey(pairing(code)));
  const pair = (entry: string) => {
    sentCodes.add(entry.trim());
    void session.take(pairing(entry));
  };

  return (
    <form
      className="mq-remote-pairing"
      onSubmit={(event) => {
        event.preventDefault();
        pair(code);
      }}
    >
      <div className="mq-remote-pairing-head">
        <BrandMark />
        <h1 className="mq-remote-pairing-title">Pair with your Host</h1>
        <p className="mq-remote-pairing-note">{notice}</p>
      </div>

      <div className="mq-remote-pairing-body">
        <CodeInput
          label="Pairing code"
          value={code}
          onChange={setCode}
          // A typed code goes by itself, once: attempts are limited, so a
          // refused one waits for an edit or for Pair.
          onComplete={(entry) => {
            if (!sentCodes.has(entry)) {
              pair(entry);
            }
          }}
          // Nothing left to type, so no keyboard over the Pair button.
          autoFocus={scannedCode === ""}
          disabled={waiting}
        />

        <p className="mq-remote-pairing-host" data-testid="pairing-host">
          Host {host}
        </p>

        <PhoneButton
          type="submit"
          kind="primary"
          className="mq-remote-pairing-submit"
          disabled={waiting}
        >
          {waiting ? "Pairing…" : "Pair"}
        </PhoneButton>
      </div>

      <RemoteRefusal error={sessionState.error} />

      <p className="mq-remote-pairing-footnote">
        Single-use code from Settings → Remote devices on your Host.
      </p>
    </form>
  );
}

function TmdbKeyGate({ session }: { session: Session }) {
  const inputRef = useRef<HTMLInputElement | null>(null);
  const [draft, setDraft] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<ActionError | null>(null);
  const [emptyError, setEmptyError] = useState<string | null>(null);

  const submit = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (saving) {
      return;
    }
    const action = tmdbKeyRequest(draft);
    if (!action) {
      setError(null);
      setEmptyError(TMDB_GATE_EMPTY);
      inputRef.current?.focus();
      return;
    }
    setEmptyError(null);
    setError(null);
    setSaving(true);
    const outcome = await session.ask(action);
    setSaving(false);
    if (outcome.interrupted) {
      return;
    }
    if (outcome.error) {
      setError(outcome.error);
      inputRef.current?.focus();
      return;
    }
    setDraft("");
  };

  const fieldError = emptyError ?? (error ? explain(error) : null);

  return (
    <form
      className="mq-remote-pairing mq-remote-key-gate"
      data-testid="remote-tmdb-gate"
      onSubmit={(event) => void submit(event)}
      noValidate
    >
      <div className="mq-remote-pairing-head">
        <BrandMark />
        <h1 className="mq-remote-pairing-title">{TMDB_GATE_TITLE}</h1>
        <p className="mq-remote-pairing-note">{TMDB_GATE_WHY}</p>
      </div>

      <div className="mq-remote-key-gate-body">
        <TextField
          ref={inputRef}
          id="remote-gate-tmdb-key"
          label={TMDB_KEY_FIELD_LABEL}
          placeholder={TMDB_KEY_FIELD_PLACEHOLDER}
          masked
          autoFocus
          readOnly={saving}
          value={draft}
          onChange={(next) => {
            setDraft(next);
            if (emptyError) {
              setEmptyError(null);
            }
          }}
          error={fieldError}
        />

        <PhoneButton
          type="submit"
          kind="primary"
          className="mq-remote-pairing-submit"
          disabled={saving}
        >
          {saving ? TMDB_GATE_SAVING : TMDB_GATE_SAVE}
        </PhoneButton>
      </div>

      <p className="mq-remote-pairing-footnote">
        {TMDB_GATE_WHERE}{" "}
        <a
          className="mq-remote-key-gate-url"
          href={TMDB_KEY_SETTINGS_URL}
          target="_blank"
          rel="noreferrer"
        >
          {TMDB_KEY_SETTINGS_URL}
        </a>
      </p>

      <footer className="mq-remote-key-gate-attribution">
        <img
          src={tmdbLogo}
          alt="The Movie Database (TMDB)"
          className="mq-remote-tmdb-logo"
        />
        <p className="mq-remote-pairing-footnote">{TMDB_NOTICE}</p>
      </footer>
    </form>
  );
}

function RemoteRoom({
  session,
  nav,
  sessionState,
  device,
  reconnecting,
}: {
  session: Session;
  nav: NavigationReads<RemotePayload>;
  sessionState: SessionState;
  device: DeviceSummary | null;
  reconnecting: boolean;
}) {
  const [held, setHeld] = useState(false);
  // With nobody open there is nothing but the question and what it pushes.
  const nobody = profileGate(sessionState.snapshot);

  useEffect(() => {
    armSentinel(window.history, true);
  }, [nav.state]);

  useEffect(() => {
    const onPop = () => {
      if (decideHistory(window.history.state, true, nav.canGoBack) === "back") {
        if (held) {
          armSentinel(window.history, true);
        } else {
          nav.back();
        }
      }
    };
    window.addEventListener("popstate", onPop);
    return () => window.removeEventListener("popstate", onPop);
  }, [nav, held]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const intent = keyIntent(event.key, isTypingTarget(event.target));
      if (intent === "back" && nav.canGoBack && !held) {
        event.preventDefault();
        nav.back();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [nav, held]);

  const refusal = sessionState.error;
  const hostPlayback = sessionState.snapshot?.playback ?? null;
  const playback = hostPlayback?.state ?? "idle";
  const failed = failedOpen(hostPlayback) !== null;
  const drawn = nav.levels.filter(
    (held) =>
      !playerLevelStale(held.payload, playback, failed) &&
      !sheetLevelStale(held.payload, hostPlayback, failed),
  );
  const level = drawn[drawn.length - 1] ?? null;

  useMissingStreamPicker({
    session,
    state: sessionState,
    levelKind: level?.payload.kind ?? null,
    cardTitle: cardTitleOf(level),
    push: nav.push,
  });

  const sheetOpen = level ? isSheetPayload(level.payload) : false;
  const under = sheetOpen ? (drawn[drawn.length - 2] ?? null) : null;
  const showDestination = level === null || (sheetOpen && under === null);
  const isPlayerTop =
    level?.payload.kind === "player" || level?.payload.kind === "sheet";
  const showTabBar = !isPlayerTop && !nobody;
  const shownLevels = drawn.filter((held) => held === level || held === under);

  const surface = pageSurface(nav.destination, level?.payload.kind ?? null);

  const watchingIds = useRef(new Set<string>());
  useEffect(() => {
    const live = watching(playback);
    for (const held of nav.levels) {
      if ((live || failed) && held.payload.kind === "player") {
        watchingIds.current.add(held.id);
      }
    }
    const stale = nav.levels.find(
      (held) =>
        playerLevelStale(held.payload, playback, failed) &&
        watchingIds.current.has(held.id),
    );
    if (stale) {
      nav.removeFrom(stale.id);
    }
    const dropped = nav.levels.find((held) =>
      sheetLevelStale(held.payload, hostPlayback, failed),
    );
    if (dropped) {
      nav.remove(dropped.id);
    }
  }, [nav, hostPlayback, playback, failed]);

  return (
    <BackHold.Provider value={setHeld}>
    <div className="mq-remote-room" {...pageAttrs(surface)}>
      <div className="mq-remote-viewport">
        {reconnecting ? (
          <div className="mq-remote-reconnecting" role="status">
            <span>{device ? device.name : "Remote"}</span>
            <span>Reconnecting…</span>
          </div>
        ) : null}

        <main className="mq-remote-screen">
          {showDestination && nobody ? (
            <ProfileChooser session={session} state={sessionState} push={nav.push} />
          ) : showDestination ? (
            <div inert={sheetOpen || undefined} aria-hidden={sheetOpen || undefined}>
              <RemoteDestination
                destination={nav.destination}
                session={session}
                state={sessionState}
                deviceId={device?.id ?? null}
                choose={nav.choose}
                push={nav.push}
              />
            </div>
          ) : null}

          {shownLevels.map((held) => {
            const isUnder = held !== level;
            return (
              <div
                key={held.id}
                inert={isUnder || undefined}
                aria-hidden={isUnder || undefined}
              >
                <RemoteLevel
                  level={held}
                  session={session}
                  state={sessionState}
                  deviceId={device?.id ?? null}
                  push={nav.push}
                  pop={nav.pop}
                />
              </div>
            );
          })}

          <RemoteRefusal error={refusal} />
        </main>
      </div>

      <div
        className="mq-remote-dock"
        inert={sheetOpen || held || undefined}
        aria-hidden={sheetOpen || undefined}
      >
        {stripDrawn(drawn) ? (
          <PlayerStrip
            session={session}
            title={heldTitle(drawn)}
            push={nav.push}
          />
        ) : null}

        {showTabBar ? (
          <TabBar active={nav.destination} onSelect={nav.choose} />
        ) : null}
      </div>
    </div>
    </BackHold.Provider>
  );
}

function RemoteDestination({
  destination,
  session,
  state,
  deviceId,
  choose,
  push,
}: {
  destination: Destination;
  session: Session;
  state: SessionState;
  deviceId: string | null;
  choose: (destination: Destination) => void;
  push: (level: NewLevel<RemotePayload>) => string;
}) {
  switch (destination) {
    case "home":
      return <Home session={session} state={state} push={push} choose={choose} />;
    case "discover":
      return <Discover session={session} state={state} push={push} />;
    case "search":
      return <Search session={session} state={state} push={push} />;
    case "library":
      return <Library session={session} state={state} push={push} />;
    case "addons":
      return <Addons session={session} state={state} push={push} />;
    case "settings":
      return (
        <Settings
          session={session}
          state={state}
          deviceId={deviceId}
          push={push}
        />
      );
  }
}

function RemoteNotice({ title, note }: { title: string; note: string }) {
  return (
    <main className="mq-remote-waiting">
      <BrandMark />
      <h1 className="mq-remote-waiting-title">{title}</h1>
      <p className="mq-remote-waiting-note">{note}</p>
    </main>
  );
}

function RemoteRefusal({ error }: { error: ActionError | null }) {
  // Another client changed the profile under the question: nothing to tell.
  if (!error || error.kind === "profile_changed") {
    return null;
  }
  return (
    <p role="alert" className="mq-remote-refusal">
      {explain(error)}
    </p>
  );
}
