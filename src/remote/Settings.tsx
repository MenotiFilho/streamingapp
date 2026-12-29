import { useRef, useState, type FormEvent } from "react";

import tmdbLogo from "../assets/tmdb-logo.svg";
import {
  AUTOPLAY_SWITCH_LABEL,
  bufferMegabytesChoices,
  STREAM_BUFFER_SECONDS,
  SUBTITLE_COLORS,
  TORRENT_CACHE_HEAD,
  torrentCacheChoices,
  TORRENT_FETCH_NOTE,
  UP_NEXT_PLAYBACK_CHOICES,
  autoplayOn,
  bufferMegabytesPreset,
  bufferSecondsPreset,
  colorSelected,
  formatBufferMegabytes,
  formatBufferSeconds,
  formatTorrentCache,
  heldPreferences,
  subtitleColorRequest,
  subtitleScaleRequest,
  torrentCachePreset,
  torrentCacheRequest,
} from "../core/controls";
import { explain, type ActionError } from "../core/errors";
import { mayManageAddons, playingNow, profileLabel, switchable } from "../core/profileGate";
import { down, rows, tick, untick, up, type LanguageKind } from "../core/languageList";
import {
  FOLLOW_THE_FILE,
  followTheFileLine,
} from "../core/languages";
import {
  PREFERENCE_SUB_LEVELS,
  activeFeaturedKey,
  clampPreviewScale,
  featuredCatalogAction,
  featuredCatalogChoices,
  metadataSourceAction,
  metadataSourceChoices,
  metadataSourceNotes,
  modeAction,
  modeChoices,
  formatDeviceDetail,
  preferenceListEntries,
  preferenceSwitchAction,
  type PreferenceSwitchId,
  type PreferenceSubLevelId,
} from "../core/marqueeSettings";
import type { NewLevel } from "../core/navigation";
import { useLanguageList } from "../core/react/useLanguageList";
import { useStreamBuffer } from "../core/react/useStreamBuffer";
import type { Session, SessionState } from "../core/session";
import {
  LICENCE,
  NO_CATALOG,
  SETTINGS_CATEGORIES,
  TMDB_NOTICE,
  protectionLedger,
  settingsLevelId,
  unknownColorLabel,
  type SettingsCategoryId,
} from "../core/settingsRegister";
import { tmdbKeyRequest, tmdbSubmitLabel } from "../core/tmdbGate";
import type { Action } from "../core/wire";
import { Chip } from "../kit/Chip";
import { EmptyState } from "../kit/EmptyState";
import { FirewallHint } from "../kit/FirewallHint";
import { GroupLabel } from "../kit/GroupLabel";
import { PairingCode } from "../kit/PairingCode";
import { RankedRow } from "../kit/RankedRow";
import { SizeStepper } from "../kit/SizeStepper";
import { TextField } from "../kit/TextField";
import { Icon, type IconName } from "../kit/icons";
import { PhoneHeader } from "../kit/phone/PhoneHeader";
import { PhoneListRow } from "../kit/phone/PhoneListRow";
import { PhoneSwitchRow } from "../kit/phone/PhoneSwitchRow";
import { PhoneButton, PhoneIconButton } from "../kit/phone/controls";
import { AddonSyncOffer } from "./AddonSync";
import type { RemotePayload } from "./levels";
import {
  SETTINGS_WAITING,
  STREMIO_EMAIL_LABEL,
  STREMIO_EMAIL_PLACEHOLDER,
  STREMIO_PASSWORD_LABEL,
  STREMIO_PASSWORD_PLACEHOLDER,
  STREMIO_SIGN_IN,
  STREMIO_SIGN_OUT,
  TMDB_FIELD_LABEL,
  TMDB_FIELD_PLACEHOLDER,
  revokeLevel,
  settingsCategoryOf,
  settingsLevel,
  signInRequest,
  signOutLevel,
} from "./settingsScreen";
import { profilesLevel } from "./Profiles";
import { useStremioAccount } from "../core/react/useStremioAccount";
import { accountView } from "../core/stremioAccount";
import { AccountIdentity } from "../kit/AccountIdentity";
import { StremioSignIn } from "./StremioSignIn";

