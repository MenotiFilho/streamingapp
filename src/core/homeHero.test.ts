import { describe, expect, it } from "vitest";

import type { Row } from "./browse";
import {
  HOME_RAIL_ITEMS,
  MARQUEE_HERO_SLIDES,
  formatNavClock,
  heroDisplayFor,
  heroPadStep,
  heroSlides,
  synopsisOf,
  heroMode,
  heroModeForFocus,
  heroRotatesInMode,
  continueRowHeroTarget,
  homeRowRegionId,
  topHomeRowId,
  heroTransitionOnFocus,
  heroWatchIntent,
  homeUsesPageLayout,
  marqueeHeroSlides,
  marqueeHomeEmptyState,
  railOpensOn,
  railDismissalStands,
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
    ...overrides,
  };
}

const SNAPSHOT: Snapshot = {
  revision: 1,
  profiles: [],
  openProfile: null,
  signInAgainToSwitch: false,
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
    armEnabled: true,
    showAddonText: false,
    showCast: true,
    showMoreLikeThis: true,
  },
  addons: [],
  featuredCatalog: null,
  metadataSource: { chosen: null, inEffect: null, choices: [] },
  addonSync: {
    on: false,
    choiceOwed: false,
    running: false,
    failure: null,
    lastSynced: null,
    notices: [],
  },
  protection: { backend: "file", tmdbHeld: true, stremioHeld: false },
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
      slide: { kind: "catalog", addon: "cinemeta", meta: meta() },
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
      slide: null,
      target: { kind: "catalog", addon: "cinemeta", meta: portraitOnly },
      continueWatching: [],
      rows: [],
    });

    expect(display?.backdrop).toBeNull();
    expect(display?.poster).toBeNull();
  });

  it("resumes on Watch now when the Title has Continue watching progress, else opens Title", () => {
    const featuredMovie = meta({ id: "tt3582092", type: "series" });
    expect(heroWatchIntent(featuredMovie, "cinemeta", [continueEntry()])).toEqual({
      kind: "resume",
      action: { type: "resume", video: { type: "series", id: "tt3582092:2:4" } },
    });

    const notStarted = continueEntry({ position: null });
    expect(heroWatchIntent(featuredMovie, "cinemeta", [notStarted])).toEqual({
      kind: "open_title",
      addon: "cinemeta",
      preview: featuredMovie,
    });
  });

  it("matches a Catalog card by alias when Continue watching is stored under tmdb:<id>", () => {
    const featured = meta({ id: "tt0903747", type: "series" });
    const tmdbEntry = continueEntry({
      title: {
        addon: null,
        id: "tmdb:1396",
        type: "series",
        name: "Breaking Bad",
        poster: null,
      },
      video: {
        id: "tmdb:1396:1:2",
        name: null,
        season: 1,
        episode: 2,
        thumbnail: null,
        airDate: null,
      },
      aliases: ["tt0903747"],
    });
    expect(heroWatchIntent(featured, "cinemeta", [tmdbEntry])).toEqual({
      kind: "resume",
      action: { type: "resume", video: { type: "series", id: "tmdb:1396:1:2" } },
    });
  });
});

describe("what the window's hero turns through (#512)", () => {
  const started = (id: string, overrides: Partial<ContinueEntry> = {}): ContinueEntry => {
    const base = continueEntry(overrides);
    return { ...base, title: { ...base.title, id, ...overrides.title } };
  };
  const featured = (...ids: string[]): Row => ({
    addon: "cinemeta",
    type: "series",
    id: "top",
    name: "Popular",
    metas: ids.map((id) => meta({ id, type: "series" })),
    offset: ids.length,
    failure: null,
    done: false,
  });
  const ids = (slides: ReturnType<typeof heroSlides>) =>
    slides.map((slide) => (slide.kind === "continue" ? slide.entry.title.id : slide.meta.id));

  it("opens on Continue watching while the Featured catalog is still being asked", () => {
    const slides = heroSlides({ continueWatching: [started("a"), started("b")], featured: null });
    expect(ids(slides)).toEqual(["a", "b"]);
  });

  it("goes on to the Featured catalog, and shows no Title twice", () => {
    const slides = heroSlides({
      continueWatching: ["a", "b", "c", "d"].map((id) => started(id)),
      featured: featured("f1", "b", "f2", "f3", "f4", "f5", "f6"),
    });
    expect(ids(slides)).toEqual(["a", "b", "c", "f1", "f2", "f3", "f4"]);
  });

  it("leaves out an entry with no backdrop, and one already finished", () => {
    const bare = started("bare");
    const slides = heroSlides({
      continueWatching: [
        { ...bare, title: { ...bare.title, background: null } },
        started("done", { watched: true }),
        started("next", { watched: false, upNext: true, position: null }),
      ],
      featured: null,
    });
    expect(ids(slides)).toEqual(["next"]);
  });

  it("says where a Continue watching slide was left, before its facts are known", () => {
    const entry = started("a");
    const display = heroDisplayFor({
      mode: "rotating",
      slide: { kind: "continue", entry },
      target: null,
      continueWatching: [entry],
      rows: [],
    });
    expect(display).toMatchObject({
      mode: "rotating",
      name: "The Last of Us",
      backdrop: "https://images.test/tlou-bg.jpg",
      meta: { runtime: wideCardNote(entry) },
    });
  });
});

