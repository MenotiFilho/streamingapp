/**
 * Marquee Settings screen & sub-level decisions, kept out of the drawing (ADR-0032).
 *
 * Pure formatting, row assembly, and sub-level metadata shared across
 * `MarqueeSettings` and `MarqueeSettingsSubLevels`.
 */

import { catalogKey, declaredCatalogs, keyOf, type DeclaredCatalog } from "./browse";
import {
  ADDON_TEXT_SWITCH_LABEL,
  ARM_SWITCH_LABEL,
  AUTOPLAY_SWITCH_LABEL,
  CAST_SWITCH_HELP,
  CAST_SWITCH_LABEL,
  MORE_LIKE_THIS_SWITCH_HELP,
  MORE_LIKE_THIS_SWITCH_LABEL,
  STREAM_BUFFER_MEGABYTES,
  STREAM_BUFFER_SECONDS,
  SUBTITLE_COLORS,
  SUBTITLE_SCALE_DEFAULT,
  SUBTITLE_SCALE_MAX,
  SUBTITLE_SCALE_MIN,
  UP_NEXT_PLAYBACK_CHOICES,
  addonTextShown,
  armEnabled,
  autoplayOn,
  colorSelected,
  formatBufferMegabytes,
  formatBufferSeconds,
  formatScale,
  formatTorrentCache,
  heldPreferences,
  scaleSelected,
  titleRowsOn,
} from "./controls";
import { FOLLOW_THE_FILE, languageName } from "./languages";
import { SETTINGS_LEVEL_PREFIX } from "./settingsRegister";
import type { Action, Mode, Snapshot, UpNextPlayback, DeviceSummary } from "./wire";

export type PreferenceSubLevelId =
  | "subtitle-languages"
  | "audio-languages"
  | "subtitle-appearance"
  | "stream-buffer"
  | "up-next"
  | "metadata-source"
  | "mode";

export type PreferenceSubLevelMeta = {
  id: PreferenceSubLevelId;
  levelId: string;
  crumb: string;
  title: string;
  intro: string;
};

export const PREFERENCE_SUB_LEVELS: Record<PreferenceSubLevelId, PreferenceSubLevelMeta> = {
  "subtitle-languages": {
    id: "subtitle-languages",
    levelId: `${SETTINGS_LEVEL_PREFIX}subtitle-languages`,
    crumb: "Preferences",
    title: "Subtitle languages",
    intro:
      "The Host picks the first of these a Stream carries. Up to three; with none, it follows the file: the subtitle the file marks as default, if it has one.",
  },
  "audio-languages": {
    id: "audio-languages",
    levelId: `${SETTINGS_LEVEL_PREFIX}audio-languages`,
    crumb: "Preferences",
    title: "Audio languages",
    intro:
      "The Host picks the first of these a Stream carries. Up to three; with none, it follows the file.",
  },
  "subtitle-appearance": {
    id: "subtitle-appearance",
    levelId: `${SETTINGS_LEVEL_PREFIX}subtitle-appearance`,
    crumb: "Preferences",
    title: "Subtitle appearance",
    intro:
      "How the Player draws subtitles, on every Stream. A styled (ASS) track keeps the colours it was made with; the size reaches both kinds.",
  },
  "stream-buffer": {
    id: "stream-buffer",
    levelId: `${SETTINGS_LEVEL_PREFIX}stream-buffer`,
    crumb: "Preferences",
    title: "Stream buffer & torrent cache",
    intro:
      "How far ahead the Player reads, so a dip in the network is ridden out. It stops at whichever limit comes first.",
  },
  "up-next": {
    id: "up-next",
    levelId: `${SETTINGS_LEVEL_PREFIX}up-next`,
    crumb: "Preferences",
    title: "Up next & featured catalog",
    intro: "The Host's own choices, the same on every client.",
  },
  "metadata-source": {
    id: "metadata-source",
    levelId: `${SETTINGS_LEVEL_PREFIX}metadata-source`,
    crumb: "Preferences",
    title: "Metadata source",
    intro: "Where Discover and Title pages come from. TMDB answers when the Addon cannot.",
  },
  mode: {
    id: "mode",
    levelId: `${SETTINGS_LEVEL_PREFIX}mode`,
    crumb: "Preferences",
    title: "Mode",
    intro:
      "How this TV is used. Full mode is browsed on the TV with its remote. Receiver mode only plays, and everything else is done from a phone.",
  },
};

