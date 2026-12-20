import { describe, expect, it } from "vitest";

import type { Row } from "./browse";
import {
  HOME_RAIL_ITEMS,
  MARQUEE_HERO_SLIDES,
  formatNavClock,
  heroDisplayFor,
  heroMode,
  heroModeForFocus,
  heroRotatesInMode,
  continueRowHeroTarget,
  continueRowLanding,
  linedUpAbove,
  homeRowRegionId,
  topHomeRowId,
  heroTransitionOnFocus,
  heroWatchIntent,
  homeUsesPageLayout,
  marqueeHeroSlides,
  marqueeHomeEmptyState,
  railOpensOn,
  railHeldByPointer,
  railShouldExpand,
  shouldReturnToRotatingHero,
  wideCardNote,
} from "./homeHero";
import type { ContinueEntry, MetaPreview, Snapshot } from "./wire";

function meta(overrides: Partial<MetaPreview> = {}): MetaPreview {
  return {
    id: "tt1",
    type: "movie",
    name: "Dune: Part Two",
    poster: "https://images.test/dune-poster.jpg",
    posterShape: "poster",
    background: "https://images.test/dune-bg.jpg",
    releaseInfo: "2024",
    imdbRating: "8.4",
    genres: ["Action", "Adventure", "Drama"],
    description: "Paul Atreides unites with the Fremen.",
    ...overrides,
  };
}

function continueEntry(overrides: Partial<ContinueEntry> = {}): ContinueEntry {
  return {
    video: {
      id: "tt3582092:2:4",
      name: "Episode 4",
      season: 2,
      episode: 4,
      thumbnail: "https://images.test/tlou-still.jpg",
      airDate: null,
      description: null,
    },
    title: {
      addon: "cinemeta",
      id: "tt3582092",
      type: "series",
      name: "The Last of Us",
      poster: "https://images.test/tlou-poster.jpg",
      background: "https://images.test/tlou-bg.jpg",
      logo: "https://images.test/tlou-logo.png",
    },
    position: 2400,
    duration: 3360,
    watched: false,
    upNext: false,
    unplayable: null,
    ...overrides,
  };
}

const SNAPSHOT: Snapshot = {
  revision: 1,
  playback: {
    state: "idle",
    autoplay: null,
    picture: "in_window",
    failure: null,
    nowPlaying: null,
    episode: null,
    position: null,
    duration: null,
    buffered: null,
    tracks: [],
    chapters: [],
    chapter: null,
    speed: null,
    volume: null,
    muted: null,
    subtitleDelay: null,
    stalled: false,
    torrent: null,
    crop: null,
    aspect: null,
    resolution: null,
    statistics: null,
  },
  preferences: {
    subtitleLanguages: [],
    audioLanguages: [],
    subtitleColor: "#FFFFFF",
    subtitleScale: 1,
    streamBuffer: { seconds: 300, megabytes: 512 },
    torrentCache: { megabytes: 2000 },
    upNextPlayback: "direct",
    autoplay: true,
  },
  addons: [],
  featuredCatalog: null,
  protection: { backend: "file", tmdbHeld: false, stremioHeld: false },
  continueWatching: [],
  watchProgress: [],
  devices: [],
  pairingCode: "----",
  address: null,
};

