import { useState } from "react";

import { libraryPreview } from "../core/accountLibrary";
import { continueSubject, librarySubject, type CardSubject } from "../core/cardMenu";
import { explain, type ActionError } from "../core/errors";
import type { Level, NewLevel } from "../core/navigation";
import type { PreferenceSubLevelId } from "../core/marqueeSettings";
import type { Session, SessionState } from "../core/session";
import { continueOpening, type RowGridSource } from "../core/rowGrid";
import type { SettingsCategoryId } from "../core/settingsRegister";
import { isMetaPreview } from "../core/title";
import type {
  Action,
  ContinueEntry,
  LibraryEntry,
  MetaPreview,
  Title,
  Video,
} from "../core/wire";
import { Confirm } from "../kit/Confirm";
import { AddonDetails } from "./Addons";
import { CardMenu } from "./CardMenu";
import { DiscoverSheet, type RemoteDiscoverMenu } from "./DiscoverSheet";
import { PlayerCard } from "./Player";
import { RowGridScreen } from "./RowGridScreen";
import { PlayerSheets } from "./PlayerSheets";
import { ProfileChooser, ProfilePin, ProfileSignIn } from "./Profiles";
import { PreferenceSubLevel, SettingsLeaf } from "./Settings";
import { StreamsScreen } from "./StreamsScreen";
import { StremioSignInLevel } from "./StremioSignInLevel";
import { TitleScreen } from "./TitleScreen";
import { playerLevel, type RemotePlayer } from "./playerScreen";
import type { RemoteSheet } from "./playerSheets";
import { streamsLevelFor } from "./titleScreen";

export type RemoteTitle = {
  addon: string | null;
  id: string;
  type: string;
  name: string;
  preview?: MetaPreview;
  /** The card's logo, held apart: a Continue watching card has no full preview. */
  logo?: string | null;
};

export type RemoteConfirm = {
  id: string;
  title: string;
  body: string;
  confirmLabel: string;
  action: Action;
};

export type RemotePayload =
  | { kind: "title"; title: RemoteTitle; answer: Title | null }
  | { kind: "streams"; title: Title; video: Video }
  /** A row opened as a whole grid; `name` is the row as *See all of …* says it. */
  | { kind: "row-grid"; source: RowGridSource; name: string }
  | { kind: "addon-details"; addonId: string }
  | { kind: "settings"; category: SettingsCategoryId }
  | { kind: "settings-pref"; subLevel: PreferenceSubLevelId }
  | { kind: "confirm"; confirm: RemoteConfirm }
  /** A card's menu, over the screen that holds the card. */
  | {
      kind: "card-menu";
      subject: CardSubject;
      card: HTMLElement;
      /** The Title level *Details* opens; null where no Addon opens it. */
      details: NewLevel<RemotePayload> | null;
    }
  /** The sign-in, offered over the page that needs the account. */
  | { kind: "stremio-sign-in" }
  /** Who is watching, opened to switch; its PIN keys and its sign-in. */
  | { kind: "profiles" }
  | { kind: "profile-pin"; profile: string }
  | { kind: "profile-sign-in" }
  | RemoteDiscoverMenu
  | RemotePlayer
  | RemoteSheet;

export function isSheetPayload(payload: RemotePayload): boolean {
  return (
    payload.kind === "sheet" ||
    payload.kind === "confirm" ||
    payload.kind === "card-menu" ||
    payload.kind === "discover-menu"
  );
}

export function levelTitle(payload: RemotePayload): Title | null {
  switch (payload.kind) {
    case "title":
      return payload.answer;
    case "streams":
      return payload.title;
    case "player":
    case "sheet":
      return payload.title;
    default:
      return null;
  }
}

export function heldTitle(
  levels: ReadonlyArray<Level<RemotePayload>>,
): Title | null {
  for (let index = levels.length - 1; index >= 0; index -= 1) {
    const title = levelTitle(levels[index]!.payload);
    if (title) {
      return title;
    }
  }
  return null;
}

export function titleLevel(title: RemoteTitle): NewLevel<RemotePayload> {
  return {
    name: "Title",
    kind: "overlay",
    payload: { kind: "title", title, answer: null },
  };
}

export function titleLevelOf(
  addon: string | null,
  meta: { id: string; type: string; name: string; logo?: string | null },
): NewLevel<RemotePayload> {
  return titleLevel({
    addon,
    id: meta.id,
    type: meta.type,
    name: meta.name,
    ...(meta.logo ? { logo: meta.logo } : {}),
    ...(addon !== null && isMetaPreview(meta) ? { preview: meta } : {}),
  });
}

/** A row's *See all*: its grid, over the screen that holds the row. */
export function rowGridLevel(source: RowGridSource, name: string): NewLevel<RemotePayload> {
  return { name: `All of ${name}`, kind: "overlay", payload: { kind: "row-grid", source, name } };
}

/** A Continue watching card's menu. */
export function cardMenuLevel(entry: ContinueEntry, card: HTMLElement): NewLevel<RemotePayload> {
  return menuLevel(continueSubject(entry), card, continueLevel(entry));
}

