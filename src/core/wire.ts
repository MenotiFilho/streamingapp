import type { ActionError } from "./errors";

/**
 * The version of the Action wire form this client speaks.
 * Mirrors `ACTION_VERSION` in `host-core`.
 */
export const ACTION_VERSION = 2;

/**
 * The event the Host publishes Snapshots on. Mirrors `SNAPSHOT_EVENT` in
 * `src-tauri/src/ipc.rs`.
 *
 * The #190 resolution put it on the Tauri adapter; it stays here because the
 * rehearsal's preview Host publishes on the same name, and moving it would make
 * `previewHost` import the Tauri adapter it must know nothing about (#200).
 */
export const SNAPSHOT_EVENT = "host://snapshot";

/**
 * What Play does for a Title's Up next (#276): play it directly from the
 * release the Video before it came from, or open the Streams picker so the
 * owner chooses. A preference of the Host's, published in every Snapshot.
 */
export type UpNextPlayback = "direct" | "picker";

/**
 * The event the Host delivers a revised Answer on: a stale Title's background
 * refresh landed and differs (ADR-0038 §2). Mirrors `REVISION_EVENT` in
 * `src-tauri/src/ipc.rs`. It goes to the window that asked, and is never a
 * Snapshot: the window swaps it in only while that Title is open.
 */
export const REVISION_EVENT = "host://revision";

/** The Host's state as it travels outward. Mirrors `Snapshot` in `host-core`. */
export type Mode = "full" | "receiver";

export type Profile = {
  id: string;
  name: string;
  hasPin: boolean;
  canManageAddons: boolean;
  /** Where each client loads the picture from; absent, initials are drawn. */
  picture?: string | null;
};

export type Snapshot = {
  revision: number;
  /**
   * The Stremio account's profiles, by name, where there is a choice to draw
   * (ADR-0063).
   */
  profiles: Profile[];
  /**
   * The profile whose data this is; `null` on the local place, and while
   * nobody is chosen. With two or more `profiles` and no `openProfile`, the
   * rest of the Snapshot is empty and personal Actions are refused.
   */
  openProfile: string | null;
  /** The Host holds no key that lets it change profile. */
  signInAgainToSwitch: boolean;
  playback: PlaybackSnapshot;
  /**
   * The Host's preferences: the Subtitle languages and Audio languages it
   * chooses Tracks by, and the appearance it draws subtitles in. The appearance is always a value — white and 1.0 are
   * answers rather than absences — so a client never invents one (#126,
   * ADR-0024).
   */
  preferences: {
    /**
     * The Subtitle languages, first the most wanted: up to three language
     * tags, and empty when the Host follows the file (ADR-0041).
     */
    subtitleLanguages: string[];
    /** The Audio languages: the same, for the soundtrack. */
    audioLanguages: string[];
    /** `#RRGGBB`, uppercase, as the Host normalized it. */
    subtitleColor: string;
    /** A finite multiplier from 0.25 to 3.0. */
    subtitleScale: number;
    /**
     * How much of a Stream the Player keeps read ahead: the look-ahead it aims
     * for, and the memory that look-ahead may take. Always a pair — a Host that
     * has never been told keeps five minutes up to half a gigabyte (#135,
     * ADR-0026).
     */
    streamBuffer: { seconds: number; megabytes: number };
    /**
     * The most disk a playing torrent may take, in decimal megabytes (ADR-0042
     * §3). Always a value — a Host that has never been told keeps 2000 (2 GB) —
     * and judged on its own, never against the Stream buffer.
     */
    torrentCache: { megabytes: number };
    /**
     * What Play does for a Title's Up next: play it directly from the release
     * of the Video before it, or open the Streams picker so the owner picks
     * (#276). Always a value — direct is the default — and it governs only Up
     * next, never Resume.
     */
    upNextPlayback: UpNextPlayback;
    /**
     * Whether the Host advances on its own to a Title's Up next after a short
     * countdown when an episode's Stream ends, or waits until someone asks
     * (#302, #314). Always a value — on (`true`) is the default.
     */
    autoplay: boolean;
    /**
     * Whether anime ids (`kitsu:`, `mal:`, `anilist:`, `anidb:`) may be looked
     * up through ARM when a Title is opened (ADR-0049). Always a value — on
     * (`true`) is the default; links already kept still work when off.
     */
    armEnabled: boolean;
    /** Draw Streams with the Addon's own text, not standard rows (#438). */
    showAddonText: boolean;
    /** Draw the Title page's cast row, and *More like this*. On by default. */
    showCast: boolean;
    showMoreLikeThis: boolean;
    /**
     * The most the Stream buffer and the Torrent cache may be on the Host's
     * device (ADR-0058 §3). Absent on a computer, which has no such ceiling.
     */
    ceilings?: { streamBufferMegabytes: number; torrentCacheMegabytes: number };
  };
  /** The modes of a TV's Host (ADR-0056 §2); `null` on a Host with none. */
  mode?: { offered: Mode[]; chosen: Mode | null } | null;
  addons: AddonManifest[];
  /**
   * The one Catalog the owner has marked as the Host's featured feed, where
   * there is one: what Home's hero is drawn from, its first items in the Addon's
   * own order (#74). A preference of the Host's, not this client's, so every
   * client draws the same hero — and one the Host clears when the Addon that
   * offered it is removed, so it never names an Addon that is gone.
   */
  featuredCatalog: FeaturedCatalog | null;
  /** The Metadata source (ADR-0054): what is chosen, in effect and on offer. */
  metadataSource: MetadataSource;
  protection: Protection;
  /** Keeping the Addons in step with the Stremio account (ADR-0060). */
  addonSync: AddonSync;
  /**
   * Moves when the Host saves a Title to the Library or removes one; absent
   * until the first time. What was drawn of the Library is then asked again.
   */
  libraryRevision?: number;
  /** Moves when the Stremio account is signed in or out of. */
  accountRevision?: number;
  /**
   * Continue watching: one entry per Title the Host has Watch progress in, the
   * Title's card — the Video it played last, or that Video's Up next once it is
   * finished — most recently played first, the row every client draws (#273,
   * #274). An entry whose Addon is gone stays listed, drawn like any other.
   */
  continueWatching: ContinueEntry[];
  /**
   * Watch progress, one entry per Video: where each Video was left. The playback
   * view and the episode lookup read it; the Continue watching row is drawn from
   * `continueWatching` above, not from this list (#273).
   */
  watchProgress: ResumeEntry[];
  /**
   * The devices the Host has paired (#31), in the order they paired. Enough to
   * list a device and to name it when revoking; what a device holds is not here
   * and there is no field it could occupy.
   */
  devices: DeviceSummary[];
  /**
   * The code the Host is showing, which a client that has not paired redeems
   * once. It is not a credential: it is what a credential is minted from, it is
   * single-use, and the Host rotates it the moment a device redeems it.
   */
  pairingCode: string;
  /**
   * Where the Host answers remote clients, as `host:port` — a fact about the
   * machine, like where the picture is drawn, and what this window reads out so a
   * person knows where to point a browser. Null when the Host has no wire server.
   */
  address: string | null;
  /**
   * Where else it answers, on a machine on more than one local network; absent
   * where there is only `address`, which is the first choice.
   */
  otherAddresses?: string[];
  /**
   * The same place by the name the Host announces, as `name.local:port`; absent
   * where it announces none.
   */
  namedAddress?: string;
  /**
   * The command that lets other devices through the Host machine's firewall;
   * absent where none is on, or none the Host knows.
   */
  firewallCommand?: string;
  /** Present where the Host runs on Windows, which a phone cannot know by itself. */
  onWindows?: boolean;
  /** The version of the running app; absent where nothing told the Host. */
  hostVersion?: string;
};