describe("Marquee nav rail expansion decisions (ADR-0037)", () => {
  it("opens on navigation focus or keyboard Tab focus, and stays collapsed on pointer clicks", () => {
    expect(railOpensOn("navigation")).toBe(true);
    expect(railOpensOn("pointer")).toBe(false);
    expect(railOpensOn("pointer", true)).toBe(true);
  });

  it("expands on hover in pointer modality, and on focus in navigation or keyboard Tab", () => {
    expect(railShouldExpand({ hovered: true, focusedInRail: false, modality: "pointer" })).toBe(
      true,
    );
    expect(railShouldExpand({ hovered: false, focusedInRail: true, modality: "navigation" })).toBe(
      true,
    );
    expect(railShouldExpand({ hovered: false, focusedInRail: true, modality: "pointer" })).toBe(
      false,
    );
    expect(
      railShouldExpand({
        hovered: false,
        focusedInRail: true,
        modality: "pointer",
        keyboardFocus: true,
      }),
    ).toBe(true);
    expect(
      railShouldExpand({
        hovered: false,
        focusedInRail: false,
        modality: "pointer",
        keyboardFocus: true,
      }),
    ).toBe(false);
    expect(
      railShouldExpand({ hovered: false, focusedInRail: false, modality: "navigation" }),
    ).toBe(false);
  });

  it("does not let a hover hold the rail in navigation modality", () => {
    expect(
      railShouldExpand({ hovered: true, focusedInRail: false, modality: "navigation" }),
    ).toBe(false);
  });

  describe("the pointer holding the rail open (#402)", () => {
    const hold = (held: boolean, x: number | null, modality: "pointer" | "navigation" = "pointer") =>
      railHeldByPointer({ held, x, strip: 120, modality });

    it("opens on the collapsed strip only", () => {
      expect(hold(false, 60)).toBe(true);
      expect(hold(false, 119)).toBe(true);
      expect(hold(false, 120)).toBe(false);
      expect(hold(false, 250)).toBe(false);
    });

    it("stays while over the open panel and lets go past it", () => {
      expect(hold(true, 250)).toBe(true);
      expect(hold(true, 359)).toBe(true);
      expect(hold(true, 360)).toBe(false);
      expect(hold(true, 900)).toBe(false);
    });

    it("lets go when the pointer leaves the window", () => {
      expect(hold(true, null)).toBe(false);
      expect(hold(false, null)).toBe(false);
    });

    it("holds nothing in navigation modality", () => {
      expect(hold(false, 60, "navigation")).toBe(false);
      expect(hold(true, 200, "navigation")).toBe(false);
    });
  });

  it("formats the rail foot clock in 24-hour HH:MM", () => {
    expect(formatNavClock(new Date(2026, 10, 27, 21, 42))).toBe("21:42");
  });
});

describe("Marquee hero mode, rotation and following focus", () => {
  it("caps each catalog rail at twenty items", () => {
    expect(HOME_RAIL_ITEMS).toBe(20);
  });

  it("keeps up to five featured slides", () => {
    expect(MARQUEE_HERO_SLIDES).toBe(5);
    const slides = marqueeHeroSlides(
      Array.from({ length: 8 }, (_, index) => meta({ id: `tt${index}`, name: `Film ${index}` })),
    );
    expect(slides.map((slide) => slide.id)).toEqual(["tt0", "tt1", "tt2", "tt3", "tt4"]);
  });

  it("keeps Home rotating in pointer modality and follows focus only in navigation modality", () => {
    const target = { kind: "continue", entry: continueEntry() } as const;

    expect(homeUsesPageLayout("pointer")).toBe(true);
    expect(homeUsesPageLayout("navigation")).toBe(false);

    expect(heroMode("pointer", true, null)).toBe("rotating");
    expect(heroMode("pointer", true, target)).toBe("rotating");
    expect(heroMode("navigation", true, null)).toBe("rotating");
    expect(heroMode("navigation", true, target)).toBe("following");
    expect(heroMode("navigation", false, target)).toBe("rotating");

    expect(heroModeForFocus(true, null)).toBe("rotating");
    expect(heroModeForFocus(true, target)).toBe("following");
    expect(heroModeForFocus(false, target)).toBe("rotating");

    // Entering the rail keeps the hero's current target steady behind the dim.
    expect(heroTransitionOnFocus(target, { kind: "rail" })).toBe(target);
    expect(heroTransitionOnFocus(target, { kind: "hero-action" })).toBeNull();

    const catalogTarget = { kind: "catalog", addon: "cinemeta", meta: meta() } as const;
    expect(heroTransitionOnFocus(null, { kind: "row-card", target: catalogTarget })).toBe(
      catalogTarget,
    );
  });

  it("rotates only in rotating mode when multiple slides exist and nothing holds it", () => {
    expect(heroRotatesInMode(5, "rotating", false)).toBe(true);
    expect(heroRotatesInMode(1, "rotating", false)).toBe(false);
    expect(heroRotatesInMode(5, "following", false)).toBe(false);
    expect(heroRotatesInMode(5, "rotating", true)).toBe(false);
  });

  it("returns to rotating hero only on Up from the topmost focusable row", () => {
    expect(
      shouldReturnToRotatingHero({
        mode: "following",
        activeRowId: "home-continue",
        firstFocusableRowId: "home-continue",
      }),
    ).toBe(true);
    expect(
      shouldReturnToRotatingHero({
        mode: "following",
        activeRowId: "home-row:cinemeta/movie/top",
        firstFocusableRowId: "home-continue",
      }),
    ).toBe(false);
    expect(
      shouldReturnToRotatingHero({
        mode: "rotating",
        activeRowId: "home-continue",
        firstFocusableRowId: "home-continue",
      }),
    ).toBe(false);
  });

  it("resolves Continue watching wordmark logo and enriches meta from loaded rows when present", () => {
    const entry = continueEntry();
    const row: Row = {
      addon: "cinemeta",
      type: "series",
      id: "top",
      name: "Popular series",
      offset: 1,
      done: true,
      failure: null,
      metas: [
        meta({
          id: "tt3582092",
          type: "series",
          name: "The Last of Us",
          releaseInfo: "2023–",
          imdbRating: "8.4",
          genres: ["Action", "Adventure", "Drama"],
          description: "After a global pandemic destroys civilization.",
        }),
      ],
    };

    const display = heroDisplayFor({
      mode: "following",
      rotatingItem: meta(),
      target: { kind: "continue", entry },
      continueWatching: [entry],
      rows: [row],
    });

    expect(display).toMatchObject({
      mode: "following",
      name: "The Last of Us",
      logo: "https://images.test/tlou-logo.png",
      backdrop: "https://images.test/tlou-bg.jpg",
      poster: null,
      meta: {
        rating: "8.4",
        year: "2023–",
        genres: ["Action", "Adventure", "Drama"],
      },
      synopsis: "After a global pandemic destroys civilization.",
    });
  });

  it("never stretches a portrait poster into the hero backdrop fallback", () => {
    const portraitOnly = meta({ id: "tt9", background: null, posterShape: "poster" });
    const display = heroDisplayFor({
      mode: "following",
      rotatingItem: null,
      target: { kind: "catalog", addon: "cinemeta", meta: portraitOnly },
      continueWatching: [],
      rows: [],
    });

    expect(display?.backdrop).toBeNull();
    expect(display?.poster).toBeNull();
  });

  it("resumes on Watch now when a resumable Continue watching entry exists, else opens Title", () => {
    const featuredMovie = meta({ id: "tt3582092", type: "series" });
    expect(heroWatchIntent(featuredMovie, "cinemeta", [continueEntry()])).toEqual({
      kind: "resume",
      action: { type: "resume", video: { type: "series", id: "tt3582092:2:4" } },
    });

    const unplayableEntry = continueEntry({
      unplayable: { reason: "addon_disabled", addon: "cinemeta" },
    });
    expect(heroWatchIntent(featuredMovie, "cinemeta", [unplayableEntry])).toEqual({
      kind: "open_title",
      addon: "cinemeta",
      preview: featuredMovie,
    });
  });
});

