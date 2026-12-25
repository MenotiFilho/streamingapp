import { useEffect, useRef, useState, type FormEvent, type ReactNode } from "react";

import tmdbLogo from "../../assets/tmdb-logo.svg";
import { stremioSignIn } from "../../core/accountLibrary";
import { useStremioAccount } from "../../core/react/useStremioAccount";
import { accountView } from "../../core/stremioAccount";
import { AccountIdentity } from "../../kit/AccountIdentity";
import {
  windowSettingsCategories,
  type WindowSettingsCategoryId,
} from "../../core/dataFile";
import { explain, type ActionError } from "../../core/errors";
import { inputModality } from "../../core/inputModality";
import {
  PREFERENCE_SUB_LEVELS,
  formatDeviceDetail,
  revokeConsequence,
  preferenceListEntries,
  preferenceSwitchAction,
  type PreferenceSwitchId,
  type PreferenceSubLevelId,
} from "../../core/marqueeSettings";
import {
  CREDENTIALS_CATEGORY,
  LICENCE,
  TMDB_KEY_SAVED,
  TMDB_NOTICE,
  protectionLedger,
  settingsLevelId,
  settingsLevelName,
} from "../../core/settingsRegister";
import {
  TMDB_KEY_FIELD_LABEL,
  TMDB_KEY_FIELD_PLACEHOLDER,
  tmdbKeyRequest,
  tmdbSubmitLabel,
} from "../../core/tmdbGate";
import type { DeviceSummary } from "../../core/wire";
import { versionLabel } from "../../kit/AddonRow";
import { Button } from "../../kit/Button";
import { CategoryItem } from "../../kit/CategoryItem";
import { DeviceRow } from "../../kit/DeviceRow";
import { IconButton } from "../../kit/IconButton";
import { ListRow } from "../../kit/ListRow";
import { FirewallHint } from "../../kit/FirewallHint";
import { PairingCode } from "../../kit/PairingCode";
import { ScreenTitle } from "../../kit/ScreenTitle";
import { TextField } from "../../kit/TextField";
import { useShell, type NewShellLevel } from "../context";
import { focusAndReveal } from "../reveal";
import { useSignInLanding } from "../useSignInLanding";
import { MarqueeAddonSyncOffer } from "./MarqueeAddonSync";
import { marqueeConfirmLevel } from "./MarqueeConfirm";
import { useDataFiles } from "../dataFiles";
import { DataPane } from "./MarqueeDataFile";
import { MarqueeSignInChoice } from "./MarqueeSignInChoice";
import { renderPreferenceSubLevel } from "./MarqueeSettingsSubLevels";
import "./marqueeSettingsAddons.css";

/**
 * Shared two-column Settings layout (`19`–`27`): left column holds the ScreenTitle
 * and the five CategoryItems; right column holds the active category or pushed
 * Preferences sub-level.
 */
function SettingsFrame({
  activeCategory,
  onSelectCategory,
  testId,
  children,
}: {
  activeCategory: WindowSettingsCategoryId;
  onSelectCategory: (id: WindowSettingsCategoryId) => void;
  testId?: string;
  children: ReactNode;
}) {
  const categories = windowSettingsCategories(useDataFiles() !== null);
  return (
    <section
      className="mq-screen mq-settings-screen"
      data-testid={testId}
      data-region="settings"
      data-kind="branch"
      data-label="Settings"
    >
      <ScreenTitle title="Settings" />

      <div className="mq-settings-columns">
        <nav
          className="mq-settings-categories"
          aria-label="Settings categories"
          data-testid="settings-categories"
          data-region="settings-categories"
          data-kind="branch"
          data-entry="current"
          data-label="Settings categories"
        >
          {categories.map((category) => (
            <CategoryItem
              key={category.id}
              label={category.title}
              active={category.id === activeCategory}
              onPress={() => onSelectCategory(category.id)}
            />
          ))}
        </nav>

        <div
          className="mq-settings-pane"
          data-region="settings-pane"
          data-kind="branch"
          data-label="Settings detail"
        >
          {children}
        </div>
      </div>
    </section>
  );
}