/** Why one Addon has something to say after a sync. Mirrors `NoticeReason`. */
export type AddonNoticeReason =
  | "this_machine_only"
  | "not_sent"
  | "unusable_address"
  | "no_usable_id"
  | "repeated_id"
  | "protected"
  | "read_only"
  | "not_fetched";

/** Something to tell the owner about one Addon, never its address. */
export type AddonNotice = { id: string | null; name: string; reason: AddonNoticeReason };

/** Where keeping in step stands. Mirrors `AddonSyncSnapshot` in `host-core`. */
export type AddonSync = {
  /** The permission to send Addon addresses to the account. */
  on: boolean;
  /** A first sync waits for Join or Use the account's. */
  choiceOwed: boolean;
  running: boolean;
  /** Why the last one did not finish, in the Host's words. */
  failure: string | null;
  /** When one last succeeded in this run, in milliseconds since the epoch. */
  lastSynced: number | null;
  notices: AddonNotice[];
};

/** What a first sync would move, by name. Mirrors `Preview` in `host-core`. */
export type AddonSyncPreview = {
  comingIn: { id: string; name: string }[];
  goingOut: { id: string; name: string }[];
  /** The Host's Addons the account lacks: Use the account's removes them. */
  onlyHere: { id: string; name: string }[];
};

/**
 * A device the Host has paired. Mirrors `DeviceSummary` in `host-core`: the id a
 * revoke names, the name it was paired under, its dates — never the token it
 * holds.
 */
export type DeviceSummary = {
  id: string;
  name: string;
  pairedAt: number;
  /** When the Host last accepted a connection as this Device; null until it has. */
  lastConnectedAt: number | null;
};

/**
 * One Title in the owner's Stremio account Library, as the room draws it.
 * Mirrors `LibraryEntry` in `host-core` (#165, ADR-0029): the account's item
 * carries the name and poster, so a card needs no Addon round-trip.
 */
export type LibraryEntry = {
  id: string;
  name: string;
  type: string;
  poster: string | null;
  posterShape: string | null;
  /** When the item was last modified, in milliseconds since the Unix epoch. */
  mtime: number;
  /** The Video the account last played in this Title, where it has one. */
  videoId: string | null;
  /** How far into that Video, in seconds, past the start. */
  position: number | null;
  /** How long that Video is, in seconds, where the account knows. */
  duration: number | null;
  /** Whether the room draws the Continue mark: `timeOffset > 0`. */
  continueWatching: boolean;
  /** The other ids the Title is known by; absent where there are none. */
  aliases?: string[];
};

/**
 * The answer to `Action::Library`: the account's rows in `_mtime` order, and
 * the failure that tells an empty account from one that could not be read.
 */
export type Library = {
  entries: LibraryEntry[];
  failure: ActionError | null;
};

/**
 * The answer to `Action::StremioAccount` (ADR-0059 §4). Never in a Snapshot,
 * and kept no longer than the screen that asked.
 */
export type StremioAccount = {
  /** The name of the profile signed in; Stremio's account has no other. */
  name: string | null;
  /** Only where there is no name. */
  email: string | null;
  /** An `https` address. */
  avatar: string | null;
  additionalProfile: boolean;
};