/** A Library card's menu. */
export function libraryCardMenuLevel(
  entry: LibraryEntry,
  card: HTMLElement,
  addon: string | null,
): NewLevel<RemotePayload> {
  const details = addon === null ? null : titleLevelOf(addon, libraryPreview(entry));
  return menuLevel(librarySubject(entry), card, details);
}

function menuLevel(
  subject: CardSubject,
  card: HTMLElement,
  details: NewLevel<RemotePayload> | null,
): NewLevel<RemotePayload> {
  return {
    name: "Card menu",
    kind: "overlay",
    payload: { kind: "card-menu", subject, card, details },
  };
}

export function stremioSignInLevel(): NewLevel<RemotePayload> {
  return { name: "Sign in to Stremio", kind: "overlay", payload: { kind: "stremio-sign-in" } };
}

/** A Continue watching entry's Title, as its row and its grid both open it. */
export function continueLevel(entry: ContinueEntry): NewLevel<RemotePayload> {
  const { addon, preview } = continueOpening(entry);
  return titleLevelOf(addon, preview);
}

export function RemoteLevel({
  level,
  session,
  state,
  deviceId = null,
  push,
  pop,
}: {
  level: Level<RemotePayload>;
  session: Session;
  state: SessionState;
  deviceId?: string | null;
  push: (level: NewLevel<RemotePayload>) => string;
  pop: () => void;
}) {
  const { payload } = level;

  switch (payload.kind) {
    case "title":
      return (
        <TitleScreen
          levelId={level.id}
          card={payload.title}
          answer={payload.answer}
          session={session}
          state={state}
          push={push}
          pop={pop}
        />
      );
    case "row-grid":
      return (
        <RowGridScreen
          source={payload.source}
          session={session}
          state={state}
          push={push}
          pop={pop}
        />
      );
    case "streams":
      return (
        <StreamsScreen
          title={payload.title}
          video={payload.video}
          session={session}
          state={state}
          pop={pop}
          onOpened={() => {
            pop();
            push(playerLevel(payload.title));
          }}
        />
      );
    case "addon-details":
      return (
        <AddonDetails
          addonId={payload.addonId}
          session={session}
          state={state}
          push={push}
          pop={pop}
        />
      );
    case "settings":
      return (
        <SettingsLeaf
          category={payload.category}
          session={session}
          state={state}
          deviceId={deviceId}
          push={push}
          pop={pop}
        />
      );
    case "settings-pref":
      return (
        <PreferenceSubLevel
          subLevel={payload.subLevel}
          session={session}
          state={state}
          pop={pop}
        />
      );
    case "card-menu": {
      const { details } = payload;
      return (
        <CardMenu
          subject={payload.subject}
          card={payload.card}
          session={session}
          state={state}
          pop={pop}
          openDetails={details === null ? null : () => push(details)}
          signIn={() => push(stremioSignInLevel())}
        />
      );
    }
    case "stremio-sign-in":
      return <StremioSignInLevel session={session} state={state} pop={pop} />;
    case "profiles":
      return <ProfileChooser session={session} state={state} push={push} onClose={pop} />;
    case "profile-pin":
      return (
        <ProfilePin
          profileId={payload.profile}
          session={session}
          state={state}
          push={push}
          pop={pop}
        />
      );
    case "profile-sign-in":
      return <ProfileSignIn session={session} state={state} pop={pop} />;
    case "discover-menu":
      return (
        <DiscoverSheet
          menu={payload.menu}
          addonId={payload.addonId}
          session={session}
          state={state}
          pop={pop}
        />
      );
    case "confirm":
      return (
        <ConfirmLevel
          confirm={payload.confirm}
          session={session}
          pop={pop}
        />
      );
    case "player":
      return (
        <PlayerCard
          title={payload.title}
          session={session}
          push={push}
          pop={pop}
        />
      );
    case "sheet":
      return (
        <PlayerSheets
          plate={payload.plate}
          title={payload.title}
          session={session}
          state={state}
          onClose={pop}
          onEpisode={(title, video) => {
            pop();
            push(streamsLevelFor(title, video));
          }}
        />
      );
  }
}

function ConfirmLevel({
  confirm,
  session,
  pop,
}: {
  confirm: RemoteConfirm;
  session: Session;
  pop: () => void;
}) {
  const [error, setError] = useState<ActionError | null>(null);
  const [pending, setPending] = useState(false);

  const answer = async () => {
    if (pending) {
      return;
    }
    setError(null);
    setPending(true);
    const outcome = await session.ask(confirm.action);
    setPending(false);
    if (outcome.error) {
      setError(outcome.error);
      return;
    }
    pop();
  };

  return (
    <div data-testid={confirm.id}>
      <Confirm
        title={confirm.title}
        body={
          <>
            <p>{confirm.body}</p>
            {error ? (
              <p role="alert" className="mq-remote-inline-error">
                {explain(error)}
              </p>
            ) : null}
          </>
        }
        confirmLabel={confirm.confirmLabel}
        cancelLabel="Cancel"
        danger
        pending={pending}
        onConfirm={() => void answer()}
        onCancel={pop}
      />
    </div>
  );
}