/** Summarize a language list for the Preferences row value. */
export function languagesSummary(tags: readonly string[]): string {
  return tags.length === 0 ? FOLLOW_THE_FILE : tags.map(languageName).join(", ");
}

/** Summarize subtitle colour and scale for the Preferences row value (`White · Default`). */
export function subtitleAppearanceSummary(color: string, scale: number): string {
  const known = SUBTITLE_COLORS.find((choice) => colorSelected(color, choice.color));
  const colorLabel = known ? known.label : color.toUpperCase();
  const sizeLabel = scaleSelected(scale, SUBTITLE_SCALE_DEFAULT)
    ? "Default"
    : formatScale(scale);
  return `${colorLabel} · ${sizeLabel}`;
}

/** Label for an `UpNextPlayback` preference. */
export function upNextPlaybackLabel(playback: UpNextPlayback): string {
  return (
    UP_NEXT_PLAYBACK_CHOICES.find((choice) => choice.playback === playback)?.label ??
    "Play directly"
  );
}

/** Summarize the Stream buffer pair (`5 min · 512 MB`, `10 min · 1 GB`). */
export function streamBufferSummary(buffer: { seconds: number; megabytes: number }): string {
  const secondsLabel =
    STREAM_BUFFER_SECONDS.find((choice) => choice.seconds === buffer.seconds)?.label ??
    formatBufferSeconds(buffer.seconds);
  const megabytesLabel =
    STREAM_BUFFER_MEGABYTES.find((choice) => choice.megabytes === buffer.megabytes)?.label ??
    formatBufferMegabytes(buffer.megabytes);
  return `${secondsLabel} · ${megabytesLabel}`;
}

/** Summarize the Featured catalog for the Preferences row (`Popular · Cinemeta` or `None`). */
export function featuredCatalogSummary(
  snapshot: Pick<Snapshot, "addons" | "featuredCatalog"> | null,
): string {
  const featured = snapshot?.featuredCatalog ?? null;
  if (!featured) {
    return "None";
  }
  const addon = snapshot?.addons.find((held) => held.id === featured.addon);
  const catalog = addon?.catalogs.find(
    (held) => held.type === featured.catalog.type && held.id === featured.catalog.id,
  );
  const catalogLabel = catalog?.name ?? featured.catalog.id;
  const addonLabel = addon?.name ?? featured.addon;
  return `${catalogLabel} · ${addonLabel}`;
}

/** A date as the device list prints it: `12 Nov 2026`. */
function deviceDate(milliseconds: number): string {
  return new Intl.DateTimeFormat("en-GB", {
    day: "numeric",
    month: "short",
    year: "numeric",
  }).format(new Date(milliseconds));
}

/** Paired-at detail string for `DeviceRow` (`Paired 12 Nov 2026`). */
export function formatPairedDetail(milliseconds: number): string {
  return `Paired ${deviceDate(milliseconds)}`;
}

type DeviceDates = Pick<DeviceSummary, "pairedAt" | "lastConnectedAt">;

/**
 * What tells one Device from another of the same name: when it paired and, once
 * it has connected, when it last did.
 */
