import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { MotionGlobalConfig } from "motion/react";
import { afterAll, beforeAll, describe, expect, test, vi } from "vitest";

import {
  AUTOPLAY_SWITCH_LABEL,
  stepScale,
  torrentCacheRequest,
} from "../core/controls";
import { explain, type ActionError } from "../core/errors";
import { THREE_CHOSEN_NOTE } from "../core/languageList";
import { FOLLOW_THE_FILE } from "../core/languages";
import type { HostLink } from "../core/link";
import {
  LICENCE,
  SETTINGS_CATEGORIES,
  TMDB_NOTICE,
  protectionLedger,
  settingsLevelId,
  type SettingsCategory,
} from "../core/settingsRegister";
import type { AddonManifest, DeviceSummary, Snapshot } from "../core/wire";
import { TMDB_REPLACE_KEY } from "../core/tmdbGate";
import { USE_PASSWORD } from "../core/stremioCode";
import { FakeHost, type Respond } from "./fakeHost.testing";
import { NOTHING, PAIRING_CODE, PHONE } from "./fakeSocket.testing";
import { RemoteApp } from "./RemoteApp";
import {
  STREMIO_EMAIL_LABEL,
  STREMIO_PASSWORD_LABEL,
  STREMIO_SIGN_IN,
  STREMIO_SIGN_OUT,
  TMDB_FIELD_LABEL,
} from "./settingsScreen";

let previousSkipAnimations: boolean | undefined;
beforeAll(() => {
  previousSkipAnimations = MotionGlobalConfig.skipAnimations;
  MotionGlobalConfig.skipAnimations = true;
});
afterAll(() => {
  MotionGlobalConfig.skipAnimations = previousSkipAnimations;
});

const CINEMETA: AddonManifest = {
  id: "cinemeta",
  name: "Cinemeta",
  version: "3.0.14",
  resources: [{ name: "meta", types: ["movie"], idPrefixes: ["tt"] }],
  types: ["movie"],
  catalogs: [{ type: "movie", id: "top", name: "Top", extra: [] }],
  idPrefixes: ["tt"],
  behaviorHints: { configurable: false, configurationRequired: false },
  enabled: true,
};

const ADDRESS = "192.168.1.20:8090";

const WITH_SETTINGS: Snapshot = {
  ...NOTHING,
  revision: 2,
  addons: [CINEMETA],
  protection: { backend: "keyring", tmdbHeld: true, stremioHeld: false },
  devices: [PHONE],
  pairingCode: PAIRING_CODE,
  address: ADDRESS,
  hostVersion: "0.1.810",
};

const WITH_ACCOUNT: Snapshot = {
  ...WITH_SETTINGS,
  revision: 3,
  protection: { ...WITH_SETTINGS.protection, stremioHeld: true },
};

const TABLET: DeviceSummary = {
  id: "device-2",
  name: "Tablet",
  pairedAt: 1_700_000_100_000,
  lastConnectedAt: Date.UTC(2026, 9, 5, 12, 0),
};

const WITH_DEVICES: Snapshot = {
  ...WITH_SETTINGS,
  devices: [PHONE, TABLET],
};

function doorOf(host: FakeHost, device: DeviceSummary | null = null): HostLink {
  const state = { kind: "ready" as const, device };
  return {
    snapshot: () => host.snapshot(),
    dispatch: (action) => host.dispatch(action),
    onSnapshot: (handler) => host.onSnapshot(handler),
    onRevision: (handler) => host.onRevision(handler),
    onStreams: (handler) => host.onStreams(handler),
    state: () => state,
    onState: (handler) => host.onState(handler),
    close: () => host.close(),
  };
}

function mount({
  snapshot = WITH_SETTINGS,
  respond,
  device = null,
}: {
  snapshot?: Snapshot;
  respond?: Respond;
  device?: DeviceSummary | null;
} = {}) {
  const host = new FakeHost(snapshot, respond);
  const view = render(<RemoteApp link={doorOf(host, device)} />);
  return { host, view };
}

async function openSettings() {
  fireEvent.click(await screen.findByRole("button", { name: "Settings" }));
  await screen.findByTestId("remote-settings");
}

async function openCategory(category: SettingsCategory) {
  fireEvent.click(await screen.findByTestId(`settings-category-${category.id}`));
  const item = screen.getByTestId(`settings-category-${category.id}`);
  fireEvent.click(within(item).getByRole("button"));
  return screen.findByTestId(settingsLevelId(category));
}