describe("Home's top row and the Continue watching row's hero (#391)", () => {
  const unplayable = (id: string) =>
    continueEntry({
      video: { ...continueEntry().video, id },
      unplayable: { reason: "addon_disabled", addon: "cinemeta" },
    });
  const row = (id: string, metas: MetaPreview[]): Row => ({
    addon: "cinemeta",
    type: "movie",
    id,
    name: id,
    offset: 1,
    done: true,
    metas,
    failure: null,
  });
  const rows = [row("silent", []), row("top", [meta()])];

  it("is Continue watching whenever it lists an entry, playable or not", () => {
    for (const continueWatching of [[continueEntry()], [unplayable("a"), unplayable("b")]]) {
      expect(topHomeRowId({ continueWatching, rows })).toBe("home-continue");
    }
  });

  it("is otherwise the first Catalog row with cards, or none", () => {
    expect(topHomeRowId({ continueWatching: [], rows })).toBe(homeRowRegionId("cinemeta/movie/top"));
    expect(topHomeRowId({ continueWatching: [], rows: [row("silent", [])] })).toBeNull();
  });

  it("shows the last playable entry behind the row's See all", () => {
    const playable = continueEntry();
    expect(continueRowHeroTarget([playable, unplayable("b")])).toEqual({
      kind: "continue",
      entry: playable,
    });
  });

  describe("where a move into Continue watching lands (#391, #403)", () => {
    const top = homeRowRegionId("cinemeta/movie/top");
    const playable = continueEntry({ video: { ...continueEntry().video, id: "p" } });
    const land = (
      intent: "up" | "down" | "left",
      activeRowId: string | null,
      continueWatching: ContinueEntry[],
      linedUp = false,
    ) => continueRowLanding({ intent, activeRowId, continueWatching, rows, linedUp });

    it("names See all when no entry is playable, from the hero and from the first Catalog row", () => {
      const none = [unplayable("a")];
      expect(land("down", "home-hero", none)).toEqual({ kind: "see-all" });
      expect(land("up", top, none)).toEqual({ kind: "see-all" });
      expect(land("down", top, none)).toBeNull();
      expect(land("up", "home-continue", none)).toBeNull();
      expect(land("left", "home-hero", none)).toBeNull();
      expect(land("down", null, none)).toBeNull();
    });

    it("names the first playable entry when the leading ones are unplayable", () => {
      const row = [unplayable("a"), unplayable("b"), playable, continueEntry()];
      expect(land("down", "home-hero", row)).toEqual({ kind: "entry", entry: playable });
      expect(land("up", top, row)).toEqual({ kind: "entry", entry: playable });
    });

    it("leaves Down to the engine when the first entry is playable", () => {
      expect(land("down", "home-hero", [playable, unplayable("b")])).toBeNull();
    });

    it("leaves Up to the engine when a card lines up above, or every entry is playable", () => {
      const row = [unplayable("a"), playable];
      expect(land("up", top, row, true)).toBeNull();
      expect(land("up", top, [playable, continueEntry()])).toBeNull();
    });

    it("leaves the arrows alone with no Continue watching row", () => {
      expect(land("down", "home-hero", [])).toBeNull();
    });

    it("lines a span up with a card under its middle", () => {
      const cards = [{ x: 200, w: 100 }, { x: 320, w: 100 }];
      expect(linedUpAbove({ x: 150, w: 100 }, cards)).toBe(true);
      expect(linedUpAbove({ x: 20, w: 100 }, cards)).toBe(false);
      expect(linedUpAbove({ x: 20, w: 100 }, [])).toBe(false);
    });
  });

  it("shows the last entry when none is playable, and nothing for an empty row", () => {
    const last = unplayable("b");
    expect(continueRowHeroTarget([unplayable("a"), last])).toEqual({
      kind: "continue",
      entry: last,
    });
    expect(continueRowHeroTarget([])).toBeNull();
  });
});