export function formatDeviceDetail(device: DeviceDates, now: number): string {
  const paired = formatPairedDetail(device.pairedAt);
  const at = device.lastConnectedAt;
  if (at === null) {
    return paired;
  }
  const day = new Date(at).toDateString();
  const yesterday = new Date(now);
  yesterday.setDate(yesterday.getDate() - 1);
  const said =
    day === new Date(now).toDateString()
      ? "today"
      : day === yesterday.toDateString()
        ? "yesterday"
        : deviceDate(at);
  return `${paired} · Last connected ${said}`;
}

/** What the revoke question says under the Device's name. */
export function revokeConsequence(device: DeviceDates, now: number): string {
  return `${formatDeviceDetail(device, now)}. The device's token stops working immediately. Every other paired device keeps working.`;
}

export type PreferenceSwitchId =
  | "autoplay"
  | "arm-enabled"
  | "addon-text"
  | "cast"
  | "more-like-this";

/** The Action a Preferences switch sends when it is flipped. */
export function preferenceSwitchAction(id: PreferenceSwitchId, next: boolean): Action {
  switch (id) {
    case "autoplay":
      return { type: "set_autoplay", autoplay: next };
    case "arm-enabled":
      return { type: "set_arm_enabled", enabled: next };
    case "addon-text":
      return { type: "set_show_addon_text", show: next };
    case "cast":
      return { type: "set_show_cast", show: next };
    case "more-like-this":
      return { type: "set_show_more_like_this", show: next };
  }
}

export type PreferenceListEntry =
  | {
      kind: "sublevel";
      id: string;
      icon: "captions" | "audio-lines" | "sliders-horizontal" | "play" | "house" | "film" | "gauge" | "disk" | "device";
      label: string;
      value: string;
      subLevel: PreferenceSubLevelId;
    }
  | {
      kind: "switch";
      id: PreferenceSwitchId;
      icon: "skip-forward" | "globe" | "info" | "users" | "film";
      label: string;
      /** One line of help under the label. */
      description?: string;
      checked: boolean;
    };

/** Ordered Preferences list rows matching `19 Settings · preferences`. */
export function preferenceListEntries(snapshot: Snapshot | null): PreferenceListEntry[] {
  const subtitleLanguages = snapshot?.preferences.subtitleLanguages ?? [];
  const audioLanguages = snapshot?.preferences.audioLanguages ?? [];
  const held = heldPreferences(snapshot);
  const titleRows = titleRowsOn(snapshot);

  return [
    {
      kind: "sublevel",
      id: "subtitle-languages",
      icon: "captions",
      label: "Subtitle languages",
      value: languagesSummary(subtitleLanguages),
      subLevel: "subtitle-languages",
    },
    {
      kind: "sublevel",
      id: "audio-languages",
      icon: "audio-lines",
      label: "Audio languages",
      value: languagesSummary(audioLanguages),
      subLevel: "audio-languages",
    },
    {
      kind: "sublevel",
      id: "subtitle-appearance",
      icon: "sliders-horizontal",
      label: "Subtitle appearance",
      value: subtitleAppearanceSummary(held.subtitleColor, held.subtitleScale),
      subLevel: "subtitle-appearance",
    },
    {
      kind: "switch",
      id: "autoplay",
      icon: "skip-forward",
      label: AUTOPLAY_SWITCH_LABEL,
      checked: autoplayOn(snapshot),
    },
    {
      kind: "sublevel",
      id: "up-next-playback",
      icon: "play",
      label: "Play on an Up next",
      value: upNextPlaybackLabel(held.upNextPlayback),
      subLevel: "up-next",
    },
    {
      kind: "sublevel",
      id: "featured-catalog",
      icon: "house",
      label: "Featured catalog",
      value: featuredCatalogSummary(snapshot),
      subLevel: "up-next",
    },
    {
      kind: "sublevel",
      id: "metadata-source",
      icon: "film",
      label: "Metadata source",
      value: metadataSourceSummary(snapshot),
      subLevel: "metadata-source",
    },
    {
      kind: "sublevel",
      id: "stream-buffer",
      icon: "gauge",
      label: "Stream buffer",
      value: streamBufferSummary(held.streamBuffer),
      subLevel: "stream-buffer",
    },
    {
      kind: "sublevel",
      id: "torrent-cache",
      icon: "disk",
      label: "Torrent cache",
      value: formatTorrentCache(held.torrentCacheMegabytes),
      subLevel: "stream-buffer",
    },
    {
      kind: "switch",
      id: "arm-enabled",
      icon: "globe",
      label: ARM_SWITCH_LABEL,
      checked: armEnabled(snapshot),
    },
    {
      kind: "switch",
      id: "addon-text",
      icon: "info",
      label: ADDON_TEXT_SWITCH_LABEL,
      checked: addonTextShown(snapshot),
    },
    {
      kind: "switch",
      id: "cast",
      icon: "users",
      label: CAST_SWITCH_LABEL,
      description: CAST_SWITCH_HELP,
      checked: titleRows.cast,
    },
    {
      kind: "switch",
      id: "more-like-this",
      icon: "film",
      label: MORE_LIKE_THIS_SWITCH_LABEL,
      description: MORE_LIKE_THIS_SWITCH_HELP,
      checked: titleRows.moreLikeThis,
    },
    ...modeEntry(snapshot),
  ];
}

