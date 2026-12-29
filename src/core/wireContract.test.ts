/**
 * The client's types against the JSON the Host writes
 * (`crates/host-core/src/wire_fixtures.rs`, `docs/agents/testing.md`).
 *
 * Each file has a twin here, typed: `tsc` holds the twin to the client's types,
 * and the run holds it to the Host's bytes.
 */
import { describe, expect, test } from "vitest";

import { answeredLibrary, answeredPreview, revisedTitleOf, streamsSoFarOf, withoutToken } from "./answers";
import { asActionError, HOST_ERROR_KINDS } from "./errors";
import type { ActionError, Control } from "./errors";
import answersJson from "./testing/wire/answers.json";
import refusalsJson from "./testing/wire/refusals.json";
import responseJson from "./testing/wire/response.json";
import fullJson from "./testing/wire/snapshot-full.json";
import minimalJson from "./testing/wire/snapshot-minimal.json";
import variantsJson from "./testing/wire/variants.json";
import type {
  AddonNoticeReason,
  AddonStreams,
  Aspect,
  AutoplaySnapshot,
  Crop,
  MetaPreview,
  Picture,
  Playback,
  PlaybackState,
  RatingSource,
  Response,
  SecretBackend,
  Snapshot,
  StreamsSoFar,
  Title,
  TitleKey,
  TitleStub,
  TorrentPhase,
  TrackKind,
  UpNextPlayback,
  PlayerControl,
  Video,
} from "./wire";

/** Every optional field made required, so a full twin cannot leave one out. */
type Complete<T> = T extends object ? { [K in keyof T]-?: Complete<Exclude<T[K], undefined>> } : T;

type Answer = NonNullable<Response["answer"]>;

const ADDON = "org.example.addon";
const VIDEO_REF = { type: "series", id: "tt0903747:1:1" };
const DEVICE = {
  id: "device-1",
  name: "Phone",
  pairedAt: 1_700_000_000_000,
  lastConnectedAt: 1_700_000_100_000,
};
const AUTOPLAY_NEXT = {
  title: { type: "series", id: "tt0903747" },
  video: VIDEO_REF,
  episode: { season: 1, episode: 2 },
  name: "Second",
  still: "https://example.com/still.jpg",
};

const VIDEO: Complete<Video> = {
  id: "tt0903747:1:1",
  name: "First",
  season: 1,
  episode: 1,
  thumbnail: "https://example.com/still.jpg",
  airDate: "2008-01-20",
  description: "It begins.",
};

const TITLE_STUB: Complete<TitleStub> = {
  addon: ADDON,
  id: "tt0903747",
  type: "series",
  name: "A Series",
  poster: "https://example.com/poster.jpg",
  background: "https://example.com/background.jpg",
  logo: "https://example.com/logo.png",
};

const TITLE: Complete<Title> = {
  addon: ADDON,
  id: "tt0903747",
  key: { kind: "tmdb", id: 1396 },
  type: "series",
  name: "A Series",
  poster: "https://example.com/poster.jpg",
  background: "https://example.com/background.jpg",
  logo: "https://example.com/logo.png",
  description: "A story.",
  releaseInfo: "2008",
  runtime: "47 min",
  imdbRating: "9.0",
  genres: ["Drama"],
  videos: [VIDEO],
  ratings: [{ source: "letterboxd", value: 4.2, scale: 5 }],
  certification: "12",
  tagline: "A line.",
  cast: [
    { name: "An Actor", character: "A Part", photo: "https://example.com/face.jpg", tmdbId: 1 },
  ],
  directors: [
    { name: "A Director", character: null, photo: "https://example.com/face.jpg", tmdbId: 2 },
  ],
  writers: [
    { name: "A Writer", character: null, photo: "https://example.com/face.jpg", tmdbId: 3 },
  ],
};

const META: Complete<MetaPreview> = {
  id: "tt0133093",
  type: "movie",
  name: "A Film",
  poster: "https://example.com/poster.jpg",
  posterShape: "poster",
  background: "https://example.com/background.jpg",
  logo: "https://example.com/logo.png",
  releaseInfo: "1999",
  imdbRating: "8.7",
  genres: ["Action"],
  description: "A story.",
};

const SPARSE_META: MetaPreview = {
  id: "tmdb:1",
  type: "movie",
  name: "Another Film",
  poster: null,
  posterShape: null,
  background: null,
  releaseInfo: null,
  imdbRating: null,
  genres: [],
  description: null,
};