/**
 * The Featured catalog: the one Catalog the owner has marked as the Host's
 * featured feed, by the Addon that offers it and the Catalog's own type and id.
 * Mirrors `FeaturedCatalog` in `host-core`; the Addon goes beside the Catalog
 * because a catalog id is only unique within the Addon that declared it.
 */
export type FeaturedCatalog = {
  addon: string;
  catalog: { type: string; id: string };
};

/**
 * Where Titles are read from and Discover is drawn from: `null` is TMDB.
 * Mirrors `MetadataSourceSnapshot` in `host-core`. `chosen` is kept while its
 * Addon is absent or disabled, when `inEffect` is `null`; `choices` are the
 * configured Addons that may be chosen, disabled ones included.
 */
export type MetadataSource = {
  chosen: string | null;
  inEffect: string | null;
  choices: string[];
};

/**
 * What the Player is doing. Mirrors `PlaybackState` in `host-core`. A Stream
 * that failed is not a state of its own: nothing is playing, so the state is
 * `idle` and `failure` says why.
 */
export type PlaybackState = "idle" | "opening" | "playing" | "paused" | "ended";

/**
 * A span of the Stream in its own seconds. Mirrors `Buffered` in `host-core`:
 * where the Player's read begins and how far it has reached — not where playback
 * is, since a paused Stream reads further with every Snapshot, and a forward seek
 * can leave the end behind the position.
 */
export type Buffered = {
  start: number;
  end: number;
};

/**
 * Which season and episode the Stream playing is, as the Host read it off the
 * playing Video's id. Mirrors `Episode` in `host-core`: a position, not a
 * verdict — whether a neighbouring episode exists is what the Host refuses an
 * episode step with, not something a client decides (ADR-0021).
 */
export type Episode = {
  season: number;
  episode: number;
};

/**
 * The episode Autoplay is about to play, as every client is told it. Mirrors
 * `UpNextEpisode` in `host-core`.
 */
export type UpNextEpisode = {
  /** The Title the episode belongs to. */
  title: { type: string; id: string };
  /** The episode's Video, by the type its Title carries and its own id. */
  video: { type: string; id: string };
  episode: Episode;
  /** The episode's name and still, where the source gave them. */
  name: string | null;
  still: string | null;
};

/**
 * Where Autoplay stands: a discriminated union on `phase`, flattened onto the
 * Snapshot (`{ next, phase: "countdown", remaining, duration }`) rather than
 * nested under it. `remaining` and `duration` are relative seconds as of the
 * Snapshot, so a client projects the digit on its own monotonic clock from the
 * Snapshot's arrival and never compares wall clocks with the Host (ADR-0033,
 * ADR-0040). Mirrors `AutoplayPhase` in `host-core`. `unattended_limit` is the
 * hold on "Still watching?": no countdown, so no `remaining` and no `duration`.
 * `no_stream` is the countdown that ran out with no Stream found by continuity
 * for `next`: the Host stays on the ended state and `detail` says why.
 */
export type AutoplayPhase =
  | { phase: "countdown"; remaining: number; duration: number }
  | { phase: "unattended_limit" }
  | { phase: "no_stream"; detail: string };

/**
 * What Autoplay is doing about the episode that ended: the next episode and
 * where Autoplay stands on it. Mirrors `AutoplaySnapshot` in `host-core`.
 */
export type AutoplaySnapshot = { next: UpNextEpisode } & AutoplayPhase;

/**
 * Where the Player's picture is drawn — a fact about the machine, not a setting.
 * Mirrors `Picture` in `host-core`; a client sharing the Host's window leaves
 * the picture's rectangle unpainted where it is in the same window.
 */
export type Picture = "in_window" | "own_window" | "nowhere";

/**
 * The Stream that is playing, in the Addon's own words, without its URL: where
 * its bytes are never travels outward (a Stream URL can carry a debrid
 * session, and a Snapshot reaches every paired client). Mirrors `NowPlaying`.
 */
export type NowPlaying = {
  video: { type: string; id: string };
  addon: string;
  name: string | null;
  description: string | null;
  filename: string | null;
  bingeGroup: string | null;
};

/**
 * The two kinds of track the Host offers a control for. Video is deliberately
 * not one: the picture's own track is the Player's business, and no client asks
 * which one carries it. Mirrors `TrackKind` in `host-core`.
 */
export type TrackKind = "audio" | "subtitle";

/**
 * One track a Stream carries, as the Player lists it. Mirrors `Track` in
 * `host-core`: a word the container gave is carried verbatim, `embedded`
 * separates the tracks that came in the file from the ones added to the Stream
 * afterwards, and `selected` is which one is on right now — what the player
 * menu draws as chosen.
 */
export type Track = {
  /** The Player's own number for the track, which is what a selection names. */
  id: number;
  kind: TrackKind;
  language: string | null;
  title: string | null;
  codec: string | null;
  embedded: boolean;
  selected: boolean;
  default: boolean;
  forced: boolean;
  /** The container's SDH flag: the Host ranks with it and a Track's name says it. */
  hearingImpaired: boolean;
};

/** One chapter marker, and where it starts. Mirrors `Chapter` in `host-core`. */
export type Chapter = {
  index: number;
  title: string | null;
  time: number;
};

/** How large the picture is, in pixels. Mirrors `VideoSize` in `host-core`. */
export type VideoSize = { width: number; height: number };

/** The part of the picture left after cropping, in the source's own pixels. */
export type CropRectangle = { width: number; height: number; x: number; y: number };