const MODE_LABELS: Record<Mode, string> = { full: "Full mode", receiver: "Receiver mode" };

export type ModeChoice = { mode: Mode; label: string; selected: boolean };

/** The modes to choose among: none unless the Host offers more than one. */
export function modeChoices(snapshot: Pick<Snapshot, "mode"> | null): ModeChoice[] {
  const held = snapshot?.mode ?? null;
  if (!held || held.offered.length < 2) {
    return [];
  }
  return held.offered.map((mode) => ({
    mode,
    label: MODE_LABELS[mode],
    selected: mode === held.chosen,
  }));
}

export function modeAction(mode: Mode): Action {
  return { type: "set_mode", mode };
}

function modeEntry(snapshot: Snapshot | null): PreferenceListEntry[] {
  const choices = modeChoices(snapshot);
  if (choices.length === 0) {
    return [];
  }
  return [
    {
      kind: "sublevel",
      id: "mode",
      icon: "device",
      label: "Mode",
      value: choices.find((choice) => choice.selected)?.label ?? "Not chosen",
      subLevel: "mode",
    },
  ];
}

/** Action sent when picking or clearing the Featured catalog. */
export function featuredCatalogAction(choice: DeclaredCatalog | null): Action {
  return choice === null
    ? { type: "clear_featured_catalog" }
    : {
        type: "set_featured_catalog",
        addon: choice.addon,
        catalog: { type: choice.catalog.type, id: choice.catalog.id },
      };
}

/** Active featured key (`addon/type/id`) or null. */
export function activeFeaturedKey(snapshot: Pick<Snapshot, "featuredCatalog"> | null): string | null {
  const featured = snapshot?.featuredCatalog ?? null;
  return featured
    ? keyOf({
        addon: featured.addon,
        type: featured.catalog.type,
        id: featured.catalog.id,
      })
    : null;
}

/** Featured catalog choices from enabled Addons (`declaredCatalogs`). */
export function featuredCatalogChoices(
  snapshot: Snapshot | null,
): Array<{ key: string; label: string; catalog: DeclaredCatalog }> {
  return declaredCatalogs(snapshot).map((choice) => {
    const addon =
      snapshot?.addons.find((held) => held.id === choice.addon)?.name ?? choice.addon;
    return {
      key: catalogKey(choice),
      label: `${choice.catalog.name} · ${addon}`,
      catalog: choice,
    };
  });
}

const TMDB_SOURCE = "TMDB";

/** The Metadata source Settings reads: what the Host holds, and the Addons' names. */
type SourceSnapshot = Pick<Snapshot, "addons" | "metadataSource"> | null;