const ADDON_STREAMS: AddonStreams = {
  addon: ADDON,
  streams: [
    {
      name: "1080p",
      description: "a release",
      playback: {
        kind: "torrent",
        infoHash: "0123456789abcdef0123456789abcdef01234567",
        fileIdx: 1,
        sources: ["tracker:udp://example.com:1337"],
      },
      filename: "episode.mkv",
      bingeGroup: "example-1080p",
      videoSize: 1_500_000_000,
    },
    {
      name: null,
      description: null,
      playback: { kind: "direct", url: "https://example.com/film.mkv" },
      filename: null,
      bingeGroup: null,
    },
  ],
  failure: { kind: "stream", detail: "one item was not a Stream" },
};

const FULL: Complete<Snapshot> = {
  revision: 42,
  playback: {
    state: "playing",
    picture: "in_window",
    failure: "the Stream stopped answering",
    nowPlaying: {
      video: VIDEO_REF,
      addon: ADDON,
      name: "1080p",
      description: "a release",
      filename: "episode.mkv",
      bingeGroup: "example-1080p",
    },
    episode: { season: 1, episode: 1 },
    position: 61.5,
    duration: 2700,
    buffered: { start: 60, end: 360 },
    stalled: true,
    torrent: { phase: "fetching", peers: 12, rate: 1_500_000 },
    tracks: [
      {
        id: 1,
        kind: "audio",
        language: "en",
        title: "Surround",
        codec: "aac",
        embedded: true,
        selected: true,
        default: true,
        forced: false,
        hearingImpaired: false,
      },
    ],
    chapters: [{ index: 0, title: "Opening", time: 0 }],
    chapter: 0,
    speed: 1.25,
    volume: 80,
    muted: false,
    subtitleDelay: -0.5,
    crop: { width: 1920, height: 800, x: 0, y: 140 },
    aspect: { kind: "ratio", value: 2.35 },
    resolution: { width: 1920, height: 1080 },
    statistics: { bitrate: 8_000_000, droppedFrames: 3, hardwareDecode: "vaapi" },
    lacks: ["autocrop", "seek_preview"],
    autoplay: { next: AUTOPLAY_NEXT, phase: "countdown", remaining: 7.5, duration: 10 },
  },
  preferences: {
    subtitleLanguages: ["pt-BR"],
    audioLanguages: ["en"],
    subtitleColor: "#FFFF00",
    subtitleScale: 1.5,
    streamBuffer: { seconds: 300, megabytes: 512 },
    torrentCache: { megabytes: 2000 },
    upNextPlayback: "picker",
    autoplay: true,
    armEnabled: true,
    showAddonText: true,
    showCast: true,
    showMoreLikeThis: true,
    ceilings: { streamBufferMegabytes: 128, torrentCacheMegabytes: 512 },
  },
  mode: { offered: ["full", "receiver"], chosen: "receiver" },
  addons: [
    {
      id: ADDON,
      name: "Example",
      version: "1.0.0",
      resources: [{ name: "stream", types: ["movie"], idPrefixes: ["tt"] }],
      types: ["movie"],
      catalogs: [
        {
          type: "movie",
          id: "top",
          name: "Popular",
          extra: [{ name: "genre", isRequired: true, options: ["Drama"] }],
        },
      ],
      idPrefixes: ["tt"],
      behaviorHints: { configurable: true, configurationRequired: false },
      logo: "https://example.com/logo.png",
      enabled: true,
    },
  ],
  featuredCatalog: { addon: ADDON, catalog: { type: "movie", id: "top" } },
  metadataSource: { chosen: ADDON, inEffect: ADDON, choices: [ADDON] },
  addonSync: {
    on: true,
    choiceOwed: true,
    running: true,
    failure: "Stremio could not be reached.",
    lastSynced: 1_700_000_000_000,
    notices: [{ id: ADDON, name: "Example", reason: "not_fetched" }],
  },
  protection: { backend: "keyring", tmdbHeld: true, stremioHeld: true },
  continueWatching: [
    {
      video: VIDEO,
      title: TITLE_STUB,
      position: 61.5,
      duration: 2700,
      watched: false,
      upNext: true,
      aliases: ["kitsu:1"],
    },
  ],
  watchProgress: [
    {
      video: VIDEO,
      title: TITLE_STUB,
      position: 61.5,
      duration: 2700,
      watched: false,
      aliases: ["kitsu:1"],
    },
  ],
  devices: [DEVICE],
  pairingCode: "4K7Q2M",
  address: "192.0.2.1:8090",
  otherAddresses: ["198.51.100.1:8090"],
  namedAddress: "host.local:8090",
  firewallCommand: "sudo ufw allow 8090/tcp",
  onWindows: true,
  hostVersion: "0.1.0",
  libraryRevision: 2,
  accountRevision: 1_700_000_000_000,
  profiles: [
    {
      id: "0123456789abcdef01234567",
      name: "Ada",
      hasPin: true,
      canManageAddons: false,
      picture: "https://example.com/avatar.png",
    },
  ],
  openProfile: "0123456789abcdef01234567",
  signInAgainToSwitch: true,
};