export type SettingsProps = {
  session: Session;
  state: SessionState;
  deviceId: string | null;
  push: (level: NewLevel<RemotePayload>) => string;
};

function categoryIcon(id: SettingsCategoryId): IconName {
  switch (id) {
    case "credentials":
      return "key";
    case "preferences":
      return "sliders-horizontal";
    case "remote-devices":
      return "device";
    case "about":
      return "info";
  }
}

export function Settings({ state, push }: SettingsProps) {
  const snapshot = state.snapshot;
  const openProfile = switchable(snapshot)
    ? snapshot?.profiles.find((profile) => profile.id === snapshot.openProfile)
    : undefined;
  const [stopFirst, setStopFirst] = useState(false);
  const playing = playingNow(snapshot?.playback);
  // Said for this playback only.
  if (stopFirst && !playing) {
    setStopFirst(false);
  }
  const ledger = snapshot ? protectionLedger(snapshot.protection) : null;
  const pairedCount = snapshot?.devices.length ?? 0;

  const valueFor = (id: SettingsCategoryId): string => {
    switch (id) {
      case "credentials":
        return ledger?.backend ?? "";
      case "preferences":
        return autoplayOn(snapshot) ? "Autoplay on" : "Autoplay off";
      case "remote-devices":
        return `${pairedCount} paired`;
      case "about":
        return snapshot?.hostVersion ? `v${snapshot.hostVersion}` : "";
    }
  };

  return (
    <section
      className="mq-remote-screen"
      aria-label="Settings"
      data-testid="remote-settings"
    >
      <header className="mq-remote-large-head">
        <div className="mq-remote-large-head-titles">
          <h1 className="mq-remote-large-title">Settings</h1>
        </div>
      </header>

      {snapshot === null ? (
        <p className="mq-remote-waiting" role="status">
          {SETTINGS_WAITING}
        </p>
      ) : (
        <div className="mq-remote-body">
          {openProfile ? (
            <div className="mq-remote-list-card" data-testid="settings-switch-profile">
              <PhoneListRow
                kind="value"
                icon="users"
                label="Switch profile"
                value={profileLabel(openProfile)}
                onPress={() => (playing ? setStopFirst(true) : push(profilesLevel()))}
              />
            </div>
          ) : null}
          {stopFirst && playing ? (
            <p role="alert" className="mq-remote-inline-error">
              {explain({ kind: "switch_while_playing" })}
            </p>
          ) : null}
          <div className="mq-remote-list-card">
            {SETTINGS_CATEGORIES.map((category) => (
              <div key={category.id} data-testid={`settings-category-${category.id}`}>
                <PhoneListRow
                  kind="value"
                  icon={categoryIcon(category.id)}
                  label={category.title}
                  value={valueFor(category.id)}
                  onPress={() => push(settingsLevel(category))}
                />
              </div>
            ))}
          </div>
        </div>
      )}
    </section>
  );
}

export function SettingsLeaf({
  category,
  session,
  state,
  deviceId,
  push,
  pop,
}: {
  category: SettingsCategoryId;
  session: Session;
  state: SessionState;
  deviceId: string | null;
  push: (level: NewLevel<RemotePayload>) => string;
  pop: () => void;
}) {
  const meta = settingsCategoryOf(category);

  return (
    <section
      className="mq-remote-screen"
      aria-label={meta.title}
      data-testid={settingsLevelId(meta)}
    >
      <PhoneHeader title={meta.title} subtitle="Settings" onBack={pop} />

      {state.snapshot === null ? (
        <p className="mq-remote-waiting" role="status">
          {SETTINGS_WAITING}
        </p>
      ) : category === "credentials" ? (
        <CredentialsLeaf session={session} state={state} push={push} />
      ) : category === "preferences" ? (
        <PreferencesLeaf session={session} state={state} push={push} />
      ) : category === "remote-devices" ? (
        <DevicesLeaf state={state} deviceId={deviceId} push={push} />
      ) : (
        <AboutLeaf version={state.snapshot.hostVersion} />
      )}
    </section>
  );
}