describe("Continue watching captions and empty states (ADR-0044 §2)", () => {
  it("formats episode + remaining time, Up next, and both unplayable reasons", () => {
    expect(wideCardNote(continueEntry({ position: 2400, duration: 3360 }))).toBe(
      "S2 E4 · 16 min left",
    );
    expect(
      wideCardNote(
        continueEntry({
          video: { id: "tt9", name: null, season: null, episode: null, thumbnail: null, airDate: null },
          position: 100,
          duration: 6760,
        }),
      ),
    ).toBe("1 h 51 min left");
    expect(
      wideCardNote(
        continueEntry({
          video: { id: "tt5:1:5", name: null, season: 1, episode: 5, thumbnail: null, airDate: null },
          position: null,
          duration: null,
          upNext: true,
        }),
      ),
    ).toBe("S1 E5 · Up next");
    expect(
      wideCardNote(
        continueEntry({
          unplayable: { reason: "addon_disabled", addon: "cinemeta" },
        }),
      ),
    ).toBe("S2 E4 · Unplayable · Addon disabled");
    expect(
      wideCardNote(
        continueEntry({
          video: { id: "tt9", name: null, season: null, episode: null, thumbnail: null, airDate: null },
          unplayable: { reason: "addon_removed", addon: "cinemeta" },
        }),
      ),
    ).toBe("Unplayable · Addon removed");
  });

  it("names why Home has no rows and offers Addons as the one way out", () => {
    expect(marqueeHomeEmptyState(null, 0)).toBeNull();
    expect(marqueeHomeEmptyState(SNAPSHOT, 1)).toBeNull();
    expect(marqueeHomeEmptyState(SNAPSHOT, 0)).toEqual({
      title: "No Addons configured",
      body: "Add an Addon to browse Catalogs on Home.",
      action: "addons",
    });
    expect(
      marqueeHomeEmptyState(
        {
          ...SNAPSHOT,
          addons: [
            {
              id: "cinemeta",
              name: "Cinemeta",
              version: "1.0.0",
              resources: [],
              types: [],
              catalogs: [],
              idPrefixes: [],
              behaviorHints: { configurable: false, configurationRequired: false },
              enabled: false,
            },
          ],
        },
        0,
      ),
    ).toEqual({
      title: "No Catalogs available",
      body: "Enable an Addon with a Catalog, or add one in Addons.",
      action: "addons",
    });
  });
});
