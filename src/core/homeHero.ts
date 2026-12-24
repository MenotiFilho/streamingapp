/**
 * Pure decisions for Marquee's Home hero, following-focus mode, Continue
 * watching captions, empty state, and collapsible navigation rail (#358).
 *
 * Framework-free (`src/core` per ADR-0035 §1, ADR-0032): no React, no DOM,
 * no Motion imports. The window's components read these decisions and pass
 * them into the Marquee kit primitives.
 */

import { logoReserve } from "./logoReserve";
import { keyOf, type Row } from "./browse";
import { formatShortDuration, timeLeftLabel } from "./duration";
import { heroArt, type HeroSlide } from "./home";
import { featureStep } from "./homeProgramme";
import type { Intent } from "./input";
import type { InputModality } from "./inputModality";
import { entryMatchesTitle } from "./title";
import type { Action, ContinueEntry, MetaPreview, Snapshot } from "./wire";

/** How many Featured catalog items Marquee's rotating hero cycles through (`01.jpg`). */
export const MARQUEE_HERO_SLIDES = 5;

/** How many Continue watching entries the window's hero opens with, before the Featured ones. */
export const HERO_CONTINUE_SLIDES = 3;

/** How many items each Catalog rail on Marquee Home displays. */
export const HOME_RAIL_ITEMS = 20;

/** The two modes of the Home hero (`docs/design-system.md` §8). */
export type MarqueeHeroMode = "rotating" | "following";

/** What a focused row card tells the hero to display in following mode. */
export type HeroFocusTarget =
  | { kind: "continue"; entry: ContinueEntry }
  | { kind: "catalog"; addon: string; meta: MetaPreview };

/** One title of the window's rotating hero. */
export type HeroSlideItem = HeroFocusTarget;

/** A slide's Title, whichever way it came to be one. */
export function heroSlideTitle(slide: HeroSlideItem): { type: string; id: string } {
  return slide.kind === "continue" ? slide.entry.title : slide.meta;
}

/** The logo a slide carries itself. */
export function heroSlideLogo(slide: HeroSlideItem): string | null {
  return (slide.kind === "continue" ? slide.entry.title.logo : slide.meta.logo) ?? null;
}

/**
 * A description as a synopsis, or null where it says nothing: missing, blank, or
 * only the item's rank, as some Catalogs send (#445).
 */