const MINIMAL: Snapshot = {
  revision: 0,
  profiles: [],
  openProfile: null,
  signInAgainToSwitch: false,
  playback: {
    state: "idle",
    picture: "nowhere",
    failure: null,
    nowPlaying: null,
    episode: null,
    position: null,
    duration: null,
    buffered: null,
    stalled: false,
    torrent: null,
    tracks: [],
    chapters: [],
    chapter: null,
    speed: null,
    volume: null,
    muted: null,
    subtitleDelay: null,
    crop: null,
    aspect: null,
    resolution: null,
    statistics: null,
    autoplay: null,
  },
  preferences: {
    subtitleLanguages: [],
    audioLanguages: [],
    subtitleColor: "#FFFFFF",
    subtitleScale: 1,
    streamBuffer: { seconds: 300, megabytes: 512 },
    torrentCache: { megabytes: 2000 },
    upNextPlayback: "direct",
    autoplay: false,
    armEnabled: false,
    showAddonText: false,
    showCast: false,
    showMoreLikeThis: false,
  },
  mode: null,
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
  protection: { backend: "file", tmdbHeld: false, stremioHeld: false },
  continueWatching: [],
  watchProgress: [],
  devices: [],
  pairingCode: "4K7Q2M",
  address: null,
};

const RESPONSE: Response = {
  snapshots: [MINIMAL],
  answer: { title: TITLE },
};

/** The answers a client holds: `paired` without the token the wire carries. */
const ANSWERS: (Answer | { streams_so_far: StreamsSoFar })[] = [
  {
    catalogs: [
      {
        addon: ADDON,
        type: "movie",
        id: "top",
        name: "Popular",
        sent: 2,
        metas: [META, SPARSE_META],
        failure: { kind: "fetch", detail: "timed out" },
      },
    ],
  },
  { discover: [{ type: "movie", sent: 1, metas: [META], failure: null }] },
  { search: { type: "series", sent: 0, metas: [], failure: { kind: "no_tmdb_credential" } } },
  { title: TITLE },
  { revision: TITLE },
  { streams: [ADDON_STREAMS] },
  // Told only as a revision, so it is no member of `Response["answer"]`.
  { streams_so_far: { video: VIDEO_REF, groups: [ADDON_STREAMS], waiting: [ADDON] } },
  { preview: { at: 12.5, image: "data:image/jpeg;base64,AAAA" } },
  {
    library: {
      entries: [
        {
          id: "tt0903747",
          name: "A Series",
          type: "series",
          poster: "https://example.com/poster.jpg",
          posterShape: "poster",
          mtime: 1_700_000_000_000,
          videoId: "tt0903747:1:1",
          position: 61.5,
          duration: 2700,
          continueWatching: true,
          aliases: ["tmdb:1396"],
        },
      ],
      failure: { kind: "library", detail: "the session expired" },
    },
  },
  {
    stremio_account: {
      name: null,
      email: "someone@example.org",
      avatar: "https://example.com/avatar.png",
      additionalProfile: true,
    },
  },
  { stremio_code: { code: "AB12", link: "https://link.example.com/AB12", waitSeconds: 300 } },
  {
    addon_sync_preview: {
      comingIn: [{ id: ADDON, name: "Example" }],
      goingOut: [{ id: ADDON, name: "Example" }],
      onlyHere: [{ id: ADDON, name: "Example" }],
    },
  },
  { paired: { device: DEVICE } },
];

const text = "text";