describe("the D-pad on the hero's two actions (#512)", () => {
  const step = (control: "watch" | "details", intent: "left" | "right" | "up", index: number) =>
    heroPadStep({ control, intent, index, count: 3 });

  it("turns back from Watch now and on from Details", () => {
    expect(step("watch", "left", 2)).toBe(1);
    expect(step("details", "right", 0)).toBe(1);
  });

  it("leaves the first title's Left to the rail, and stops on the last", () => {
    expect(step("watch", "left", 0)).toBeNull();
    expect(step("details", "right", 2)).toBeNull();
  });

  it("leaves the moves between the two actions, and Up, alone", () => {
    expect(step("watch", "right", 1)).toBeNull();
    expect(step("details", "left", 1)).toBeNull();
    expect(step("watch", "up", 1)).toBeNull();
  });
});

describe("Home's top row and the Continue watching row's hero (#391)", () => {
  const entry = (id: string) =>
    continueEntry({ video: { ...continueEntry().video, id } });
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

  it("is Continue watching whenever it lists an entry", () => {
    for (const continueWatching of [[continueEntry()], [entry("a"), entry("b")]]) {
      expect(topHomeRowId({ continueWatching, rows })).toBe("home-continue");
    }
  });

  it("is otherwise the first Catalog row with cards, or none", () => {
    expect(topHomeRowId({ continueWatching: [], rows })).toBe(homeRowRegionId("cinemeta/movie/top"));
    expect(topHomeRowId({ continueWatching: [], rows: [row("silent", [])] })).toBeNull();
  });

  it("shows the row's last entry behind its See all, and nothing for an empty row", () => {
    const last = entry("b");
    expect(continueRowHeroTarget([entry("a"), last])).toEqual({
      kind: "continue",
      entry: last,
    });
    expect(continueRowHeroTarget([])).toBeNull();
  });
});

describe("Continue watching captions and empty states (ADR-0044 §2)", () => {
  it("formats episode + remaining time and Up next", () => {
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

describe("the rail a click closed (#447)", () => {
  it("stays closed while the pointer rests on its strip, and no longer once it left", () => {
    expect(railDismissalStands({ x: 60, strip: 120 })).toBe(true);
    expect(railDismissalStands({ x: 120, strip: 120 })).toBe(false);
    expect(railDismissalStands({ x: null, strip: 120 })).toBe(false);
  });
});

describe("the hero's synopsis (#445)", () => {
  it.each(["#11", "# 11", "#11.", "No. 11", "no 3", "11", "  #11  ", "", "   ", null])(
    "takes %j for no synopsis",
    (description) => {
      expect(synopsisOf(description)).toBeNull();
    },
  );

  it.each([
    "#1 on the charts, a singer disappears.",
    "11 years later, the war is over.",
    "No. 7 is the house nobody enters.",
    "1984: a clerk starts a diary.",
  ])("keeps the sentence %j", (description) => {
    expect(synopsisOf(description)).toBe(description);
  });

  const rank = meta({ id: "tt1", description: "#11" });
  const shown = (description: string, found: ReadonlyMap<string, string>) =>
    heroDisplayFor({
      mode: "rotating",
      slide: { kind: "catalog", addon: "cinemeta", meta: { ...rank, description } },
      target: null,
      continueWatching: [],
      rows: [],
      found,
    })?.synopsis;

  it("draws none for a rank the Host has said nothing better about", () => {
    expect(shown("#11", new Map())).toBeNull();
  });

  it("draws what the Host said of this Title, and nothing it said of another", () => {
    expect(shown("#11", new Map([["movie:tt1", "Its own."]]))).toBe("Its own.");
    expect(shown("#11", new Map([["movie:tt2", "Another's."]]))).toBeNull();
  });
});

describe("the rotating hero's logo", () => {
  const held = continueEntry();
  const shown = (own: string | null) =>
    heroDisplayFor({
      mode: "rotating",
      slide: {
        kind: "catalog",
        addon: "cinemeta",
        meta: meta({ id: "tt3582092", type: "series", logo: own }),
      },
      target: null,
      continueWatching: [held],
      rows: [],
    })?.logo;

  it("is the preview's own, else the one Continue watching holds", () => {
    expect(shown("https://images.test/own.png")).toBe("https://images.test/own.png");
    expect(shown(null)).toBe(held.title.logo);
  });
});