export function synopsisOf(description: string | null | undefined): string | null {
  const rankOnly = /^\s*(?:(?:#|no\.?)\s*)?\d+\s*\.?\s*$/i;
  return !description?.trim() || rankOnly.test(description) ? null : description;
}

/** The key a Title's asked-for synopsis is held under. */
export function synopsisKey(title: { type: string; id: string }): string {
  return `${title.type}:${title.id}`;
}

/**
 * What the window's hero turns through (#512): Continue watching first, which the
 * Host holds itself, so the hero is up before any Addon answers; then the
 * Featured catalog. An entry without a backdrop would be the black it replaces.
 */
export function heroSlides(state: {
  continueWatching: readonly ContinueEntry[];
  /** The Featured catalog's row, null until its Addon answers. */
  featured: Row | null;
}): HeroSlideItem[] {
  const entries = state.continueWatching
    .filter((entry) => entry.title.background && (!entry.watched || entry.upNext))
    .slice(0, HERO_CONTINUE_SLIDES);
  const { featured } = state;
  const metas = (featured?.metas ?? [])
    .slice(0, MARQUEE_HERO_SLIDES)
    .filter((meta) => !entries.some((entry) => entryMatchesTitle(entry, meta.type, meta.id)));
  return [
    ...entries.map((entry): HeroSlideItem => ({ kind: "continue", entry })),
    ...metas.map((meta): HeroSlideItem => ({ kind: "catalog", addon: featured!.addon, meta })),
  ];
}

/**
 * The title a D-pad press on one of the hero's actions turns to: back from Watch
 * now's left, on from Details' right. Null leaves the press to the focus engine,
 * which is how Left on the first title still reaches the rail.
 */
export function heroPadStep(state: {
  control: "watch" | "details";
  intent: Intent;
  index: number;
  count: number;
}): number | null {
  const { control, intent, index, count } = state;
  if (control === "watch" && intent === "left") {
    return featureStep(index, count, -1);
  }
  return control === "details" && intent === "right" ? featureStep(index, count, 1) : null;
}

/** What happens to the following-focus target when focus lands somewhere on Home. */
export type HeroFocusEvent =
  | { kind: "hero-action" }
  | { kind: "row-card"; target: HeroFocusTarget }
  | { kind: "rail" };

/** Resolved artwork and copy handed to the `Hero` kit primitive. */
export type HeroDisplay = {
  mode: MarqueeHeroMode;
  titleKey: string;
  name: string;
  logo: string | null;
  /** Tried where that one is missing, does not load or is blank. */
  logoReserve: string | null;
  backdrop: string | null;
  poster: string | null;
  meta:
    | {
        rating: string | null;
        year: string | null;
        runtime: string | null;
        genres: readonly string[];
      }
    | undefined;
  synopsis: string | null;
};

/**
 * Whether the nav rail expands when one of its items takes focus (ADR-0037):
 * navigation focus and keyboard Tab focus reveal labels and dim the stage;
 * pointer clicks stay collapsed so a click does not flare open.
 */
export function railOpensOn(modality: InputModality, keyboardFocus = false): boolean {
  return modality === "navigation" || keyboardFocus;
}

/** How many times wider the open rail's panel is than its collapsed strip (120 -> 360). */
export const RAIL_PANEL_RATIO = 3;

/**
 * Whether the pointer holds the rail open (ADR-0037, #402). It opens on the
 * rail's own collapsed strip and, once open, stays while the pointer is over the
 * open panel so its labels can be reached. The panel being drawn under a resting
 * pointer opens nothing: `held` is only ever set from the strip. Navigation
 * modality holds nothing, and a pointer that left the window (`x` null) lets go.
 */
export function railHeldByPointer(state: {
  held: boolean;
  /** The pointer's x in the page, or null once it has left the window. */
  x: number | null;
  /** The collapsed rail's width in the same pixels. */
  strip: number;
  modality: InputModality;
}): boolean {
  if (state.modality !== "pointer" || state.x === null || state.x < 0) {
    return false;
  }
  return state.x < state.strip * (state.held ? RAIL_PANEL_RATIO : 1);
}

/**
 * A click on a destination closes the rail under the pointer (#447). It stays
 * closed until the pointer has left the collapsed strip, or the window.
 */
export function railDismissalStands(state: { x: number | null; strip: number }): boolean {
  return state.x !== null && state.x >= 0 && state.x < state.strip;
}

/** Whether the nav rail is expanded right now. */
export function railShouldExpand(state: {
  hovered: boolean;
  focusedInRail: boolean;
  modality: InputModality;
  keyboardFocus?: boolean;
}): boolean {
  if (state.hovered && state.modality === "pointer") {
    return true;
  }
  return state.focusedInRail && railOpensOn(state.modality, state.keyboardFocus);
}

/** Format the nav rail's foot clock in 24-hour `HH:MM` (`01.jpg`: `21:42`). */
export function formatNavClock(now: Date): string {
  return new Intl.DateTimeFormat("en-GB", {
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  }).format(now);
}

/** The first five items of the Featured catalog's row as Marquee hero slides. */
export function marqueeHeroSlides(metas: readonly MetaPreview[]): HeroSlide[] {
  return metas.slice(0, MARQUEE_HERO_SLIDES).map((meta) => {
    const fallback = heroArt(meta);
    return {
      id: meta.id,
      type: meta.type,
      name: meta.name,
      description: meta.description,
      art: fallback.art,
      artKind: fallback.kind,
      poster: meta.poster,
      background: meta.background ?? null,
    };
  });
}

/**
 * Which mode the Home hero is in (#392):
 * - In `pointer` modality, the hero does not follow focus or hover: Home stays
 *   an ordinary page with the rotating hero at the top.
 * - In `navigation` modality, focusing a row card switches to `following` mode
 *   when a Featured catalog is present; otherwise `rotating`.
 */
export function heroMode(
  modality: InputModality,
  hasFeatured: boolean,
  target: HeroFocusTarget | null,
): MarqueeHeroMode {
  if (modality !== "navigation") {
    return "rotating";
  }
  return hasFeatured && target !== null ? "following" : "rotating";
}

/**
 * Whether Home uses the whole-window scrollable page layout (`true` in pointer
 * modality) instead of the pinned hero + sliding rows viewport (`navigation`).
 */
export function homeUsesPageLayout(modality: InputModality): boolean {
  return modality === "pointer";
}

/**
 * Which mode the Home hero is in under navigation modality. Without a Featured
 * catalog (or while its Addon is disabled — ADR-0044 §2), no hero is drawn,
 * so `heroModeForFocus` stays `"rotating"` as the resting value and the caller
 * omits the hero.
 */
export function heroModeForFocus(
  hasFeatured: boolean,
  target: HeroFocusTarget | null,
): MarqueeHeroMode {
  return heroMode("navigation", hasFeatured, target);
}

/**
 * Update the hero's following-focus target. Focusing a hero action returns to
 * rotating; focusing a row card switches to following that card; entering the
 * nav rail preserves whatever the hero was showing so the stage behind the
 * rail's dim does not jump.
 */
export function heroTransitionOnFocus(
  current: HeroFocusTarget | null,
  event: HeroFocusEvent,
): HeroFocusTarget | null {
  switch (event.kind) {
    case "hero-action":
      return null;
    case "row-card":
      return event.target;
    case "rail":
      return current;
  }
}

/**
 * Whether the rotating hero advances on its 15s timer. It rotates only when
 * more than one featured item exists, the hero is in `rotating` mode, and no
 * pointer gesture/press is holding it.
 */
export function heroRotatesInMode(
  slideCount: number,
  mode: MarqueeHeroMode,
  held: boolean,
): boolean {
  return slideCount > 1 && mode === "rotating" && !held;
}

/** The focus region of a Home Catalog row. */
export function homeRowRegionId(rowKey: string): string {
  return `home-row:${rowKey}`;
}

/**
 * The topmost row of Home that holds a focusable card. Continue watching is one
 * whenever it lists an entry; a Catalog row is one once it has cards.
 */
export function topHomeRowId(state: {
  continueWatching: readonly ContinueEntry[];
  rows: readonly Row[];
}): string | null {
  if (state.continueWatching.length > 0) {
    return "home-continue";
  }
  const row = state.rows.find((candidate) => candidate.metas.length > 0);
  return row ? homeRowRegionId(keyOf(row)) : null;
}

/** What the hero follows from the Continue watching row's *See all*: the row's last entry. */
export function continueRowHeroTarget(
  continueWatching: readonly ContinueEntry[],
): HeroFocusTarget | null {
  const entry = continueWatching.at(-1);
  return entry ? { kind: "continue", entry } : null;
}

/**
 * Whether pressing `Up` in the rows returns focus to the rotating hero's
 * actions: true when in `following` mode and currently on the topmost row that
 * holds focusable cards.
 */
export function shouldReturnToRotatingHero(state: {
  mode: MarqueeHeroMode;
  activeRowId: string | null;
  firstFocusableRowId: string | null;
}): boolean {
  return (
    state.mode === "following" &&
    state.activeRowId !== null &&
    state.activeRowId === state.firstFocusableRowId
  );
}

function findMatchingMeta(
  type: string,
  id: string,
  rows: readonly Row[],
): MetaPreview | null {
  for (const row of rows) {
    for (const meta of row.metas) {
      if (meta.type === type && meta.id === id) {
        return meta;
      }
    }
  }
  return null;
}

function findMatchingContinueLogo(
  type: string,
  id: string,
  continueWatching: readonly ContinueEntry[],
): string | null {
  const match = continueWatching.find((entry) => entryMatchesTitle(entry, type, id));
  return match?.title.logo ?? null;
}

function landscapePoster(meta: MetaPreview): string | null {
  return meta.posterShape === "landscape" ? meta.poster : null;
}

/** Resolve the title, artwork, logo and facts the Hero renders. */
export function heroDisplayFor(params: {
  mode: MarqueeHeroMode;
  /** The title the rotating hero is on. */
  slide: HeroSlideItem | null;
  target: HeroFocusTarget | null;
  continueWatching: readonly ContinueEntry[];
  rows: readonly Row[];
  /** The synopses the Host was asked for, by `synopsisKey`. */
  found?: ReadonlyMap<string, string>;
}): HeroDisplay | null {
  const { slide, target, continueWatching, rows } = params;
  const mode = params.mode === "following" && target !== null ? "following" : "rotating";
  const shown = mode === "following" ? target : slide;
  if (!shown) {
    return null;
  }

  // What was asked for stays, so a row landing late does not rewrite the text.
  const asked =
    mode === "rotating" ? params.found?.get(synopsisKey(heroSlideTitle(shown))) : undefined;

  if (shown.kind === "continue") {
    const { entry } = shown;
    const matched = findMatchingMeta(entry.title.type, entry.title.id, rows);
    // The rotating hero says where the person left off; under focus the card does.
    const left = mode === "rotating" ? wideCardNote(entry) : null;
    return {
      mode,
      titleKey: `continue:${entry.title.type}:${entry.title.id}`,
      name: entry.title.name,
      logo: entry.title.logo ?? null,
      logoReserve: logoReserve(entry.title.id, entry.video.id),
      backdrop: entry.title.background ?? matched?.background ?? null,
      poster: matched ? landscapePoster(matched) : null,
      meta:
        matched || left
          ? {
              rating: matched?.imdbRating ?? null,
              year: matched?.releaseInfo ?? null,
              runtime: left,
              genres: matched?.genres ?? [],
            }
          : undefined,
      synopsis: asked ?? synopsisOf(matched?.description),
    };
  }

  const { addon, meta } = shown;
  return {
    mode,
    titleKey:
      mode === "following"
        ? `catalog:${addon}:${meta.type}:${meta.id}`
        : `featured:${meta.type}:${meta.id}`,
    name: meta.name,
    logo: meta.logo ?? findMatchingContinueLogo(meta.type, meta.id, continueWatching),
    logoReserve: logoReserve(meta.id),
    backdrop: meta.background ?? null,
    poster: landscapePoster(meta),
    meta: {
      rating: meta.imdbRating,
      year: meta.releaseInfo,
      runtime: null,
      genres: meta.genres,
    },
    synopsis: asked ?? synopsisOf(meta.description),
  };
}

/**
 * What pressing **Watch now** on the rotating hero asks of the Host:
 * resume directly when the Title has a Watch-progress entry, else
 * open its Title so Streams can be chosen.
 */
export type HeroWatchIntent =
  | { kind: "resume"; action: Extract<Action, { type: "resume" }> }
  | { kind: "open_title"; addon: string; preview: MetaPreview };

export function heroWatchIntent(
  meta: MetaPreview,
  addon: string,
  continueWatching: readonly ContinueEntry[],
): HeroWatchIntent {
  const action = continueWatching
    .filter((entry) => entryMatchesTitle(entry, meta.type, meta.id))
    .map(resumeAction)
    .find((each) => each !== null);
  return action ? { kind: "resume", action } : { kind: "open_title", addon, preview: meta };
}

/** What resumes an entry where it was left, or null when it was not started. */
export function resumeAction(
  entry: ContinueEntry,
): Extract<Action, { type: "resume" }> | null {
  return entry.watched || entry.position === null
    ? null
    : { type: "resume", video: { type: entry.title.type, id: entry.video.id } };
}

function episodeTagOf(entry: ContinueEntry): string | null {
  const { season, episode } = entry.video;
  if (season === null && episode === null) {
    return null;
  }
  const parts: string[] = [];
  if (season !== null) {
    parts.push(`S${season}`);
  }
  if (episode !== null) {
    parts.push(`E${episode}`);
  }
  return parts.join(" ");
}

/**
 * The secondary line under a Continue watching WideCard (`01.jpg`):
 * `S2 E3 · 31 min left`, `1 h 51 min left`, or `S1 E5 · Up next`.
 */
export function wideCardNote(entry: ContinueEntry): string {
  const episode = episodeTagOf(entry);

  let status: string;
  if (entry.upNext && entry.position === null) {
    status = "Up next";
  } else if (entry.watched) {
    status = "Watched";
  } else if (entry.position === null) {
    status = "Not started";
  } else if (entry.duration === null) {
    status = `${formatShortDuration(entry.position)} in`;
  } else {
    const remaining = Math.max(0, entry.duration - entry.position);
    status = timeLeftLabel(remaining);
  }

  return episode ? `${episode} · ${status}` : status;
}

/** Empty state when Home has no declared Catalogs (`docs/design-system.md` §10). */
export type MarqueeHomeEmptyState = {
  title: string;
  body: string;
  action: "addons";
};

export function marqueeHomeEmptyState(
  snapshot: Snapshot | null,
  catalogCount: number,
): MarqueeHomeEmptyState | null {
  if (!snapshot || catalogCount > 0) {
    return null;
  }
  return snapshot.addons.length === 0
    ? {
        title: "No Addons configured",
        body: "Add an Addon to browse Catalogs on Home.",
        action: "addons",
      }
    : {
        title: "No Catalogs available",
        body: "Enable an Addon with a Catalog, or add one in Addons.",
        action: "addons",
      };
}