/** The category of the section the Settings screen shows. */
const SHOWN_CATEGORY =
  '[data-testid="settings-screen"] [data-region="settings-categories"] [aria-current="page"]';

/**
 * Marquee Settings (`19.jpg`–`27.jpg`, `docs/design-system.md` §8):
 * - Five categories (`Credentials`, `Preferences`, `Remote devices`, `Your data`,
 *   `About/Credits`).
 * - Preferences opens with an inline Autoplay switch and pushes `settings-*`
 *   sub-levels onto the Shell's level stack so Back pops one sub-level and
 *   restores focus to the row that opened it.
 */
export function MarqueeSettings() {
  const { push, pop, setBaseIntentHandler } = useShell();
  const [category, setCategory] = useState<WindowSettingsCategoryId>("preferences");
  const chosenFromSubLevel = useRef(false);

  // Choosing a section from a sub-level takes the opener away with its list, so
  // the chosen category takes focus (#448).
  useEffect(() => {
    if (!chosenFromSubLevel.current) {
      return;
    }
    chosenFromSubLevel.current = false;
    focusAndReveal(document.querySelector<HTMLElement>(SHOWN_CATEGORY));
  });

  // Back from a section's controls goes up to its category before leaving
  // Settings. A pointer user sees no focus to move, so Back leaves at once.
  useEffect(
    () =>
      setBaseIntentHandler((intent) => {
        if (
          intent !== "back" ||
          inputModality() !== "navigation" ||
          !document.activeElement?.closest('[data-region="settings-pane"]')
        ) {
          return false;
        }
        focusAndReveal(document.querySelector<HTMLElement>(SHOWN_CATEGORY));
        return true;
      }),
    [setBaseIntentHandler],
  );

  const openSubLevel = (subId: PreferenceSubLevelId) => {
    const meta = PREFERENCE_SUB_LEVELS[subId];
    push({
      id: meta.levelId,
      name: `Settings — ${meta.title}`,
      kind: "overlay",
      payload: {
        render: () => (
          <SettingsFrame
            activeCategory="preferences"
            onSelectCategory={(next) => {
              chosenFromSubLevel.current = true;
              setCategory(next);
              pop();
            }}
            testId={meta.levelId}
          >
            {renderPreferenceSubLevel(subId)}
          </SettingsFrame>
        ),
      },
    });
  };

  return (
    <SettingsFrame
      activeCategory={category}
      onSelectCategory={setCategory}
      testId="settings-screen"
    >
      {category === "preferences" ? (
        <PreferencesPane onOpenSubLevel={openSubLevel} />
      ) : category === "credentials" ? (
        <CredentialsPane />
      ) : category === "remote-devices" ? (
        <RemoteDevicesPane />
      ) : category === "your-data" ? (
        <DataPane />
      ) : (
        <AboutPane />
      )}
    </SettingsFrame>
  );
}

/**
 * Standalone Credentials level, for Discover's no-key state. Back returns to
 * the caller's screen.
 */
export function marqueeCredentialsLevel(): NewShellLevel {
  const id = settingsLevelId(CREDENTIALS_CATEGORY);
  return {
    id,
    name: settingsLevelName(CREDENTIALS_CATEGORY),
    kind: "overlay",
    payload: {
      render: () => <StandAloneCredentialsLevel />,
    },
  };
}

function StandAloneCredentialsLevel() {
  const { pop } = useShell();
  return (
    <SettingsFrame
      activeCategory="credentials"
      onSelectCategory={() => {}}
      testId="settings-credentials"
    >
      <div className="mq-settings-pane-inner">
        <div className="mq-settings-subhead-bar">
          <IconButton
            icon="arrow-left"
            kind="glass"
            size="sm"
            label="Back"
            autoFocus
            data-testid="settings-credentials-back"
            onClick={pop}
          />
          <h2 className="mq-settings-cat-title">Credentials</h2>
        </div>
        <CredentialsPane showHeading={false} />
      </div>
    </SettingsFrame>
  );
}