function CredentialsLeaf({
  session,
  state,
  push,
}: {
  session: Session;
  state: SessionState;
  push: (level: NewLevel<RemotePayload>) => string;
}) {
  const snapshot = state.snapshot!;
  const ledger = protectionLedger(snapshot.protection);

  const tmdbInputRef = useRef<HTMLInputElement | null>(null);
  const [tmdbDraft, setTmdbDraft] = useState("");
  const [tmdbError, setTmdbError] = useState<ActionError | null>(null);
  const [tmdbBusy, setTmdbBusy] = useState(false);

  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [stremioError, setStremioError] = useState<ActionError | null>(null);
  const [stremioBusy, setStremioBusy] = useState(false);
  const account = useStremioAccount({
    ask: session.ask,
    held: state.snapshot?.protection.stremioHeld ?? false,
    revision: state.snapshot?.accountRevision ?? 0,
  });

  const saveTmdb = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (tmdbBusy) {
      return;
    }
    const action = tmdbKeyRequest(tmdbDraft);
    if (!action) {
      if (snapshot.protection.tmdbHeld) {
        tmdbInputRef.current?.focus();
      }
      return;
    }
    setTmdbError(null);
    setTmdbBusy(true);
    const outcome = await session.ask(action);
    setTmdbBusy(false);
    if (outcome.interrupted) {
      return;
    }
    if (outcome.error) {
      setTmdbError(outcome.error);
      return;
    }
    setTmdbDraft("");
  };

  const signIn = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    const action = signInRequest(email, password);
    if (!action || stremioBusy) {
      return;
    }
    setStremioError(null);
    setStremioBusy(true);
    const outcome = await session.ask(action);
    setStremioBusy(false);
    if (outcome.interrupted) {
      return;
    }
    if (outcome.error) {
      setStremioError(outcome.error);
      return;
    }
    setEmail("");
    setPassword("");
  };

  return (
    <div className="mq-remote-body">
      <GroupLabel>Host ledger</GroupLabel>
      <div className="mq-remote-facts-card" data-testid="credentials-ledger">
        <div className="mq-remote-fact-row">
          <span className="mq-remote-fact-label">Secret store</span>
          <span className="mq-remote-fact-value">{ledger.backend}</span>
        </div>
        <div className="mq-remote-fact-row">
          <span className="mq-remote-fact-label">TMDB key</span>
          <span className="mq-remote-fact-value">{ledger.tmdb}</span>
        </div>
        <div className="mq-remote-fact-row">
          <span className="mq-remote-fact-label">Stremio account</span>
          <span className="mq-remote-fact-value">{ledger.stremio}</span>
        </div>
      </div>

      <GroupLabel>TMDB</GroupLabel>
      <form className="mq-remote-settings-group" onSubmit={saveTmdb}>
        <TextField
          ref={tmdbInputRef}
          label={TMDB_FIELD_LABEL}
          placeholder={TMDB_FIELD_PLACEHOLDER}
          masked
          value={tmdbDraft}
          onChange={setTmdbDraft}
          error={tmdbError ? explain(tmdbError) : null}
          disabled={tmdbBusy}
        />
        <div className="mq-remote-action-row">
          <PhoneButton type="submit" kind="primary" disabled={tmdbBusy}>
            {tmdbSubmitLabel(snapshot.protection.tmdbHeld, tmdbBusy)}
          </PhoneButton>
        </div>
      </form>

      <GroupLabel>Stremio account</GroupLabel>
      {snapshot.protection.stremioHeld ? (
        <div className="mq-remote-addon-card">
          <AccountIdentity view={accountView(account)} />
          <p className="mq-remote-large-subtitle">
            Signed in on this Host. Signing out removes the stored token and leaves watch
            progress untouched.
          </p>
          <PhoneButton kind="danger" onClick={() => push(signOutLevel())}>
            {STREMIO_SIGN_OUT}
          </PhoneButton>
        </div>
      ) : (
        <StremioSignIn session={session} state={state}>
          <form className="mq-remote-settings-group" onSubmit={signIn}>
            <TextField
              label={STREMIO_EMAIL_LABEL}
              type="email"
              autoComplete="email"
              placeholder={STREMIO_EMAIL_PLACEHOLDER}
              value={email}
              onChange={setEmail}
              disabled={stremioBusy}
            />
            <TextField
              label={STREMIO_PASSWORD_LABEL}
              type="password"
              autoComplete="current-password"
              placeholder={STREMIO_PASSWORD_PLACEHOLDER}
              value={password}
              onChange={setPassword}
              disabled={stremioBusy}
            />
            {stremioError ? (
              <p role="alert" className="mq-remote-inline-error">
                {explain(stremioError)}
              </p>
            ) : null}
            <PhoneButton type="submit" kind="primary" disabled={stremioBusy}>
              {stremioBusy ? "Signing in…" : STREMIO_SIGN_IN}
            </PhoneButton>
          </form>
        </StremioSignIn>
      )}
      {mayManageAddons(snapshot) ? <AddonSyncOffer session={session} state={state} /> : null}
    </div>
  );
}