/**
 * What to do about the black bars around a picture. Mirrors `Crop` in
 * `host-core`: `off` keeps the whole frame, and a rectangle is measured in the
 * source's own pixels.
 */
export type Crop =
  | { kind: "off" }
  | { kind: "rectangle"; width: number; height: number; x: number; y: number };

/**
 * What shape the picture is drawn at. Mirrors `Aspect` in `host-core`: `source`
 * is the shape the Stream itself is, and a ratio stretches the picture to one.
 */
export type Aspect = { kind: "source" } | { kind: "ratio"; value: number };

/**
 * What the Player reports about how a Stream is playing, where it reports
 * anything. Mirrors `Statistics` in `host-core`.
 */
export type Statistics = {
  /** Bits per second, where a picture is being decoded at all. */
  bitrate: number | null;
  droppedFrames: number | null;
  /** `"no"` for software, a hardware API's name otherwise; verbatim. */
  hardwareDecode: string | null;
};

/** How far a torrent has come: still looking for it, or bytes are arriving. */
export type TorrentPhase = "finding" | "fetching";

/**
 * The Torrent status of a torrent Stream: its phase, how many peers, and bytes
 * a second. Mirrors `TorrentStatus` in `host-core`; never which torrent.
 */
export type TorrentStatus = {
  phase: TorrentPhase;
  peers: number;
  /** Bytes per second. */
  rate: number;
};

/**
 * What every client is told about playback: the one genuinely shared state.
 * Mirrors `PlaybackSnapshot` in `host-core`.
 *
 * It carries the whole control set as much as the transport: the tracks and
 * chapters a client can name, the speed, volume and delay in force, the crop and
 * aspect being drawn, and what the Player says about how it is going. The window
 * renders these and takes Actions from them; it decides none of them.
 */
export type PlaybackSnapshot = {
  state: PlaybackState;
  picture: Picture;
  /** Why the last Stream could not be opened, in the Player's own words. */
  failure: string | null;
  nowPlaying: NowPlaying | null;
  /**
   * Which season and episode the Stream playing is, where the Video's id says —
   * what the episode steps grey themselves from. Null for a film.
   */
  episode: Episode | null;
  /** Where playback is in seconds, and how long the Stream is, where known. */
  position: number | null;
  duration: number | null;
  /**
   * How much of the Stream the Player has read ahead, in the Stream's own
   * seconds: `end` can sit behind `position` right after a forward seek, and
   * that gap is what the reading is for. Null where the Player has no answer.
   */
  buffered: Buffered | null;
  /**
   * Whether the Stream is Stalled: playing, paused by no one, and held because
   * the bytes ahead of it have not arrived yet. True of any Stream, and
   * published as the Player reports it, with no grace: a client draws nothing
   * for a stall until it has lasted a second (`stallShown`). False in every
   * state but `playing`.
   */
  stalled: boolean;
  /**
   * The Torrent status of the Stream, where it is a torrent: finding or
   * fetching, peers, and bytes a second. Null for a direct Stream, and for a
   * torrent the engine has not yet reported on.
   */
  torrent: TorrentStatus | null;
  /** The Stream's tracks — audio and subtitles — in the Player's own order. */
  tracks: Track[];
  /** The Stream's chapters, in the container's order. */
  chapters: Chapter[];
  /** Which chapter is playing, by its position in `chapters`. */
  chapter: number | null;
  speed: number | null;
  volume: number | null;
  muted: boolean | null;
  subtitleDelay: number | null;
  /** The rectangle kept after cropping, or null while uncropped. */
  crop: CropRectangle | null;
  /** The shape being drawn at, or null until something is loaded. */
  aspect: Aspect | null;
  resolution: VideoSize | null;
  statistics: Statistics | null;
  /**
   * The countdown to the next episode the Host is running, or null — nearly
   * always. Published when it starts and when it ends, not per tick (ADR-0040).
   */
  autoplay: AutoplaySnapshot | null;
  /**
   * The controls the Player lacks, which no client draws (ADR-0057 §2). Absent
   * where it lacks none, as on a computer and from an older Host.
   */
  lacks?: PlayerControl[];
};

/** A control a Player may not have. Mirrors `PlayerControl` in `host-core`. */
export type PlayerControl =
  | "crop"
  | "autocrop"
  | "aspect"
  | "subtitle_delay"
  | "speed"
  | "volume"
  | "chapters"
  | "seek_preview";

/**
 * Where the Host's credentials are actually held, as the secret store reports
 * itself. Mirrors `SecretBackend` in `host-core`.
 */
export type SecretBackend = "keyring" | "file";

/**
 * Where the Host's credentials live, and which of them it holds — the one thing
 * about credentials that is not itself one, and is what the window says when it
 * tells a person how exposed the next one will be and whether a Stremio account
 * is signed in. Mirrors `ProtectionSnapshot` in `host-core`.
 */
export type Protection = {
  backend: SecretBackend;
  tmdbHeld: boolean;
  stremioHeld: boolean;
};

/**
 * An Addon as the Host publishes it: what it says it offers and whether it is
 * enabled, and never where its manifest lives — a manifest URL can carry the
 * Addon's credentials. Mirrors `AddonSnapshot` in `host-core` (ADR-0009,
 * ADR-0044 §1–§2).
 */
export type AddonManifest = {
  id: string;
  name: string;
  version: string;
  resources: AddonResource[];
  types: string[];
  catalogs: AddonCatalog[];
  idPrefixes: string[];
  behaviorHints: { configurable: boolean; configurationRequired: boolean };
  /** An http(s) address of the Addon's picture, where its manifest names one. */
  logo?: string;
  enabled: boolean;
};