export type MetadataSourceChoice = {
  /** `null` is TMDB. */
  addon: string | null;
  label: string;
  selected: boolean;
};

/** TMDB, then each Addon the Host says may be chosen (ADR-0054). */
export function metadataSourceChoices(snapshot: SourceSnapshot): MetadataSourceChoice[] {
  const chosen = snapshot?.metadataSource.chosen ?? null;
  const addons = (snapshot?.metadataSource.choices ?? []).map((id) => ({
    addon: id,
    label: snapshot?.addons.find((held) => held.id === id)?.name ?? id,
    selected: id === chosen,
  }));
  return [{ addon: null, label: TMDB_SOURCE, selected: chosen === null }, ...addons];
}

export function metadataSourceAction(addon: string | null): Action {
  return { type: "set_metadata_source", addon };
}

/** Why TMDB answers for a chosen Addon that is not in effect. */
function fallbackNote(snapshot: NonNullable<SourceSnapshot>): string | null {
  const { chosen, inEffect, choices } = snapshot.metadataSource;
  if (chosen === null || chosen === inEffect) {
    return null;
  }
  const addon = snapshot.addons.find((held) => held.id === chosen);
  if (!addon) {
    return "The chosen Addon was removed. TMDB is being used.";
  }
  // Eligibility first: enabling an Addon that no longer qualifies would not help.
  return choices.includes(chosen)
    ? `${addon.name} is disabled. TMDB is being used until it is enabled.`
    : `${addon.name} no longer describes movies and series by TMDB id. TMDB is being used.`;
}

/** What the setting says under its choices, in reading order. */
export function metadataSourceNotes(snapshot: SourceSnapshot): string[] {
  if (!snapshot) {
    return [];
  }
  const notes = [
    fallbackNote(snapshot),
    snapshot.metadataSource.choices.length === 0
      ? "An Addon that describes movies and series by TMDB id would appear here."
      : null,
  ];
  return notes.filter((note): note is string => note !== null);
}

/** The Preferences row value: what answers now. */
export function metadataSourceSummary(snapshot: SourceSnapshot): string {
  const { chosen = null, inEffect = null } = snapshot?.metadataSource ?? {};
  if (chosen === null) {
    return TMDB_SOURCE;
  }
  if (chosen !== inEffect) {
    return `${TMDB_SOURCE} for now`;
  }
  return snapshot?.addons.find((held) => held.id === chosen)?.name ?? chosen;
}

/** Clamped font scale multiplier for the Settings subtitle appearance preview. */
export function clampPreviewScale(scale: number): number {
  if (!Number.isFinite(scale)) {
    return SUBTITLE_SCALE_DEFAULT;
  }
  return Math.min(SUBTITLE_SCALE_MAX, Math.max(SUBTITLE_SCALE_MIN, scale));
}

/**
 * What mpv draws a plain-text subtitle with where the Host says nothing but
 * colour and scale (mpv 0.42, `sub/osd.c`, `sub_style_conf`): `sans-serif` at
 * 38, not bold, a black outline of 1.65 and no shadow, all in units of a window
 * 720 high. A styled (ASS) Track keeps its own.
 */
const MPV_SUB_SIZE = 38;
const MPV_SUB_OUTLINE = 1.65;
/**
 * libass takes the size as the font's cell height, not its em. This is Arial's
 * ratio, which is what `sans-serif` is on Windows.
 */
const EM_PER_CELL = 2048 / (1854 + 434);

/** The preview line's measures, in reference-frame units on a 1080 window. */
export function previewCue(scale: number): { fontSize: number; outline: number } {
  const perUnit = (1080 / 720) * scale;
  return {
    fontSize: Math.round(MPV_SUB_SIZE * EM_PER_CELL * perUnit),
    outline: Math.round(MPV_SUB_OUTLINE * perUnit * 100) / 100,
  };
}