function PreferencesPane({
  onOpenSubLevel,
}: {
  onOpenSubLevel: (id: PreferenceSubLevelId) => void;
}) {
  const { snapshot, ask } = useShell();
  const [switchError, setSwitchError] = useState<ActionError | null>(null);
  const rows = preferenceListEntries(snapshot);

  const toggleSwitch = async (id: PreferenceSwitchId, next: boolean) => {
    setSwitchError(null);
    const outcome = await ask(preferenceSwitchAction(id, next));
    if (outcome.error) {
      setSwitchError(outcome.error);
    }
  };

  return (
    <div className="mq-settings-pane-inner" data-testid="settings-pane-preferences">
      <h2 className="mq-settings-cat-title">Preferences</h2>
      <div
        className="mq-settings-rows"
        data-region="settings-preferences-list"
        data-kind="branch"
        data-label="Preferences"
      >
        {rows.map((entry) =>
          entry.kind === "switch" ? (
            <ListRow
              key={entry.id}
              icon={entry.icon}
              label={entry.label}
              description={entry.description}
              checked={entry.checked}
              onToggle={(next) => void toggleSwitch(entry.id, next)}
            />
          ) : (
            <ListRow
              key={entry.id}
              icon={entry.icon}
              label={entry.label}
              value={entry.value}
              onPress={() => onOpenSubLevel(entry.subLevel)}
            />
          ),
        )}
      </div>
      {switchError ? (
        <p role="alert" className="mq-inline-refusal" data-testid="autoplay-error">
          {explain(switchError)}
        </p>
      ) : null}
    </div>
  );
}

function CredentialsPane({ showHeading = true }: { showHeading?: boolean }) {
  const { snapshot, ask } = useShell();
  const keyInputRef = useRef<HTMLInputElement | null>(null);
  const [keyDraft, setKeyDraft] = useState("");
  const [keyError, setKeyError] = useState<ActionError | null>(null);
  const [keySaved, setKeySaved] = useState(false);
  const [savingKey, setSavingKey] = useState(false);

  const held = snapshot?.protection.tmdbHeld ?? false;
  const protection = snapshot ? protectionLedger(snapshot.protection) : null;

  const storeKey = async (event: FormEvent) => {
    event.preventDefault();
    if (savingKey) {
      return;
    }
    const action = tmdbKeyRequest(keyDraft);
    if (!action) {
      if (held) {
        focusAndReveal(keyInputRef.current);
      }
      return;
    }
    setKeyError(null);
    setKeySaved(false);
    setSavingKey(true);
    const outcome = await ask(action);
    setSavingKey(false);
    if (outcome.error) {
      setKeyError(outcome.error);
      return;
    }
    setKeyDraft("");
    setKeySaved(true);
  };

  return (
    <div className="mq-settings-pane-inner" data-testid="settings-pane-credentials">
      {showHeading ? <h2 className="mq-settings-cat-title">Credentials</h2> : null}

      {protection ? (
        <dl className="mq-facts" data-testid="protection">
          <div className="mq-facts-row">
            <dt className="mq-facts-term">Secret store</dt>
            <dd className="mq-facts-value" data-testid="protection-backend">
              {protection.backend}
            </dd>
          </div>
          <div className="mq-facts-row">
            <dt className="mq-facts-term">TMDB key</dt>
            <dd
              className="mq-facts-value"
              data-accent={snapshot?.protection.tmdbHeld || undefined}
              data-testid="protection-tmdb"
            >
              {protection.tmdb}
            </dd>
          </div>
          <div className="mq-facts-row">
            <dt className="mq-facts-term">Stremio account</dt>
            <dd
              className="mq-facts-value"
              data-accent={snapshot?.protection.stremioHeld || undefined}
              data-testid="protection-stremio"
            >
              {protection.stremio}
            </dd>
          </div>
        </dl>
      ) : (
        <p className="mq-settings-note" role="status">
          Waiting for the Host…
        </p>
      )}

      <form
        className="mq-settings-form"
        data-region="settings-tmdb-form"
        data-kind="branch"
        data-label="TMDB key"
        onSubmit={(event) => void storeKey(event)}
      >
        <TextField
          ref={keyInputRef}
          id="settings-tmdb-key"
          label={TMDB_KEY_FIELD_LABEL}
          masked
          placeholder={TMDB_KEY_FIELD_PLACEHOLDER}
          value={keyDraft}
          onChange={setKeyDraft}
          error={keyError ? explain(keyError) : null}
        />
        <div
          className="mq-settings-actions"
          data-region="settings-tmdb-actions"
          data-kind="row"
          data-label="TMDB key actions"
        >
          <Button type="submit" kind="primary" size="md" disabled={savingKey}>
            {tmdbSubmitLabel(held, savingKey)}
          </Button>
        </div>
        {keySaved && held ? (
          <p className="mq-inline-status" role="status" data-testid="tmdb-key-status">
            {TMDB_KEY_SAVED}
          </p>
        ) : null}
      </form>

      <div
        className="mq-settings-section"
        data-region="settings-stremio-form"
        data-kind="branch"
        data-label="Stremio account"
      >
        <h3 className="mq-settings-section-title">Stremio account</h3>
        <MarqueeStremioAccount />
        <MarqueeAddonSyncOffer />
      </div>
    </div>
  );
}