/** One resource an Addon provides. Mirrors `Resource` in `host-core`. */
export type AddonResource = {
  name: string;
  types: string[] | null;
  idPrefixes: string[] | null;
};

/** One catalog an Addon offers. Mirrors `Catalog` in `host-core`. */
export type AddonCatalog = {
  type: string;
  id: string;
  name: string;
  extra: CatalogExtra[];
};

/**
 * One control a catalog takes — `search`, `skip`, `genre` — and what it offers.
 * Mirrors `ExtraProp` in `host-core`.
 */
export type CatalogExtra = {
  name: string;
  isRequired: boolean;
  options: string[];
};

/** One value a client chose about a catalog request: `skip=100`, `search=matrix`. */
export type Extra = { name: string; value: string };

/** One item in a catalog row. Mirrors `MetaPreview` in `host-core`. */
export type MetaPreview = {
  id: string;
  type: string;
  name: string;
  poster: string | null;
  posterShape: string | null;
  /**
   * The meta preview's 16:9 backdrop, where the Host sent one — an Addon's word
   * for a Catalog row, or TMDB's for a Discover or Search row. Home's hero and
   * the Title screen draw it; absent is not a failure, because a landscape
   * poster, the text, or the Title's own poster still has something to draw.
   */
  background?: string | null;
  /** The wordmark, drawn for the name where the Title is presented large (#540). */
  logo?: string | null;
  releaseInfo: string | null;
  imdbRating: string | null;
  genres: string[];
  description: string | null;
};

/**
 * One catalog's answer, on its way to the client that asked for it. Mirrors
 * `CatalogRow` in `host-core`; `failure` says why an Addon did not answer, so one
 * Addon failing does not blank another's row, and `sent` is how many items the
 * Addon put in the page — a client pages on by that, not by what it holds.
 */
export type CatalogRow = {
  addon: string;
  type: string;
  id: string;
  name: string;
  sent: number;
  metas: MetaPreview[];
  failure: ActionError | null;
};

/**
 * One Discover page, on its way to the client that asked for it. Mirrors
 * `DiscoverRow` in `host-core`: a catalog row minus the Addon, because TMDB is
 * the source — the items are keyed `tmdb:<id>`, and `sent` is the count a
 * client pages by (#75, ADR-0020).
 */
export type DiscoverRow = {
  type: string;
  sent: number;
  metas: MetaPreview[];
  failure: ActionError | null;
};

/**
 * One Search page, on its way to the client that asked for it. Mirrors
 * `SearchRow` in `host-core`: the shape a `DiscoverRow` is, because a client
 * draws both with one card — the items are keyed `tmdb:<id>`, and `sent` is the
 * count a client pages by (#78, ADR-0010's amendment).
 */
export type SearchRow = DiscoverRow;

/**
 * One playable unit of a Title: the film itself, or a single episode. Mirrors
 * `Video` in `host-core`; `id` is the id its Addon indexes it by
 * (`tt0903747:1:1`), and it is what Watch progress is recorded against. Only the
 * fields this window draws are read — a Stream list or a thumbnail arrives with
 * the ticket that shows it.
 */
export type Video = {
  id: string;
  name: string | null;
  season: number | null;
  episode: number | null;
  /** The episode's 16:9 still, where it has one. */
  thumbnail: string | null;
  /**
   * The calendar day the episode aired, as `YYYY-MM-DD`, where the Host knows
   * one. An announced episode's day is in the future, and a Title screen marks
   * it "Airs 12 Nov" without hiding or disabling it (#269).
   */
  airDate: string | null;
  /** The episode's synopsis, where the Addon or TMDB gave one (ADR-0044 §6). */
  description?: string | null;
};

/**
 * What a Title is keyed by: TMDB's own id where one of its records met the
 * Title, and the Addon that supplied it where none did — the key the window
 * reads to mark a Title unmapped. Mirrors `TitleKey` in `host-core`.
 */
export type TitleKey =
  | { kind: "tmdb"; id: number }
  | { kind: "addon"; addon: string; id: string };

/** Who gave a score. Mirrors `RatingSource` in `host-core`. */
export type RatingSource =
  | "imdb"
  | "tomatoes"
  | "tomatoesAudience"
  | "metacritic"
  | "letterboxd"
  | "rogerebert"
  | "trakt"
  | "tmdb"
  | "mal";

/** One source's score of a Title, on that source's own scale. */
export type Rating = {
  source: RatingSource;
  value: number;
  scale: number;
};

/** One person of a Title's cast or crew. Mirrors `Person` in `host-core`. */
export type Person = {
  name: string;
  /** Who they play; `null` for a director or a writer. */
  character: string | null;
  photo: string | null;
  tmdbId: number | null;
};

/**
 * A film or series as its Addon describes it, and the Videos it can be watched
 * as. Mirrors `Title` in `host-core`; `addon` is the Addon that answered — which
 * is what a later client asks for a Video's Streams of.
 */
export type Title = {
  /** The Addon that answered, or `null` for a Discovered Title. */
  addon: string | null;
  id: string;
  key: TitleKey;
  type: string;
  name: string;
  poster: string | null;
  /** The Title's backdrop: the 16:9 art a hero is drawn from. */
  background: string | null;
  /** The Title's wordmark, drawn over the backdrop in place of the name. */
  logo: string | null;
  description: string | null;
  releaseInfo: string | null;
  runtime: string | null;
  imdbRating: string | null;
  genres: string[];
  videos: Video[];
  /** Scores from the sources the Host knows, in the Addon's order. */
  ratings: Rating[];
  /** The age certification, the local one where the Addon gave it. */
  certification: string | null;
  tagline: string | null;
  cast: Person[];
  directors: Person[];
  writers: Person[];
};