function PreferencesLeaf({
  session,
  state,
  push,
}: {
  session: Session;
  state: SessionState;
  push: (level: NewLevel<RemotePayload>) => string;
}) {
  const snapshot = state.snapshot!;
  const entries = preferenceListEntries(snapshot);
  const [busySwitch, setBusySwitch] = useState<PreferenceSwitchId | null>(null);
  const [error, setError] = useState<ActionError | null>(null);

  const toggleSwitch = async (id: PreferenceSwitchId, next: boolean) => {
    setError(null);
    setBusySwitch(id);
    const outcome = await session.ask(preferenceSwitchAction(id, next));
    setBusySwitch(null);
    if (outcome.error) {
      setError(outcome.error);
    }
  };

  return (
    <div className="mq-remote-body" data-testid="preferences-list">
      <div className="mq-remote-list-card">
        {entries.map((entry) =>
          entry.kind === "switch" ? (
            <div key={entry.id} data-testid={`pref-row-${entry.id}`}>
              <PhoneListRow
                kind="switch"
                icon={entry.icon}
                label={entry.label}
                description={entry.description}
                checked={entry.checked}
                disabled={busySwitch === entry.id}
                onChange={(next) => void toggleSwitch(entry.id, next)}
              />
            </div>
          ) : (
            <div key={entry.id} data-testid={`pref-row-${entry.id}`}>
              <PhoneListRow
                kind="value"
                icon={entry.icon}
                label={entry.label}
                value={entry.value}
                onPress={() =>
                  push({
                    name: PREFERENCE_SUB_LEVELS[entry.subLevel].title,
                    kind: "overlay",
                    payload: { kind: "settings-pref", subLevel: entry.subLevel },
                  })
                }
              />
            </div>
          ),
        )}
      </div>

      {error ? (
        <p role="alert" className="mq-remote-inline-error">
          {explain(error)}
        </p>
      ) : null}
    </div>
  );
}