function MarqueeStremioAccount() {
  const { snapshot, ask, push } = useShell();
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [error, setError] = useState<ActionError | null>(null);
  const [working, setWorking] = useState(false);

  const account = useStremioAccount({
    ask,
    held: snapshot?.protection.stremioHeld ?? false,
    revision: snapshot?.accountRevision ?? 0,
  });

  // On the section, not on Sign out, where one more OK would undo the sign-in.
  const card = useRef<HTMLDivElement | null>(null);
  const onGone = useSignInLanding(snapshot?.protection.stremioHeld ?? false, () =>
    focusAndReveal(
      card.current
        ?.closest('[data-region="settings"]')
        ?.querySelector<HTMLElement>('[data-region="settings-categories"] [aria-current="page"]'),
    ),
  );

  if (!snapshot) {
    return (
      <p className="mq-settings-note" role="status">
        Waiting for the Host…
      </p>
    );
  }

  if (snapshot.protection.stremioHeld) {
    return (
      <div ref={card} className="mq-account-card" data-testid="stremio-signed-in">
        <AccountIdentity view={accountView(account)}>
          <span className="mq-account-detail">
            Watch progress syncs both ways · the Library is the account's
          </span>
        </AccountIdentity>
        <Button
          kind="secondary"
          size="md"
          onClick={() =>
            push(
              marqueeConfirmLevel({
                id: "confirm-sign-out-stremio",
                title: "Sign out of Stremio?",
                confirmLabel: "Sign out",
                danger: true,
                action: { type: "sign_out_stremio" },
                body: "The Host stops syncing Watch progress with this account. Progress already merged stays recorded.",
              }),
            )
          }
        >
          Sign out
        </Button>
      </div>
    );
  }

  const signIn = async (event: FormEvent) => {
    event.preventDefault();
    if (working) {
      return;
    }
    setError(null);
    setWorking(true);
    const outcome = await ask(stremioSignIn(email, password));
    setWorking(false);
    if (outcome.error) {
      setError(outcome.error);
      return;
    }
    setEmail("");
    setPassword("");
  };

  return (
    <MarqueeSignInChoice onGone={onGone}>
      <form className="mq-settings-form" onSubmit={(event) => void signIn(event)} noValidate>
        <TextField
          id="settings-stremio-email"
          label="Stremio email"
          // Not `type="email"`: it hides the caret from the on-screen keyboard.
          inputMode="email"
          autoCapitalize="none"
          placeholder="you@example.com"
          value={email}
          onChange={setEmail}
        />
        <TextField
          id="settings-stremio-password"
          label="Stremio password"
          masked
          placeholder="the password Stremio knows"
          value={password}
          onChange={setPassword}
        />
        <div className="mq-settings-actions">
          <Button type="submit" kind="primary" size="md" disabled={working}>
            Sign in
          </Button>
        </div>
        {error ? (
          <p role="alert" className="mq-inline-refusal" data-testid="stremio-sign-in-error">
            {explain(error)}
          </p>
        ) : null}
      </form>
    </MarqueeSignInChoice>
  );
}