/**
 * The least of a Title a library card is drawn from (#29). Mirrors `TitleStub`
 * in `host-core`: what the Host was told when a Stream was chosen, so the
 * Continue watching row can draw a card without opening anything.
 */
export type TitleStub = {
  addon: string | null;
  id: string;
  type: string;
  name: string;
  poster: string | null;
  /**
   * The Title's 16:9 backdrop, carried so a Continue watching card can be drawn
   * from the Host's record rather than from a portrait poster (#73).
   */
  background?: string | null;
  /**
   * The Title's wordmark, carried so Continue watching Wide cards and the
   * Opening surface can draw it offline (ADR-0044 §7).
   */
  logo?: string | null;
};

/**
 * One Video with Watch progress, as every client is told it (#29). Mirrors
 * `ResumeEntry` in `host-core`: the Video, enough of its Title to draw a card,
 * and where it was left. One entry per Video; the Continue watching row is
 * `ContinueEntry` below.
 */
export type ResumeEntry = {
  video: Video;
  title: TitleStub;
  position: number | null;
  duration: number | null;
  watched: boolean;
  /** Other whole-title ids linked to this entry's Title (ADR-0048). */
  aliases?: string[];
};

/**
 * One Title on Continue watching, as every client is told it (#273, #274).
 * Mirrors `ContinueEntry` in `host-core`: one entry per Title, carrying the
 * Title's card — the Video it played last, or that Video's Up next once it is
 * finished — and where that Video was left. The clients draw this list and
 * never derive cards from per-Video Watch progress themselves.
 */
export type ContinueEntry = {
  video: Video;
  title: TitleStub;
  position: number | null;
  duration: number | null;
  watched: boolean;
  /**
   * Whether the card's Video is the Title's Up next rather than the Video it
   * played last. An Up next has no progress unless it was already partly
   * watched, and it is the Video a Title opened from this card is anchored on.
   */
  upNext: boolean;
  /** Other whole-title ids linked to this entry's Title (ADR-0048). */
  aliases?: string[];
};

/**
 * Where a Stream's bytes are, and how this Host opens them. Mirrors `Playback`
 * in `host-core`: a direct URL mpv opens as itself, or a torrent — an Addon's
 * `infoHash`, or a `magnet:` in its `url` — which the Torrent engine serves as
 * a loopback URL before mpv opens it. `infoHash` is 40 lowercase hex
 * characters, `fileIdx` the Addon's file of the torrent (`null` when it names
 * none), and `sources` its `tracker:` and `dht:` entries, verbatim. A Stream the
 * Addon locates some other way — `ytId`, `externalUrl`, `nzbUrl`, an archive
 * list — is `unsupported`: listed like any other, and refused when pressed.
 */
export type Playback =
  | { kind: "direct"; url: string }
  | { kind: "torrent"; infoHash: string; fileIdx: number | null; sources: string[] }
  | { kind: "unsupported"; location: string };

/**
 * One candidate a Provider returned for a Video. Mirrors `Stream` in `host-core`:
 * `name` and `description` are the Addon's own words — its badge line and the
 * release line under it — carried through verbatim, and the Host re-ranks
 * nothing. `filename` and `bingeGroup` come from the candidate's own
 * behaviour hints, and so does `videoSize`, in bytes, which is absent where the
 * Addon does not say it.
 */
export type Stream = {
  name: string | null;
  description: string | null;
  playback: Playback;
  filename: string | null;
  bingeGroup: string | null;
  videoSize?: number;
};

/**
 * One Addon's answer to a Video's stream request. Mirrors `AddonStreams` in
 * `host-core`; `failure` says why an Addon did not answer, so one Addon being
 * down does not blank the candidates the others returned.
 */
export type AddonStreams = {
  addon: string;
  streams: Stream[];
  failure: ActionError | null;
};

/**
 * Part of a `find_streams` answer, sent to the client that asked while other
 * Addons are still waited for. Mirrors `StreamsSoFar` in `host-core`
 * (ADR-0050). It travels as a revision, `{ streams_so_far }`.
 */
export type StreamsSoFar = {
  video: { type: string; id: string };
  /** The groups that arrived since the last one sent. */
  groups: AddonStreams[];
  /** The Addons not heard from yet; never empty. */
  waiting: string[];
};

/** A code to approve on Stremio's page, and how long the Host waits for it. */
export type StremioCode = {
  code: string;
  link: string;
  waitSeconds: number;
};

/**
 * What taking an Action produced. Mirrors `Response` in `host-core`: the
 * Snapshots every client is owed, and the answer only the client that asked gets.
 * A question is answered with catalogs, Discover rows, a Search row, a Title or
 * Streams, never several.
 *
 * The one difference is `paired`: the Host's wire answer carries the Device's
 * token, and a link takes it out before the core sees it, so this mirror is the
 * answer a client may hold (ADR-0035 §1).
 */