function DevicesLeaf({
  state,
  deviceId,
  push,
}: {
  state: SessionState;
  deviceId: string | null;
  push: (level: NewLevel<RemotePayload>) => string;
}) {
  const snapshot = state.snapshot!;
  const devices = snapshot.devices;

  return (
    <div className="mq-remote-body">
      <GroupLabel>Pair another device</GroupLabel>
      <PairingCode
        code={snapshot.pairingCode}
        address={snapshot.address}
        otherAddresses={snapshot.otherAddresses}
        namedAddress={snapshot.namedAddress}
      />
      {/* The command is for this computer's terminal, so the phone leaves it there. */}
      <FirewallHint onWindows={snapshot.onWindows} />

      <GroupLabel>Paired devices</GroupLabel>
      {devices.length === 0 ? (
        <EmptyState
          icon="device"
          title="No paired devices"
          body="Enter the code above on a phone or tablet on the same network."
        />
      ) : (
        <div className="mq-remote-list-card" data-testid="paired-devices-list">
          {devices.map((summary) => {
            const isCurrent = deviceId !== null && summary.id === deviceId;
            const detail = formatDeviceDetail(summary, Date.now());
            return (
              <div
                key={summary.id}
                className="mq-remote-device-row"
                data-testid={`device-${summary.id}`}
              >
                <span
                  className="mq-remote-device-tile"
                  data-testid={`device-tile-${summary.id}`}
                  aria-hidden="true"
                >
                  <Icon name="device" size={24} />
                </span>
                <div className="mq-remote-device-info">
                  <span className="mq-remote-device-name">{summary.name}</span>
                  <span
                    className="mq-remote-device-detail"
                    data-current={isCurrent ? "true" : undefined}
                  >
                    {isCurrent ? `This device · ${detail}` : detail}
                  </span>
                </div>
                <PhoneIconButton
                  icon="trash"
                  label={`Revoke ${summary.name}`}
                  kind="ghost"
                  onClick={() => push(revokeLevel(summary, Date.now()))}
                />
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}

function AboutLeaf({ version }: { version?: string }) {
  return (
    <div className="mq-remote-body" data-testid="about-leaf">
      <div className="mq-remote-about-tmdb">
        <img
          src={tmdbLogo}
          alt="The Movie Database (TMDB)"
          className="mq-remote-tmdb-logo"
        />
        <p className="mq-remote-about-copy">{TMDB_NOTICE}</p>
      </div>

      {version ? (
        <div className="mq-remote-facts-card">
          <div className="mq-remote-fact-row" data-testid="about-version">
            <span className="mq-remote-fact-label">streamingapp</span>
            <span className="mq-remote-fact-value">{`v${version}`}</span>
          </div>
        </div>
      ) : null}

      <h2 className="mq-remote-section-title">Licences</h2>
      <p className="mq-remote-about-copy">{LICENCE}</p>
    </div>
  );
}

export function PreferenceSubLevel({
  subLevel,
  session,
  state,
  pop,
}: {
  subLevel: PreferenceSubLevelId;
  session: Session;
  state: SessionState;
  pop: () => void;
}) {
  switch (subLevel) {
    case "subtitle-languages":
      return (
        <LanguagesSubLevel
          kind="subtitle"
          session={session}
          state={state}
          pop={pop}
        />
      );
    case "audio-languages":
      return (
        <LanguagesSubLevel
          kind="audio"
          session={session}
          state={state}
          pop={pop}
        />
      );
    case "subtitle-appearance":
      return <SubtitleAppearanceSubLevel session={session} state={state} pop={pop} />;
    case "stream-buffer":
      return <StreamBufferSubLevel session={session} state={state} pop={pop} />;
    case "up-next":
      return <UpNextSubLevel session={session} state={state} pop={pop} />;
    case "metadata-source":
      return <MetadataSourceSubLevel session={session} state={state} pop={pop} />;
    case "mode":
      return <ModeSubLevel session={session} state={state} pop={pop} />;
  }
}

function ModeSubLevel({
  session,
  state,
  pop,
}: {
  session: Session;
  state: SessionState;
  pop: () => void;
}) {
  const meta = PREFERENCE_SUB_LEVELS.mode;
  const [error, setError] = useState<ActionError | null>(null);

  const pick = async (action: Action) => {
    setError(null);
    const outcome = await session.ask(action);
    if (outcome.error) {
      setError(outcome.error);
    }
  };

  return (
    <section
      className="mq-remote-screen"
      aria-label={meta.title}
      data-testid="settings-sublevel-mode"
    >
      <PhoneHeader title={meta.title} subtitle={meta.crumb} onBack={pop} />

      <div className="mq-remote-body">
        <p className="mq-remote-large-subtitle">{meta.intro}</p>

        <div className="mq-remote-sub-chips">
          {modeChoices(state.snapshot).map((choice) => (
            <Chip
              key={choice.mode}
              selected={choice.selected}
              onClick={() => void pick(modeAction(choice.mode))}
            >
              {choice.label}
            </Chip>
          ))}
        </div>

        {error ? (
          <p role="alert" className="mq-remote-inline-error">
            {explain(error)}
          </p>
        ) : null}
      </div>
    </section>
  );
}

function LanguagesSubLevel({
  kind,
  session,
  state,
  pop,
}: {
  kind: LanguageKind;
  session: Session;
  state: SessionState;
  pop: () => void;
}) {
  const meta =
    PREFERENCE_SUB_LEVELS[
      kind === "subtitle" ? "subtitle-languages" : "audio-languages"
    ];
  const { list, error, change, current } = useLanguageList(
    kind,
    state.snapshot,
    (action) => session.ask(action),
  );
  const view = rows(list);
  const followDetail = followTheFileLine(kind);

  return (
    <section
      className="mq-remote-screen"
      aria-label={meta.title}
      data-testid={`settings-sublevel-${kind}-languages`}
    >
      <PhoneHeader title={meta.title} subtitle={meta.crumb} onBack={pop} />

      <div className="mq-remote-body">
        <p className="mq-remote-large-subtitle">{meta.intro}</p>

        {view.chosen.length === 0 ? (
          <div className="mq-remote-follow-card" data-testid={`language-follow-${kind}`}>
            <p className="mq-remote-follow-title">{FOLLOW_THE_FILE}</p>
            <p className="mq-remote-follow-body">{followDetail}</p>
          </div>
        ) : (
          <div className="mq-remote-settings-group" data-testid={`language-chosen-${kind}`}>
            <GroupLabel>Chosen · in order</GroupLabel>
            <div className="mq-remote-list-card">
              {view.chosen.map((row) => (
                <RankedRow
                  key={row.tag}
                  position={row.index + 1}
                  count={view.chosen.length}
                  label={row.name}
                  onMoveUp={() => void change(up(current(), row.index))}
                  onMoveDown={() => void change(down(current(), row.index))}
                  onRemove={() => void change(untick(current(), row.tag))}
                />
              ))}
            </div>
          </div>
        )}

        {view.note ? (
          <p className="mq-remote-large-subtitle" data-testid="language-note">
            {view.note}
          </p>
        ) : null}

        <div className="mq-remote-settings-group" data-testid={`language-add-${kind}`}>
          <GroupLabel>Add a language</GroupLabel>
          <div className="mq-remote-list-card">
            {view.rest.map((row) => (
              <PhoneListRow
                key={row.tag}
                kind="action"
                icon="plus"
                label={row.name}
                disabled={row.disabled}
                onPress={() => void change(tick(current(), row.tag))}
              />
            ))}
          </div>
        </div>

        {error ? (
          <p role="alert" className="mq-remote-inline-error">
            {explain(error)}
          </p>
        ) : null}
      </div>
    </section>
  );
}

function SubtitleAppearanceSubLevel({
  session,
  state,
  pop,
}: {
  session: Session;
  state: SessionState;
  pop: () => void;
}) {
  const meta = PREFERENCE_SUB_LEVELS["subtitle-appearance"];
  const { subtitleColor: heldColor, subtitleScale: heldScale } = heldPreferences(state.snapshot);
  const [error, setError] = useState<ActionError | null>(null);
  const otherColor = unknownColorLabel(heldColor);
  const previewScale = clampPreviewScale(heldScale);

  const pick = async (action: Action) => {
    setError(null);
    const outcome = await session.ask(action);
    if (outcome.error) {
      setError(outcome.error);
    }
  };

  return (
    <section
      className="mq-remote-screen"
      aria-label={meta.title}
      data-testid="settings-sublevel-subtitle-appearance"
    >
      <PhoneHeader title={meta.title} subtitle={meta.crumb} onBack={pop} />

      <div className="mq-remote-body">
        <div className="mq-remote-preview-frame" aria-hidden="true">
          <p
            className="mq-remote-preview-sample"
            style={{
              color: heldColor,
              fontSize: `${Math.round(16 * previewScale)}px`,
            }}
          >
            I always thought the sky was wider than this.
          </p>
        </div>

        <GroupLabel>Colour</GroupLabel>
        <div className="mq-remote-sub-chips" data-testid="subtitle-color-chips">
          {SUBTITLE_COLORS.map((choice) => (
            <Chip
              key={choice.color}
              selected={colorSelected(heldColor, choice.color)}
              onClick={() => void pick(subtitleColorRequest(choice.color))}
            >
              {choice.label}
            </Chip>
          ))}
          {otherColor ? <Chip selected>{otherColor}</Chip> : null}
        </div>

        <GroupLabel>Size</GroupLabel>
        <div data-testid="subtitle-size-stepper">
          <SizeStepper
            scale={heldScale}
            onChange={(scale) => void pick(subtitleScaleRequest(scale))}
          />
        </div>
        <p className="mq-remote-large-subtitle">From 25% to 300%, in steps of 5%.</p>

        {error ? (
          <p role="alert" className="mq-remote-inline-error">
            {explain(error)}
          </p>
        ) : null}
      </div>
    </section>
  );
}

function StreamBufferSubLevel({
  session,
  state,
  pop,
}: {
  session: Session;
  state: SessionState;
  pop: () => void;
}) {
  const meta = PREFERENCE_SUB_LEVELS["stream-buffer"];
  const {
    buffer,
    error: bufferError,
    pick: pickBuffer,
  } = useStreamBuffer(state.snapshot, (action) => session.ask(action));
  const [torrentError, setTorrentError] = useState<ActionError | null>(null);
  const heldTorrentCache = heldPreferences(state.snapshot).torrentCacheMegabytes;

  const pickTorrentCache = async (megabytes: number) => {
    setTorrentError(null);
    const outcome = await session.ask(torrentCacheRequest(megabytes));
    if (outcome.error) {
      setTorrentError(outcome.error);
    }
  };

  return (
    <section
      className="mq-remote-screen"
      aria-label={meta.title}
      data-testid="settings-sublevel-stream-buffer"
    >
      <PhoneHeader title={meta.title} subtitle={meta.crumb} onBack={pop} />

      <div className="mq-remote-body">
        <p className="mq-remote-large-subtitle">{meta.intro}</p>

        <GroupLabel>Look-ahead</GroupLabel>
        <div className="mq-remote-sub-chips" data-testid="buffer-seconds-chips">
          {STREAM_BUFFER_SECONDS.map((choice) => (
            <Chip
              key={choice.seconds}
              selected={buffer.seconds === choice.seconds}
              onClick={() => void pickBuffer({ seconds: choice.seconds })}
            >
              {choice.label}
            </Chip>
          ))}
          {!bufferSecondsPreset(buffer.seconds) ? (
            <Chip selected>{formatBufferSeconds(buffer.seconds)}</Chip>
          ) : null}
        </div>

        <GroupLabel>Memory ceiling</GroupLabel>
        <div className="mq-remote-sub-chips" data-testid="buffer-megabytes-chips">
          {bufferMegabytesChoices(state.snapshot).map((choice) => (
            <Chip
              key={choice.megabytes}
              selected={buffer.megabytes === choice.megabytes}
              onClick={() => void pickBuffer({ megabytes: choice.megabytes })}
            >
              {choice.label}
            </Chip>
          ))}
          {!bufferMegabytesPreset(buffer.megabytes) ? (
            <Chip selected>{formatBufferMegabytes(buffer.megabytes)}</Chip>
          ) : null}
        </div>

        {bufferError ? (
          <p role="alert" className="mq-remote-inline-error">
            {explain(bufferError)}
          </p>
        ) : null}

        <GroupLabel>{TORRENT_CACHE_HEAD}</GroupLabel>
        <div className="mq-remote-sub-chips" data-testid="torrent-cache-chips">
          {torrentCacheChoices(state.snapshot).map((choice) => (
            <Chip
              key={choice.megabytes}
              selected={heldTorrentCache === choice.megabytes}
              onClick={() => void pickTorrentCache(choice.megabytes)}
            >
              {choice.label}
            </Chip>
          ))}
          {!torrentCachePreset(heldTorrentCache) ? (
            <Chip selected>{formatTorrentCache(heldTorrentCache)}</Chip>
          ) : null}
        </div>
        <p className="mq-remote-large-subtitle">{TORRENT_FETCH_NOTE}</p>

        {torrentError ? (
          <p role="alert" className="mq-remote-inline-error">
            {explain(torrentError)}
          </p>
        ) : null}
      </div>
    </section>
  );
}

function UpNextSubLevel({
  session,
  state,
  pop,
}: {
  session: Session;
  state: SessionState;
  pop: () => void;
}) {
  const snapshot = state.snapshot;
  const meta = PREFERENCE_SUB_LEVELS["up-next"];
  const heldAutoplay = autoplayOn(snapshot);
  const heldPlayback = heldPreferences(snapshot).upNextPlayback;
  const featuredChoices = featuredCatalogChoices(snapshot);
  const currentFeatured = activeFeaturedKey(snapshot);
  const [error, setError] = useState<ActionError | null>(null);

  const send = async (action: Action) => {
    setError(null);
    const outcome = await session.ask(action);
    if (outcome.error) {
      setError(outcome.error);
    }
  };

  return (
    <section
      className="mq-remote-screen"
      aria-label={meta.title}
      data-testid="settings-sublevel-up-next"
    >
      <PhoneHeader title={meta.title} subtitle={meta.crumb} onBack={pop} />

      <div className="mq-remote-body">
        <p className="mq-remote-large-subtitle">{meta.intro}</p>

        <PhoneSwitchRow
          label={AUTOPLAY_SWITCH_LABEL}
          checked={heldAutoplay}
          onChange={(enabled) => void send(preferenceSwitchAction("autoplay", enabled))}
        />

        <GroupLabel>When Play is pressed on an Up next</GroupLabel>
        <div className="mq-remote-sub-chips" data-testid="up-next-playback-chips">
          {UP_NEXT_PLAYBACK_CHOICES.map((choice) => (
            <Chip
              key={choice.playback}
              selected={heldPlayback === choice.playback}
              onClick={() =>
                void send({ type: "set_up_next_playback", playback: choice.playback })
              }
            >
              {choice.label}
            </Chip>
          ))}
        </div>

        <GroupLabel>Featured catalog</GroupLabel>
        {snapshot !== null && featuredChoices.length === 0 ? (
          <p className="mq-remote-large-subtitle">{NO_CATALOG}</p>
        ) : null}
        <div className="mq-remote-sub-chips" data-testid="featured-catalog-chips">
          <Chip
            selected={currentFeatured === null}
            onClick={() => void send(featuredCatalogAction(null))}
          >
            None
          </Chip>
          {featuredChoices.map((choice) => (
            <Chip
              key={choice.key}
              selected={currentFeatured === choice.key}
              onClick={() => void send(featuredCatalogAction(choice.catalog))}
            >
              {choice.label}
            </Chip>
          ))}
        </div>

        {error ? (
          <p role="alert" className="mq-remote-inline-error">
            {explain(error)}
          </p>
        ) : null}
      </div>
    </section>
  );
}

function MetadataSourceSubLevel({
  session,
  state,
  pop,
}: {
  session: Session;
  state: SessionState;
  pop: () => void;
}) {
  const snapshot = state.snapshot;
  const meta = PREFERENCE_SUB_LEVELS["metadata-source"];
  const [error, setError] = useState<ActionError | null>(null);

  const pick = async (addon: string | null) => {
    setError(null);
    const outcome = await session.ask(metadataSourceAction(addon));
    if (outcome.error) {
      setError(outcome.error);
    }
  };

  return (
    <section
      className="mq-remote-screen"
      aria-label={meta.title}
      data-testid="settings-sublevel-metadata-source"
    >
      <PhoneHeader title={meta.title} subtitle={meta.crumb} onBack={pop} />

      <div className="mq-remote-body">
        <p className="mq-remote-large-subtitle">{meta.intro}</p>

        <div className="mq-remote-sub-chips">
          {metadataSourceChoices(snapshot).map((choice) => (
            <Chip
              key={choice.addon === null ? "tmdb" : `addon:${choice.addon}`}
              selected={choice.selected}
              onClick={() => void pick(choice.addon)}
            >
              {choice.label}
            </Chip>
          ))}
        </div>

        {metadataSourceNotes(snapshot).map((note) => (
          <p key={note} className="mq-remote-large-subtitle" role="status">
            {note}
          </p>
        ))}

        {error ? (
          <p role="alert" className="mq-remote-inline-error">
            {explain(error)}
          </p>
        ) : null}
      </div>
    </section>
  );
}