const CREDENTIALS = SETTINGS_CATEGORIES[0]!;
const PREFERENCES = SETTINGS_CATEGORIES[1]!;
const DEVICES = SETTINGS_CATEGORIES[2]!;
const ABOUT = SETTINGS_CATEGORIES[3]!;

describe("Settings top level and navigation", () => {
  test("lists the four register categories and Back pops each pushed leaf cleanly", async () => {
    const { host } = mount();
    await openSettings();

    for (const category of SETTINGS_CATEGORIES) {
      expect(screen.getByTestId(`settings-category-${category.id}`)).toBeInTheDocument();
    }

    const before = host.actions.length;
    await openCategory(PREFERENCES);
    fireEvent.click(screen.getByRole("button", { name: "Back" }));
    expect(await screen.findByTestId("remote-settings")).toBeInTheDocument();
    expect(host.actions).toHaveLength(before);
  });
});

describe("Credentials leaf (P14)", () => {
  test("shows ledger, replaces TMDB key with no Clear key action, and handles Stremio sign-in/sign-out", async () => {
    const { host } = mount({ snapshot: WITH_SETTINGS });
    await openSettings();
    const leaf = await openCategory(CREDENTIALS);

    const ledger = within(leaf).getByTestId("credentials-ledger");
    expect(ledger).toHaveTextContent(protectionLedger(WITH_SETTINGS.protection).backend);
    expect(within(leaf).queryByRole("button", { name: "Clear key" })).not.toBeInTheDocument();

    fireEvent.change(within(leaf).getByLabelText(TMDB_FIELD_LABEL), {
      target: { value: "  tmdb-secret  " },
    });
    fireEvent.click(within(leaf).getByRole("button", { name: TMDB_REPLACE_KEY }));
    await waitFor(() =>
      expect(host.asked("set_tmdb_key")).toEqual([
        { type: "set_tmdb_key", key: "tmdb-secret" },
      ]),
    );

    fireEvent.click(screen.getByRole("button", { name: USE_PASSWORD }));
    const email = within(leaf).getByLabelText(STREMIO_EMAIL_LABEL);
    const password = within(leaf).getByLabelText(STREMIO_PASSWORD_LABEL);
    fireEvent.change(email, { target: { value: "user@example.com" } });
    fireEvent.change(password, { target: { value: "hunter2" } });
    fireEvent.click(within(leaf).getByRole("button", { name: STREMIO_SIGN_IN }));
    await waitFor(() =>
      expect(host.asked("sign_in_stremio")).toEqual([
        { type: "sign_in_stremio", email: "user@example.com", password: "hunter2" },
      ]),
    );
    await waitFor(() => expect(password).toHaveValue(""));
    expect(email).toHaveValue("");
    expect(document.body.innerHTML).not.toContain("hunter2");
  });

  test("an interrupted TMDB key or sign-in keeps what was typed and says nothing", async () => {
    const { host } = mount({
      snapshot: WITH_SETTINGS,
      respond: () => ({ kind: "interrupted" }),
    });
    await openSettings();
    const leaf = await openCategory(CREDENTIALS);

    const key = within(leaf).getByLabelText(TMDB_FIELD_LABEL);
    fireEvent.change(key, { target: { value: "the-key" } });
    fireEvent.click(within(leaf).getByRole("button", { name: TMDB_REPLACE_KEY }));
    fireEvent.click(screen.getByRole("button", { name: USE_PASSWORD }));
    const password = within(leaf).getByLabelText(STREMIO_PASSWORD_LABEL);
    fireEvent.change(within(leaf).getByLabelText(STREMIO_EMAIL_LABEL), {
      target: { value: "user@example.com" },
    });
    fireEvent.change(password, { target: { value: "hunter2" } });
    fireEvent.click(within(leaf).getByRole("button", { name: STREMIO_SIGN_IN }));

    await waitFor(() => expect(host.asked("sign_in_stremio")).toHaveLength(1));
    await waitFor(() => expect(password).toBeEnabled());
    expect(key).toHaveValue("the-key");
    expect(password).toHaveValue("hunter2");
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  test("an interrupted language change puts the Host's list back, with no alert", async () => {
    const { host } = mount({
      snapshot: {
        ...WITH_SETTINGS,
        preferences: { ...WITH_SETTINGS.preferences, subtitleLanguages: ["pt-BR", "en"] },
      },
      respond: () => ({ kind: "interrupted" }),
    });
    await openSettings();
    await openCategory(PREFERENCES);

    fireEvent.click(within(screen.getByTestId("pref-row-subtitle-languages")).getByRole("button"));
    const chosen = await screen.findByTestId("language-chosen-subtitle");
    const enRow = within(chosen).getByRole("group", { name: "English" });
    fireEvent.click(within(enRow).getByRole("button", { name: "Remove" }));

    await waitFor(() => expect(host.asked("set_subtitle_languages")).toHaveLength(1));
    await waitFor(() =>
      expect(within(chosen).getByRole("group", { name: "English" })).toBeInTheDocument(),
    );
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  test("a refused TMDB key shows the Host's words and keeps the draft", async () => {
    const refusal: ActionError = { kind: "tmdb_key_refused" };
    const { host } = mount({ snapshot: WITH_SETTINGS, respond: () => refusal });
    await openSettings();
    const leaf = await openCategory(CREDENTIALS);

    const field = within(leaf).getByLabelText(TMDB_FIELD_LABEL);
    fireEvent.change(field, { target: { value: "  the-key  " } });
    fireEvent.click(within(leaf).getByRole("button", { name: TMDB_REPLACE_KEY }));

    expect(await screen.findByRole("alert")).toHaveTextContent(explain(refusal));
    expect(field).toHaveValue("  the-key  ");
    expect(host.asked("set_tmdb_key")).toEqual([
      { type: "set_tmdb_key", key: "the-key" },
    ]);
  });

  test("signed-in account confirms Sign out, cancels cleanly, and dispatches sign_out_stremio", async () => {
    const { host } = mount({ snapshot: WITH_ACCOUNT });
    await openSettings();
    const leaf = await openCategory(CREDENTIALS);

    fireEvent.click(within(leaf).getByRole("button", { name: STREMIO_SIGN_OUT }));
    const cancelDialog = await screen.findByRole("dialog");
    fireEvent.click(within(cancelDialog).getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(host.asked("sign_out_stremio")).toEqual([]);

    fireEvent.click(within(leaf).getByRole("button", { name: STREMIO_SIGN_OUT }));
    const dialog = await screen.findByRole("dialog");
    fireEvent.click(within(dialog).getByRole("button", { name: STREMIO_SIGN_OUT }));
    await waitFor(() => expect(host.asked("sign_out_stremio")).toHaveLength(1));
  });
});

describe("The account on the Credentials leaf (#555)", () => {
  test("is asked once, shown, and asked again when the account changes", async () => {
    let name = "Ada Lovelace";
    const { host } = mount({
      snapshot: { ...WITH_ACCOUNT, accountRevision: 1 },
      respond: (action) => ({
        snapshots: [],
        answer:
          action.type === "stremio_account"
            ? { stremio_account: { name, email: null, avatar: null, additionalProfile: false } }
            : null,
      }),
    });
    await openSettings();
    const leaf = await openCategory(CREDENTIALS);
    expect(await within(leaf).findByText("Ada Lovelace")).toBeInTheDocument();
    expect(host.asked("stremio_account")).toHaveLength(1);

    name = "Grace Hopper";
    act(() => host.publish({ ...WITH_ACCOUNT, revision: 4, accountRevision: 2 }));

    expect(await within(leaf).findByText("Grace Hopper")).toBeInTheDocument();
    expect(within(leaf).queryByText("Ada Lovelace")).toBeNull();
    expect(host.asked("stremio_account")).toHaveLength(2);
  });
});

describe("Preferences leaf and sub-levels (P12, P15-P18)", () => {
  test("inline Autoplay switch sends set_autoplay", async () => {
    const { host } = mount({ snapshot: WITH_SETTINGS });
    await openSettings();
    await openCategory(PREFERENCES);

    const row = screen.getByTestId("pref-row-autoplay");
    fireEvent.click(within(row).getByRole("switch"));
    await waitFor(() =>
      expect(host.asked("set_autoplay")).toEqual([
        { type: "set_autoplay", autoplay: false },
      ]),
    );
  });

  test("a TV that offers two modes changes its mode from here", async () => {
    const { host } = mount({
      snapshot: { ...WITH_SETTINGS, mode: { offered: ["full", "receiver"], chosen: "receiver" } },
    });
    await openSettings();
    await openCategory(PREFERENCES);
    fireEvent.click(within(screen.getByTestId("pref-row-mode")).getByRole("button"));

    fireEvent.click(await screen.findByRole("button", { name: "Full mode" }));

    await waitFor(() =>
      expect(host.asked("set_mode")).toEqual([{ type: "set_mode", mode: "full" }]),
    );
  });

  test("inline ARM switch sends set_arm_enabled", async () => {
    const { host } = mount({ snapshot: WITH_SETTINGS });
    await openSettings();
    await openCategory(PREFERENCES);

    const row = screen.getByTestId("pref-row-arm-enabled");
    fireEvent.click(within(row).getByRole("switch"));
    await waitFor(() =>
      expect(host.asked("set_arm_enabled")).toEqual([
        { type: "set_arm_enabled", enabled: false },
      ]),
    );
  });

  test.each([
    ["cast", "set_show_cast"],
    ["more-like-this", "set_show_more_like_this"],
  ] as const)("the %s switch turns its row off through the Host", async (id, type) => {
    const { host } = mount({ snapshot: WITH_SETTINGS });
    await openSettings();
    await openCategory(PREFERENCES);

    const row = screen.getByTestId(`pref-row-${id}`);
    fireEvent.click(within(row).getByRole("switch"));
    await waitFor(() => expect(host.asked(type)).toEqual([{ type, show: false }]));
  });

  test("the Addon's own text switch sends set_show_addon_text", async () => {
    const { host } = mount({ snapshot: WITH_SETTINGS });
    await openSettings();
    await openCategory(PREFERENCES);

    const row = screen.getByTestId("pref-row-addon-text");
    fireEvent.click(within(row).getByRole("switch"));
    await waitFor(() =>
      expect(host.asked("set_show_addon_text")).toEqual([
        { type: "set_show_addon_text", show: true },
      ]),
    );
  });

  test("Subtitle languages sub-level shows Following the file, renders Add a language inline, and Escape pops the sub-level", async () => {
    const { host } = mount({
      snapshot: {
        ...WITH_SETTINGS,
        preferences: { ...WITH_SETTINGS.preferences, subtitleLanguages: [] },
      },
    });
    await openSettings();
    await openCategory(PREFERENCES);

    fireEvent.click(within(screen.getByTestId("pref-row-subtitle-languages")).getByRole("button"));
    await screen.findByTestId("settings-sublevel-subtitle-languages");
    expect(screen.getByTestId("language-follow-subtitle")).toHaveTextContent(FOLLOW_THE_FILE);
    expect(screen.queryByRole("button", { name: "Add language" })).not.toBeInTheDocument();

    const addGroup = screen.getByTestId("language-add-subtitle");
    fireEvent.click(within(addGroup).getByRole("button", { name: "Português (Brasil)" }));

    await waitFor(() =>
      expect(host.asked("set_subtitle_languages")).toEqual([
        { type: "set_subtitle_languages", languages: ["pt-BR"] },
      ]),
    );

    fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() =>
      expect(screen.queryByTestId("settings-sublevel-subtitle-languages")).not.toBeInTheDocument(),
    );
    expect(screen.getByTestId("settings-preferences")).toBeInTheDocument();
  });

  test("Audio languages sub-level shows Following the file and dispatches set_audio_languages inline", async () => {
    const { host } = mount({
      snapshot: {
        ...WITH_SETTINGS,
        preferences: { ...WITH_SETTINGS.preferences, audioLanguages: [] },
      },
    });
    await openSettings();
    await openCategory(PREFERENCES);

    fireEvent.click(within(screen.getByTestId("pref-row-audio-languages")).getByRole("button"));
    await screen.findByTestId("settings-sublevel-audio-languages");
    expect(screen.getByTestId("language-follow-audio")).toHaveTextContent(FOLLOW_THE_FILE);

    const addGroup = screen.getByTestId("language-add-audio");
    fireEvent.click(within(addGroup).getByRole("button", { name: "English" }));

    await waitFor(() =>
      expect(host.asked("set_audio_languages")).toEqual([
        { type: "set_audio_languages", languages: ["en"] },
      ]),
    );
  });

  test("Languages sub-level supports RankedRow reorder/remove and enforces the 3-language limit", async () => {
    const first = mount({
      snapshot: {
        ...WITH_SETTINGS,
        preferences: { ...WITH_SETTINGS.preferences, subtitleLanguages: ["pt-BR", "en"] },
      },
    });
    const { host } = first;
    await openSettings();
    await openCategory(PREFERENCES);

    fireEvent.click(within(screen.getByTestId("pref-row-subtitle-languages")).getByRole("button"));
    await screen.findByTestId("language-chosen-subtitle");

    const ptRow = screen.getByRole("group", { name: "Português (Brasil)" });
    fireEvent.click(within(ptRow).getByRole("button", { name: "Move down" }));
    await waitFor(() =>
      expect(host.asked("set_subtitle_languages")).toContainEqual({
        type: "set_subtitle_languages",
        languages: ["en", "pt-BR"],
      }),
    );

    const enRow = screen.getByRole("group", { name: "English" });
    fireEvent.click(within(enRow).getByRole("button", { name: "Remove" }));
    await waitFor(() =>
      expect(host.asked("set_subtitle_languages")).toContainEqual({
        type: "set_subtitle_languages",
        languages: ["pt-BR"],
      }),
    );

    // At 3 languages, note explains limit and all Add a language rows are disabled.
    first.view.unmount();
    const limitHost = mount({
      snapshot: {
        ...WITH_SETTINGS,
        preferences: {
          ...WITH_SETTINGS.preferences,
          subtitleLanguages: ["pt-BR", "en", "es-419"],
        },
      },
    });
    await openSettings();
    const prefsButtons = screen.getAllByTestId("settings-category-preferences");
    const lastPrefsBtn = prefsButtons[prefsButtons.length - 1]!;
    fireEvent.click(within(lastPrefsBtn).getByRole("button"));
    const subRows = screen.getAllByTestId("pref-row-subtitle-languages");
    fireEvent.click(within(subRows[subRows.length - 1]!).getByRole("button"));

    const notes = await screen.findAllByTestId("language-note");
    expect(notes[notes.length - 1]).toHaveTextContent(THREE_CHOSEN_NOTE);
    const addGroups = screen.getAllByTestId("language-add-subtitle");
    const addButtons = within(addGroups[addGroups.length - 1]!).getAllByRole("button");
    expect(addButtons.length).toBeGreaterThan(0);
    for (const button of addButtons) {
      expect(button).toBeDisabled();
    }
    limitHost.view.unmount();
  });

  test("a refused language change in LanguagesSubLevel shows the Host's explanation in role=alert and rolls the list back", async () => {
    const refusal: ActionError = { kind: "store", detail: "the store is read-only" };
    let release!: (answer: ActionError) => void;
    const held = new Promise<ActionError>((resolve) => {
      release = resolve;
    });
    const { host } = mount({
      snapshot: {
        ...WITH_SETTINGS,
        preferences: { ...WITH_SETTINGS.preferences, subtitleLanguages: ["pt-BR", "en"] },
      },
      respond: (action) =>
        action.type === "set_subtitle_languages" ? held : { snapshots: [], answer: null },
    });
    await openSettings();
    await openCategory(PREFERENCES);

    fireEvent.click(within(screen.getByTestId("pref-row-subtitle-languages")).getByRole("button"));
    const chosen = await screen.findByTestId("language-chosen-subtitle");
    const chosenLabels = () =>
      within(chosen)
        .getAllByRole("group")
        .map((group) => group.getAttribute("aria-label"));
    expect(chosenLabels()).toEqual(["Português (Brasil)", "English"]);

    const enRow = within(chosen).getByRole("group", { name: "English" });
    fireEvent.click(within(enRow).getByRole("button", { name: "Remove" }));
    await waitFor(() =>
      expect(host.asked("set_subtitle_languages")).toEqual([
        { type: "set_subtitle_languages", languages: ["pt-BR"] },
      ]),
    );
    expect(chosenLabels()).toEqual(["Português (Brasil)"]);

    release(refusal);
    expect(await screen.findByRole("alert")).toHaveTextContent(explain(refusal));
    await waitFor(() => expect(chosenLabels()).toEqual(["Português (Brasil)", "English"]));
  });

  test("Subtitle appearance steps 5% size and picks colour", async () => {
    const { host } = mount({ snapshot: WITH_SETTINGS });
    await openSettings();
    await openCategory(PREFERENCES);

    fireEvent.click(within(screen.getByTestId("pref-row-subtitle-appearance")).getByRole("button"));
    await screen.findByTestId("settings-sublevel-subtitle-appearance");

    fireEvent.click(
      within(screen.getByTestId("subtitle-color-chips")).getByRole("button", { name: "Yellow" }),
    );
    await waitFor(() =>
      expect(host.asked("set_subtitle_color")).toEqual([
        { type: "set_subtitle_color", color: "#FFFF00" },
      ]),
    );

    fireEvent.click(screen.getByRole("button", { name: "Larger" }));
    await waitFor(() =>
      expect(host.asked("set_subtitle_scale")).toEqual([
        { type: "set_subtitle_scale", scale: stepScale(1, 1) },
      ]),
    );

    const slider = screen.getByRole("slider", { name: "Subtitle size" });
    fireEvent.keyDown(slider, { key: "ArrowLeft" });
    await waitFor(() =>
      expect(host.asked("set_subtitle_scale")).toHaveLength(2),
    );
    vi.spyOn(slider, "getBoundingClientRect").mockReturnValue({
      left: 0,
      width: 200,
      right: 200,
      top: 0,
      bottom: 32,
      height: 32,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    });
    fireEvent.pointerDown(slider, { clientX: 0, button: 0, pointerId: 1 });
    fireEvent.pointerMove(slider, { clientX: 100, pointerId: 1 });
    expect(host.asked("set_subtitle_scale")).toHaveLength(2);
    fireEvent.pointerUp(slider, { clientX: 100, pointerId: 1 });
    await waitFor(() =>
      expect(host.asked("set_subtitle_scale")).toEqual([
        { type: "set_subtitle_scale", scale: stepScale(1, 1) },
        { type: "set_subtitle_scale", scale: stepScale(1, -1) },
        { type: "set_subtitle_scale", scale: 1.65 },
      ]),
    );
  });

  test("Stream buffer & torrent cache dispatches buffer and torrent cache choices", async () => {
    const { host } = mount({ snapshot: WITH_SETTINGS });
    await openSettings();
    await openCategory(PREFERENCES);

    fireEvent.click(within(screen.getByTestId("pref-row-stream-buffer")).getByRole("button"));
    await screen.findByTestId("settings-sublevel-stream-buffer");

    fireEvent.click(
      within(screen.getByTestId("buffer-seconds-chips")).getByRole("button", { name: "10 min" }),
    );
    await waitFor(() =>
      expect(host.asked("set_stream_buffer")).toContainEqual({
        type: "set_stream_buffer",
        seconds: 600,
        megabytes: 512,
      }),
    );

    fireEvent.click(
      within(screen.getByTestId("buffer-megabytes-chips")).getByRole("button", { name: "1 GB" }),
    );
    await waitFor(() =>
      expect(host.asked("set_stream_buffer")).toContainEqual(
        expect.objectContaining({ megabytes: 1024 }),
      ),
    );

    fireEvent.click(within(screen.getByTestId("torrent-cache-chips")).getByRole("button", { name: "8 GB" }));
    await waitFor(() =>
      expect(host.asked("set_torrent_cache")).toEqual([torrentCacheRequest(8000)]),
    );
  });

  test("Up next & featured catalog dispatches autoplay, playback mode, and featured catalog", async () => {
    const { host } = mount({ snapshot: WITH_SETTINGS });
    await openSettings();
    await openCategory(PREFERENCES);

    fireEvent.click(within(screen.getByTestId("pref-row-up-next-playback")).getByRole("button"));
    const sub = await screen.findByTestId("settings-sublevel-up-next");

    fireEvent.click(within(sub).getByRole("switch", { name: AUTOPLAY_SWITCH_LABEL }));
    await waitFor(() =>
      expect(host.asked("set_autoplay")).toEqual([{ type: "set_autoplay", autoplay: false }]),
    );

    fireEvent.click(
      within(screen.getByTestId("up-next-playback-chips")).getByRole("button", {
        name: "Open the Streams picker",
      }),
    );
    await waitFor(() =>
      expect(host.asked("set_up_next_playback")).toEqual([
        { type: "set_up_next_playback", playback: "picker" },
      ]),
    );

    fireEvent.click(
      within(screen.getByTestId("featured-catalog-chips")).getByRole("button", { name: "None" }),
    );
    await waitFor(() =>
      expect(host.asked("clear_featured_catalog")).toEqual([{ type: "clear_featured_catalog" }]),
    );

    fireEvent.click(within(screen.getByTestId("featured-catalog-chips")).getByRole("button", { name: /Top/ }));
    await waitFor(() =>
      expect(host.asked("set_featured_catalog")).toEqual([
        {
          type: "set_featured_catalog",
          addon: "cinemeta",
          catalog: { type: "movie", id: "top" },
        },
      ]),
    );
  });

  test("Metadata source sends the Addon chosen", async () => {
    const { host } = mount({
      snapshot: {
        ...WITH_SETTINGS,
        metadataSource: { chosen: null, inEffect: null, choices: ["cinemeta"] },
      },
    });
    await openSettings();
    await openCategory(PREFERENCES);

    fireEvent.click(within(screen.getByTestId("pref-row-metadata-source")).getByRole("button"));
    const sub = await screen.findByTestId("settings-sublevel-metadata-source");

    fireEvent.click(within(sub).getByRole("button", { name: /Cinemeta/ }));
    await waitFor(() =>
      expect(host.asked("set_metadata_source")).toEqual([
        { type: "set_metadata_source", addon: "cinemeta" },
      ]),
    );
  });

  test("a refused preference surfaces the Host's words", async () => {
    const refusal: ActionError = { kind: "store", detail: "could not save" };
    mount({ snapshot: WITH_SETTINGS, respond: () => refusal });
    await openSettings();
    await openCategory(PREFERENCES);

    fireEvent.click(within(screen.getByTestId("pref-row-autoplay")).getByRole("switch"));
    expect(await screen.findByRole("alert")).toHaveTextContent(explain(refusal));
  });
});

describe("Remote devices leaf (P19, P19b)", () => {
  test("says what to check only where the Host runs on Windows", async () => {
    mount({ snapshot: { ...WITH_DEVICES, onWindows: true }, device: PHONE });
    await openSettings();
    const leaf = await openCategory(DEVICES);

    expect(within(leaf).getByText(/private networks/)).toBeInTheDocument();
  });

  test("draws pairing code, device tile, marks current device, cancels Revoke, and confirms Revoke with Cancel focus", async () => {
    const { host } = mount({ snapshot: WITH_DEVICES, device: PHONE });
    await openSettings();
    const leaf = await openCategory(DEVICES);

    expect(within(leaf).getByText(`http://${ADDRESS}`)).toBeInTheDocument();
    expect(screen.getByTestId(`device-${PHONE.id}`)).toHaveTextContent(/This device/);
    expect(screen.getByTestId(`device-${PHONE.id}`)).not.toHaveTextContent(/connected/);
    expect(screen.getByTestId(`device-${TABLET.id}`)).toHaveTextContent("Last connected 5 Oct 2026");
    expect(screen.getByTestId(`device-tile-${PHONE.id}`)).toBeInTheDocument();
    expect(screen.getByTestId(`device-tile-${TABLET.id}`)).toBeInTheDocument();

    fireEvent.click(within(leaf).getByRole("button", { name: `Revoke ${TABLET.name}` }));
    const cancelConfirm = await screen.findByRole("dialog");
    expect(within(cancelConfirm).getByRole("button", { name: "Cancel" })).toHaveFocus();
    fireEvent.click(within(cancelConfirm).getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(host.asked("revoke_device")).toEqual([]);

    fireEvent.click(within(leaf).getByRole("button", { name: `Revoke ${TABLET.name}` }));
    const confirm = await screen.findByRole("dialog");
    expect(confirm).toHaveTextContent("Last connected 5 Oct 2026");
    fireEvent.click(within(confirm).getByRole("button", { name: "Revoke" }));

    await waitFor(() =>
      expect(host.asked("revoke_device")).toEqual([
        { type: "revoke_device", id: TABLET.id },
      ]),
    );
  });
});

describe("About leaf (P20)", () => {
  test("carries TMDB notice, mark, streamingapp / v{version} row, Licences heading, and GPL licence", async () => {
    mount({ snapshot: WITH_SETTINGS });
    await openSettings();
    const leaf = await openCategory(ABOUT);

    expect(within(leaf).getByRole("img", { name: "The Movie Database (TMDB)" })).toBeInTheDocument();
    expect(within(leaf).getByText(TMDB_NOTICE)).toBeInTheDocument();
    const versionRow = within(leaf).getByTestId("about-version");
    expect(versionRow).toHaveTextContent("streamingapp");
    expect(versionRow).toHaveTextContent("v0.1.810");
    expect(within(leaf).getByRole("heading", { name: "Licences" })).toBeInTheDocument();
    expect(within(leaf).getByText(LICENCE)).toBeInTheDocument();
  });
});