export type Response = {
  snapshots: Snapshot[];
  answer:
    | { catalogs: CatalogRow[] }
    | { discover: DiscoverRow[] }
    | { search: SearchRow }
    | { title: Title }
    | { streams: AddonStreams[] }
    | { preview: { at: number; image: string | null } }
    // The Device token never crosses the client's door (ADR-0035 §1): a
    // WebSocket link takes it out of the answer and stores it itself, so the
    // core sees the Device and no credential.
    | { paired: { device: DeviceSummary } }
    | { library: Library }
    | { stremio_account: StremioAccount }
    // The code to sign in to Stremio with (ADR-0059). A secret while it lives:
    // it is drawn and never kept.
    | { stremio_code: StremioCode }
    // What a first sync of the Addons would move (ADR-0060 §2).
    | { addon_sync_preview: AddonSyncPreview }
    // The same Title answered again, after a background refresh (ADR-0038 §2).
    // It never rides a Response: it reaches the client after the Reply that
    // opened the Title, on its own event or frame, and is marked here so both
    // clients read one Answer shape.
    | { revision: Title }
    | null;
};

/** What a client can ask the Host to do. Mirrors `Action` in `host-core`. */
export type Action =
  // The two language lists (ADR-0041): each Action carries the **whole** list,
  // up to three tags, and `[]` clears it so the Host follows the file. The
  // single-language Actions are gone, with no alias.
  | { type: "set_subtitle_languages"; languages: string[] }
  | { type: "set_audio_languages"; languages: string[] }
  // The subtitle appearance (#126, ADR-0024): a preference of the Host's, so it
  // outlives a Stream and reaches every client. The colour applies where a
  // subtitle track leaves its own colour open; a size applies to every track.
  | { type: "set_subtitle_color"; color: string }
  | { type: "set_subtitle_scale"; scale: number }
  // The Stream buffer (#135, ADR-0026): the look-ahead the Player aims for and
  // the memory it may take. One Action carries the pair, so the two limits
  // cannot be half-applied.
  | { type: "set_stream_buffer"; seconds: number; megabytes: number }
  // The Torrent cache (ADR-0042 §3): the most disk a playing torrent may take,
  // a whole number of megabytes from 256 to 32000, judged on its own.
  | { type: "set_torrent_cache"; megabytes: number }
  // What Play does for a Title's Up next (#276): a preference of the Host's,
  // stored beside the Stream buffer and published in every Snapshot. It
  // switches Play between playing the Up next directly and opening the
  // Streams picker; it never affects Resume.
  | { type: "set_up_next_playback"; playback: UpNextPlayback }
  // Whether the Host advances on its own to a Title's Up next after a short
  // countdown when an episode's Stream ends, or waits until someone asks
  // (#302, #314).
  | { type: "set_autoplay"; autoplay: boolean }
  // Whether anime ids may be looked up through ARM when opening a Title
  // (ADR-0049). Links already kept still work when switched off.
  | { type: "set_arm_enabled"; enabled: boolean }
  | { type: "set_show_addon_text"; show: boolean }
  | { type: "set_show_cast"; show: boolean }
  // Full mode or Receiver mode, on a TV that offers it (ADR-0056 §2).
  | { type: "set_mode"; mode: Mode }
  | { type: "set_show_more_like_this"; show: boolean }
  // Stop the countdown Autoplay is running and nothing else: the preference
  // stays, and the Host stays on the ended state. A silent no-op when there is
  // no countdown (#316).
  | { type: "cancel_autoplay" }
  // The Featured catalog (#74): a preference of the Host's rather than this
  // client's, so marking one changes what *every* client's Home is drawn from.
  | {
      type: "set_featured_catalog";
      addon: string;
      catalog: { type: string; id: string };
    }
  | { type: "clear_featured_catalog" }
  // The Metadata source (ADR-0054): an Addon of `metadataSource.choices`, or
  // `null` for TMDB.
  | { type: "set_metadata_source"; addon: string | null }
  | { type: "add_addon"; url: string }
  // The configured Addons' order is the Host's, and a client's rows follow it:
  // the move is a position in that list, 0-based, judged by the Host (#74).
  | { type: "reorder_addon"; id: string; position: number }
  | { type: "remove_addon"; id: string }
  // Switch a configured Addon on or off without removing it (ADR-0044 §2).
  | { type: "set_addon_enabled"; addon: string; enabled: boolean }
  | { type: "set_tmdb_key"; key: string }
  // The Stremio account link (#30): optional, and off until an account is signed
  // in. The Host exchanges the password once for an `authKey` it keeps in the
  // secret store — the password is sent and never held, and no part of either
  // credential travels back in a Snapshot.
  | { type: "sign_in_stremio"; email: string; password: string }
  | { type: "sign_out_stremio" }
  // Who is watching, for every client at once (ADR-0063). `pin` is asked at
  // each choice of a profile with `hasPin`; `profiles_opened` is sent as the
  // chooser is about to be shown.
  | { type: "choose_profile"; profile: string; pin?: string }
  | { type: "profiles_opened" }
  // Sign in by code (ADR-0059): the answer carries the code, and `stremioHeld`
  // in a later Snapshot says it was approved. Nothing says it was not.
  | { type: "start_stremio_code" }
  | { type: "cancel_stremio_code" }
  // Keeping the Addons in step (ADR-0060). Turning it on is answered with
  // `addon_sync_preview` while there is a choice to make; sent again, it answers
  // that again. `shown` is the preview's `onlyHere` ids.
  // `profile` is the `openProfile` the dialog was drawn for.
  | { type: "set_addon_sync"; enabled: boolean; profile: string | null }
  | {
      type: "choose_addon_sync";
      choice: "join" | "use_account";
      shown: string[];
      profile: string | null;
    }
  | { type: "sync_addons" }
  | { type: "addons_opened" }
  | {
      type: "browse_catalog";
      addon: string;
      catalog: { type: string; id: string };
      extra: Extra[];
    }
  | { type: "search_catalogs"; query: string }
  // TMDB's page of Discovered Titles (#75, ADR-0020): with neither filter it is
  // the week's trending feed, and a genre or a sort order makes it a /discover
  // page judged in the kind's own terms. The Host holds the credential and
  // builds the URL; this window never does.
  | {
      type: "discover";
      kind: string;
      page: number;
      genre?: number | null;
      sort?: string | null;
    }
  // TMDB's answer to a query, one kind and one page at a time (#78, ADR-0010's
  // amendment). A key held makes Search TMDB's; with none the window sends
  // `search_catalogs` instead and the Addons' own catalogs answer.
  | { type: "search"; query: string; kind: string; page: number }
  | {
      type: "open_title";
      addon: string;
      title: { type: string; id: string };
      /** Optional card preview for fallback when TMDB and Addon cannot answer. */
      preview?: MetaPreview;
    }
  // A Discovered Title: one TMDB named before any Addon did, opened against
  // TMDB itself rather than through an Addon (ADR-0020). The key says TMDB's
  // record; `kind` is the protocol's spelling of what it is (`movie`/`series`).
  | { type: "open_discovered_title"; key: TitleKey; kind: string }
  | { type: "find_streams"; video: { type: string; id: string } }
  // A still of one moment of the Stream playing, for the timeline's tooltip
  // (#140, ADR-0028). A Question: it publishes nothing, moves no state, and a
  // moment the Host cannot draw comes back as an answer with no image rather
  // than as a failure.
  | { type: "preview"; at: number }
  // The owner's Stremio account Library, read for the room (#165, ADR-0029).
  // A question: it publishes no Snapshot and puts no library item in one.
  | { type: "library" }
  | { type: "stremio_account" }
  | {
      type: "play_stream";
      video: { type: string; id: string };
      addon: string;
      stream: Stream;
      // The Title the Video belongs to, as the client was reading it: enough for
      // the Host to record Watch progress against a card (#29).
      title: TitleStub;
    }
  // Switch to another Stream for the Video currently playing (ADR-0044 §3):
  // the Host reads the active Video, TitleStub, and Playback position from its
  // session, preserves the Title's Hand pick, and starts playing even if
  // Playback was paused.
  | {
      type: "switch_stream";
      addon: string;
      stream: Stream;
    }
  | { type: "resume"; video: { type: string; id: string } }
  // Play a Title's Up next (#276): the Host reads which Video that is from its
  // own Continue watching entry and continues the Addon and release of the
  // Video before it. A refusal to find a Stream is the client's cue to open the
  // Streams picker for the Up next.
  | { type: "play_up_next"; title: { type: string; id: string } }
  // A Continue watching card's menu (#457): take the Title off the row until it
  // is played again, or mark the Video on its card watched.
  | { type: "remove_from_continue_watching"; title: { type: string; id: string } }
  | { type: "mark_watched"; title: { type: string; id: string } }
  // Save a Title to the account's Library, or take it off (#552). The card's
  // name and poster are what a new item carries.
  | { type: "save_to_library"; title: TitleStub }
  | { type: "remove_from_library"; title: { type: string; id: string } }
  | { type: "set_paused"; paused: boolean }
  | { type: "seek"; target: SeekTarget }
  | { type: "stop_playback" }
  | { type: "set_audio_track"; track: number }
  | { type: "set_subtitle_track"; track: number | null }
  | { type: "set_subtitle_delay"; seconds: number }
  | { type: "set_speed"; rate: number }
  | { type: "set_volume"; level: number }
  | { type: "set_muted"; muted: boolean }
  | { type: "next_chapter" }
  | { type: "previous_chapter" }
  | { type: "set_chapter"; index: number }
  | { type: "set_crop"; crop: Crop }
  // The Player's own script crops to the bars it finds, or puts the full frame
  // back: the rectangle is its answer, so the Host records it on the next report
  // rather than at the press (#119).
  | { type: "autocrop" }
  | { type: "set_aspect"; aspect: Aspect }
  // The Action the window sends for a series' next episode: the Host decides
  // which Video that is — asking its Addons, not counting up an id — and answers
  // whether it can move to one at all.
  | { type: "next_episode" }
  // The same step back, decided by the Host the same way (ADR-0021).
  | { type: "previous_episode" }
  // A Title a card is looking at, read ahead before it is pressed (#278,
  // ADR-0038 §3). Fire-and-forget: it answers nothing and publishes no
  // Snapshot. The Addon is the one that supplied the card, or null for a
  // Discovered Title.
  | { type: "look_hint"; addon: string | null; title: { type: string; id: string } }
  // How much of the picture's bottom, as a fraction, the controls cover, so the
  // Player keeps its subtitles above them; 0 when they are gone. Only the window
  // that shows the picture sends it; it answers and publishes nothing (#432).
  | { type: "cover_picture"; bottom: number }
  // Pairing and devices (#31). `pair_device` is the one Action an unpaired
  // connection may take; this window is the Host's own and is already in, so what
  // it sends is the revoke: one device's token is taken away and every other
  // device keeps working.
  | { type: "pair_device"; code: string; name: string }
  | { type: "revoke_device"; id: string };

/**
 * Where a seek goes: to a second of the Stream, or by some seconds from where
 * playback is. Mirrors `SeekTarget` in `host-core`.
 */
export type SeekTarget =
  | { kind: "to"; seconds: number }
  | { kind: "by"; seconds: number };