function RemoteDevicesPane() {
  const { snapshot, push } = useShell();
  const paneRef = useRef<HTMLDivElement | null>(null);
  const devices = snapshot?.devices ?? [];
  const [rehome, setRehome] = useState<{ removed: string; previous: string | null } | null>(
    null,
  );

  useEffect(() => {
    if (!rehome || devices.some((device) => device.id === rehome.removed)) {
      return;
    }
    const root = paneRef.current;
    const target = rehome.previous
      ? Array.from(root?.querySelectorAll<HTMLElement>("[data-revoke-device]") ?? [])
          .find((element) => element.dataset.revokeDevice === rehome.previous)
          ?.querySelector<HTMLElement>("button")
      : document.querySelector<HTMLElement>('[data-testid="settings-categories"] [aria-current="page"]');
    focusAndReveal(target ?? null);
    setRehome(null);
  }, [devices, rehome]);

  const revoke = (device: DeviceSummary, index: number) => {
    push(
      marqueeConfirmLevel({
        id: `confirm-revoke-${device.id}`,
        title: `Revoke ${device.name}?`,
        confirmLabel: "Revoke",
        danger: true,
        action: { type: "revoke_device", id: device.id },
        onConfirmed: () =>
          setRehome({ removed: device.id, previous: devices[index - 1]?.id ?? null }),
        body: revokeConsequence(device, Date.now()),
      }),
    );
  };

  return (
    <div
      ref={paneRef}
      className="mq-settings-pane-inner"
      data-testid="settings-pane-remote-devices"
    >
      <h2 className="mq-settings-cat-title">Remote devices</h2>

      {snapshot ? (
        <div className="mq-settings-pairing" data-testid="pairing">
          <PairingCode
            code={snapshot.pairingCode}
            address={snapshot.address}
            otherAddresses={snapshot.otherAddresses}
            namedAddress={snapshot.namedAddress}
          />
          <FirewallHint command={snapshot.firewallCommand} onWindows={snapshot.onWindows} />
        </div>
      ) : (
        <p className="mq-settings-note" role="status">
          Waiting for the Host…
        </p>
      )}

      <div className="mq-settings-section">
        <h3 className="mq-settings-section-title">Paired devices</h3>
        {snapshot === null ? (
          <p className="mq-settings-note" role="status">
            Waiting for the Host…
          </p>
        ) : devices.length === 0 ? (
          <p className="mq-settings-note" data-testid="no-devices">
            No device is paired yet.
          </p>
        ) : (
          <ul
            className="mq-settings-devices"
            data-testid="devices"
            data-region="settings-devices-list"
            data-kind="branch"
            data-label="Paired devices"
          >
            {devices.map((device, index) => (
              <li
                key={device.id}
                className="mq-settings-device-item"
                data-testid={`device-${device.id}`}
                data-revoke-device={device.id}
              >
                <DeviceRow
                  name={device.name}
                  detail={formatDeviceDetail(device, Date.now())}
                  onRevoke={() => revoke(device, index)}
                />
              </li>
            ))}
          </ul>
        )}
      </div>
    </div>
  );
}

function AboutPane() {
  const { snapshot } = useShell();
  const version = snapshot?.hostVersion;

  return (
    <div className="mq-settings-pane-inner" data-testid="settings-pane-about">
      <h2 className="mq-settings-cat-title">About/Credits</h2>

      <div className="mq-about-tmdb" data-testid="tmdb-credit">
        <img
          src={tmdbLogo}
          alt="TMDB"
          className="mq-about-tmdb-logo"
          data-testid="tmdb-logo"
        />
        <p className="mq-about-tmdb-notice" data-testid="tmdb-notice">
          {TMDB_NOTICE}
        </p>
      </div>

      {version ? (
        <dl className="mq-facts">
          <div className="mq-facts-row">
            <dt className="mq-facts-term">streamingapp</dt>
            <dd className="mq-facts-value" data-testid="app-version">
              {versionLabel(version)}
            </dd>
          </div>
        </dl>
      ) : null}

      <div className="mq-settings-section">
        <h3 className="mq-settings-section-title">Licences</h3>
        <p className="mq-about-licence" data-testid="license-credits">
          {LICENCE}
        </p>
      </div>
    </div>
  );
}