const REFUSALS: ActionError[] = [
  { kind: "malformed", detail: text },
  { kind: "unsupported_version", got: 1, supported: 2 },
  { kind: "invalid_language", language: text },
  { kind: "duplicate_language", language: text },
  { kind: "too_many_languages", count: 4, max: 3 },
  { kind: "invalid_subtitle_color", color: text },
  { kind: "invalid_subtitle_scale", scale: text },
  { kind: "invalid_stream_buffer", detail: text },
  { kind: "invalid_torrent_cache", detail: text },
  { kind: "invalid_mode", detail: text },
  { kind: "invalid_manifest_url", url: text },
  { kind: "invalid_addon_id", id: text },
  { kind: "invalid_tmdb_key", detail: text },
  { kind: "invalid_catalog_ref", which: "type", value: text },
  { kind: "invalid_title_ref", which: "type", value: text },
  { kind: "invalid_video_ref", which: "type", value: text },
  { kind: "invalid_seek_target", seconds: text },
  { kind: "invalid_preview_at", seconds: text },
  { kind: "invalid_speed", rate: text },
  { kind: "invalid_volume", level: text },
  { kind: "invalid_subtitle_delay", seconds: text },
  { kind: "invalid_aspect", value: text },
  { kind: "invalid_crop", crop: text },
  { kind: "manifest", detail: text },
  { kind: "fetch", detail: text },
  { kind: "unknown_addon", id: text },
  { kind: "addon_disabled", id: text },
  { kind: "not_a_metadata_source", id: text },
  { kind: "unknown_catalog", addon: ADDON, catalog: { type: "movie", id: "top" } },
  { kind: "unknown_title", addon: ADDON, title: { type: "series", id: "tt0903747" } },
  { kind: "not_discovered_title", detail: text },
  { kind: "invalid_discover", detail: text },
  { kind: "invalid_search", detail: text },
  { kind: "no_tmdb_credential" },
  { kind: "tmdb_key_refused" },
  { kind: "tmdb", detail: text },
  { kind: "unknown_track", control: "audio_track", id: 7 },
  { kind: "unknown_chapter", index: 7 },
  { kind: "invalid_position", id: text, position: 7, count: 2 },
  { kind: "no_next_episode", detail: text },
  { kind: "no_previous_episode", detail: text },
  { kind: "no_up_next", detail: text },
  { kind: "not_on_continue_watching", detail: text },
  { kind: "no_up_next_stream", detail: text },
  { kind: "no_progress", video: VIDEO_REF },
  { kind: "extra", detail: text },
  { kind: "query", detail: text },
  { kind: "catalog", detail: text },
  { kind: "meta", detail: text },
  { kind: "stream", detail: text },
  { kind: "subtitles", detail: text },
  { kind: "unplayable", detail: text },
  { kind: "nothing_playing", control: "pause" },
  { kind: "missing_control", control: "autocrop" },
  { kind: "playback", detail: text },
  { kind: "store", detail: text },
  { kind: "secret", detail: text },
  { kind: "invalid_stremio_login", detail: text },
  { kind: "sync_unavailable" },
  { kind: "sign_out_while_playing" },
  { kind: "addons_not_allowed" },
  { kind: "no_profile_open" },
  { kind: "unknown_profile" },
  { kind: "pin_needed" },
  { kind: "pin_not_accepted" },
  { kind: "profile_not_entered" },
  { kind: "profile_needs_internet" },
  { kind: "sign_in_again_to_switch" },
  { kind: "switch_while_playing" },
  { kind: "profile_check_running" },
  { kind: "profile_changed" },
  { kind: "sync", detail: text },
  { kind: "library", detail: text },
  { kind: "unsaveable_title", title: { type: text, id: text } },
  { kind: "invalid_pairing_code", code: text },
  { kind: "invalid_device_id", id: text },
  { kind: "invalid_device_name", name: text },
  { kind: "pairing" },
  { kind: "unknown_device", id: text },
  { kind: "unpaired" },
  { kind: "already_paired" },
  { kind: "too_many_questions", limit: 8 },
];

/** A record of a string union: `tsc` refuses a missing member and an extra one. */
const names = <T extends string>(members: Record<T, true>) => Object.keys(members).sort();

const PLAYBACKS: Playback[] = [
  { kind: "direct", url: "https://example.com/film.mkv" },
  {
    kind: "torrent",
    infoHash: "0123456789abcdef0123456789abcdef01234567",
    fileIdx: null,
    sources: [],
  },
  { kind: "unsupported", location: "ytId" },
];
const TITLE_KEYS: TitleKey[] = [
  { kind: "tmdb", id: 1396 },
  { kind: "addon", addon: ADDON, id: "tt0903747" },
];
const AUTOPLAYS: AutoplaySnapshot[] = [
  { next: AUTOPLAY_NEXT, phase: "countdown", remaining: 7.5, duration: 10 },
  { next: AUTOPLAY_NEXT, phase: "unattended_limit" },
  { next: AUTOPLAY_NEXT, phase: "no_stream", detail: "no candidate" },
];
const CROPS: Crop[] = [
  { kind: "off" },
  { kind: "rectangle", width: 1920, height: 800, x: 0, y: 140 },
];
const ASPECTS: Aspect[] = [{ kind: "source" }, { kind: "ratio", value: 2.35 }];

describe("what the Host writes is what the client's types say", () => {
  test("a Snapshot with every field", () => {
    expect(fullJson).toStrictEqual(FULL);
  });

  test("a Snapshot with every optional field absent", () => {
    expect(minimalJson).toStrictEqual(MINIMAL);
  });

  test("a Response", () => {
    expect(responseJson).toStrictEqual(RESPONSE);
  });

  test("every Answer, the Device token aside", () => {
    const held = answersJson.map((answer) =>
      // The files are what the Host wrote; only the twin above is typed.
      withoutToken({ snapshots: [], answer: answer as Answer }),
    );
    expect(held.map((response) => response.answer)).toStrictEqual(ANSWERS);
  });

  test("the Answers the client reads by shape are read", () => {
    const by = (key: string) => {
      const answer = answersJson.find((one) => key in one);
      return { snapshots: [], answer: answer as Answer };
    };
    expect(revisedTitleOf(by("revision").answer)).toStrictEqual(TITLE);
    expect(streamsSoFarOf(by("streams_so_far").answer)?.waiting).toStrictEqual([ADDON]);
    expect(answeredPreview(by("preview"))?.at).toBe(12.5);
    expect(answeredLibrary(by("library"))?.entries).toHaveLength(1);
  });

  test("every refusal, and no kind the client does not know", () => {
    expect(refusalsJson).toStrictEqual(REFUSALS);
    expect(refusalsJson.map((refusal) => refusal.kind).sort()).toStrictEqual(
      [...HOST_ERROR_KINDS].sort(),
    );
    for (const refusal of refusalsJson) {
      expect(asActionError(refusal)).toBe(refusal);
    }
  });

  test("every variant of the enums", () => {
    expect({
      ...variantsJson,
      playbackState: [...variantsJson.playbackState].sort(),
      picture: [...variantsJson.picture].sort(),
      trackKind: [...variantsJson.trackKind].sort(),
      torrentPhase: [...variantsJson.torrentPhase].sort(),
      secretBackend: [...variantsJson.secretBackend].sort(),
      upNextPlayback: [...variantsJson.upNextPlayback].sort(),
      control: [...variantsJson.control].sort(),
      playerControl: [...variantsJson.playerControl].sort(),
      ratingSource: [...variantsJson.ratingSource].sort(),
      noticeReason: [...variantsJson.noticeReason].sort(),
    }).toStrictEqual({
      noticeReason: names<AddonNoticeReason>({
        this_machine_only: true,
        not_sent: true,
        unusable_address: true,
        no_usable_id: true,
        repeated_id: true,
        protected: true,
        read_only: true,
        not_fetched: true,
      }),
      playbackState: names<PlaybackState>({
        idle: true,
        opening: true,
        playing: true,
        paused: true,
        ended: true,
      }),
      ratingSource: names<RatingSource>({
        imdb: true,
        tomatoes: true,
        tomatoesAudience: true,
        metacritic: true,
        letterboxd: true,
        rogerebert: true,
        trakt: true,
        tmdb: true,
        mal: true,
      }),
      picture: names<Picture>({ in_window: true, own_window: true, nowhere: true }),
      trackKind: names<TrackKind>({ audio: true, subtitle: true }),
      torrentPhase: names<TorrentPhase>({ finding: true, fetching: true }),
      secretBackend: names<SecretBackend>({ keyring: true, file: true }),
      upNextPlayback: names<UpNextPlayback>({ direct: true, picker: true }),
      playerControl: names<PlayerControl>({
        crop: true,
        autocrop: true,
        aspect: true,
        subtitle_delay: true,
        speed: true,
        volume: true,
        chapters: true,
        seek_preview: true,
      }),
      control: names<Control>({
        pause: true,
        seek: true,
        stop: true,
        audio_track: true,
        subtitle_track: true,
        subtitle_delay: true,
        speed: true,
        volume: true,
        mute: true,
        chapter: true,
        crop: true,
        autocrop: true,
        aspect: true,
        next_episode: true,
        previous_episode: true,
        switch_stream: true,
      }),
      playback: PLAYBACKS,
      titleKey: TITLE_KEYS,
      autoplay: AUTOPLAYS,
      crop: CROPS,
      aspect: ASPECTS,
    });
  });
});
