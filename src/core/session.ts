import { actionKey, repeats } from "./actionKey";
import { withoutToken, type ActionOutcome } from "./answers";
import { BestMatchStore } from "./bestMatchStore";
import { CatalogSearchStore } from "./catalogSearch";
import { asActionError, type ActionError } from "./errors";
import { FeedStore } from "./feedStore";
import { HeroSynopsisStore } from "./heroSynopsis";
import { HomeStore } from "./homeStore";
import { searchFeedKey, searchReads, SEARCH_KINDS } from "./search";
import { SearchTyping } from "./searchTyping";
import { ShownStore } from "./shownStore";
import { InFlight } from "./inFlight";
import { LibraryStore } from "./libraryStore";
import type { HostLink, LinkState } from "./link";
import { MoreLikeThisStore } from "./moreLikeThis";
import { personChanged } from "./profileGate";
import {
  INITIAL_DISCOVER_FILTERS,
  type AddonDiscoverChoice,
  type DiscoverFilterState,
} from "./marqueeDiscover";
import { Selection } from "./selection";
import type { Action, Response, Snapshot, StreamsSoFar, Title } from "./wire";

/**
 * What one client holds about the Host (ADR-0035 §1).
 *
 * The Snapshot and when it arrived, the one alert a refused Action raised, and
 * the Actions whose answers are still on their way. It is the Session's own state: the Host publishes none of
 * it, and a second client over the same Host holds its own.
 */
export type SessionState = {
  /** What the Host last published, or null before the first answer. */
  snapshot: Snapshot | null;
  /** When the Snapshot in hand was accepted, by the Session's clock. */
  receivedAt: number;
  /** Why the last Action this client took was refused, where one was. */
  error: ActionError | null;
  /** The keys of the Actions whose answers are still on their way. */
  pending: ReadonlySet<string>;
  /**
   * Moves when the open profile changes (ADR-0063). The stores below are then
   * new ones; a client draws its screens and Levels afresh on it.
   */
  person: number;
};

/**
 * Search's place on the screen (#264): the words being typed and the query
 * whose rows are drawn. It lives in the Session so a pushed Title or grid does
 * not take the query away; the keyless arm's own answer is `searchCatalogs`.
 */
export type SearchView = {
  /** The field's text, kept with the query so Back returns to what was typed. */
  draft: string;
  /** The query whose rows are on screen, or null before one is asked. */
  query: string | null;
};

/**
 * How many queries' rows the Session keeps. Every pause while typing is a
 * query, so without a bound they would pile up for as long as the client runs.
 */
const SEARCHES_KEPT = 20;

/** Search before a person has asked anything. */
export const EMPTY_SEARCH_VIEW: SearchView = { draft: "", query: null };

/**
 * One client's Session over the Host's one door.
 *
 * It follows the Snapshots the link publishes, keeps the newest by revision
 * (compared only within one ready link),
 * and takes Actions through the link. A control's wait is derived from the
 * pending keys rather than kept beside it (ADR-0027): a second press of the
 * same Action joins the first, while a repeated Action — a seek, a chapter
 * step — is a new step and is never joined (#137).
 *
 * It is framework-free: React reaches it through `core/react/useSession`, and a
 * server, a test or a second client can drive it without a document.
 */
export class Session {
  private current: SessionState = {
    snapshot: null,
    receivedAt: 0,
    error: null,
    pending: new Set(),
    person: 0,
  };
  private readonly listeners = new Set<() => void>();
  /** The screens following revised Titles the Host sends after a Reply. */
  private readonly revisionHandlers = new Set<(title: Title) => void>();
  private readonly streamsTold = new Map<string, StreamsSoFar>();
  private readonly streamsHandlers = new Set<(soFar: StreamsSoFar) => void>();
  private inFlight = new InFlight<ActionOutcome>();
  /** How many callers hold the subscriptions, so StrictMode's mount/unmount shares them. */
  private holders = 0;
  private stops: Array<() => void> = [];
  /** Whether the Snapshot a ready link is owed has already been asked for. */
  private readReady = false;
  /** Which ready link this is, counted from the first. */
  private connection = 0;
  /**
   * Whether this ready link has yet to deliver a Snapshot. That first one is
   * taken whatever its revision: a restarted Host counts from the start again.
   */
  private firstOwed = false;

  /**
   * Home's rows belong to the session, not to the screen: leaving the
   * destination unmounts Home, and this store keeps the asks already sent
   * running and their answers on hand for the return (#112).
   */
  home!: HomeStore;

  /** The hero's asked-for synopses, so no Title is asked twice (#445). */
  heroSynopses!: HeroSynopsisStore;

  /** Each Title's *More like this* cards, so none is asked twice (#534). */
  moreLikeThis!: MoreLikeThisStore;

  /**
   * Discover's and Search's feeds belong to the Session, like Home's rows: a
   * pushed Title or grid unmounts those screens on the Remote, and the return
   * must paint the same rows at the same page (#264).
   */
  feeds!: FeedStore;
  /** Discover's chosen genre chip, by the name the two clients share. */
  discoverGenre!: Selection<string | null>;
  /** Marquee Discover's Type, Genre and Sort. */
  discoverFilters!: Selection<DiscoverFilterState>;
  /** Its Catalog and filter where an Addon is the Metadata source; Type is above. */
  addonDiscover!: Selection<AddonDiscoverChoice | null>;
  /** Search's field and committed query. */
  searchView!: Selection<SearchView>;
  /** When what is typed there becomes the query. */
  searchTyping!: SearchTyping;
  /** The queries whose rows are held, oldest first. */
  private searched!: Set<string>;
  /** The keyless Search arm's one answer per query. */
  searchCatalogs!: CatalogSearchStore;
  /** How many cards each Search row draws, kept for Back. */
  searchShown!: ShownStore;
  /** Each query's *Best match* cards, kept for Back. */
  searchBest!: BestMatchStore;

  /** The account Library, asked once for the whole client. */
  library!: LibraryStore;

  constructor(
    private readonly link: HostLink,
    private readonly now: () => number = () => performance.now(),
  ) {
    this.freshStores();
  }

  /** Everything this client has read or chosen, all of it one person's. */
  private freshStores(): void {
    // A store of the last person's may still have asks queued; they go nowhere.
    const person = this.current.person;
    const ask = (action: Action): Promise<ActionOutcome> =>
      person === this.current.person
        ? this.ask(action)
        : Promise.resolve({ response: null, error: null, interrupted: true });
    this.home = new HomeStore(ask);
    this.library = new LibraryStore(ask);
    this.heroSynopses = new HeroSynopsisStore(ask);
    this.moreLikeThis = new MoreLikeThisStore(ask);
    this.feeds = new FeedStore(ask);
    this.discoverGenre = new Selection<string | null>(null);
    this.discoverFilters = new Selection<DiscoverFilterState>(INITIAL_DISCOVER_FILTERS);
    this.addonDiscover = new Selection<AddonDiscoverChoice | null>(null);
    this.searchView = new Selection<SearchView>(EMPTY_SEARCH_VIEW);
    this.searched = new Set();
    this.searchCatalogs = new CatalogSearchStore(ask);
    this.searchShown = new ShownStore();
    this.searchBest = new BestMatchStore();
    this.searchTyping = new SearchTyping(this.searchView, (query) => this.retrySearch(query));
    this.searchView.subscribe(() => this.keepRecentSearches());
  }

  private keepRecentSearches(): void {
    const { query } = this.searchView.get();
    if (query === null) {
      return;
    }
    this.searched.delete(query);
    this.searched.add(query);
    for (const old of this.searched) {
      if (this.searched.size <= SEARCHES_KEPT) {
        break;
      }
      this.searched.delete(old);
      this.searchCatalogs.forget(old);
      this.searchBest.forget(old);
      for (const { kind } of SEARCH_KINDS) {
        this.feeds.forget(searchFeedKey(old, kind));
      }
    }
  }

  private retrySearch(query: string): void {
    const answer = this.searchCatalogs.answer(query);
    if (answer.failure || answer.rows?.some((row) => row.failure)) {
      this.searchCatalogs.retry(query);
    }
    for (const { key } of searchReads(query)) {
      if (this.feeds.feed(key).failure) {
        this.feeds.more(key);
      }
    }
  }

  /**
   * Follow the Host: subscribe to both of its subscriptions, and ask a ready
   * link for the Snapshot a client that has just arrived is owed.
   *
   * The returned stop only unsubscribes. It does not close the link or throw
   * away what this client holds; two callers that start together share one
   * subscription, and the last one to stop takes it away.
   */
  start(): () => void {
    this.holders += 1;
    if (this.holders === 1) {
      this.stops = [
        this.link.onSnapshot((snapshot) => this.accept(snapshot)),
        this.link.onRevision((title) => this.revised(title)),
        this.link.onStreams((soFar) => this.arriving(soFar)),
        this.link.onState((state) => this.follow(state)),
      ];
      this.follow(this.link.state());
    }

    let stopped = false;
    return () => {
      if (stopped) {
        return;
      }
      stopped = true;
      this.holders -= 1;
      if (this.holders === 0) {
        for (const stop of this.stops) {
          stop();
        }
        this.stops = [];
      }
    };
  }

  /** Follow the Session's state. The identity of the return is the unsubscribe. */
  subscribe = (handler: () => void): (() => void) => {
    this.listeners.add(handler);
    return () => {
      this.listeners.delete(handler);
    };
  };

  /**
   * Follow the revised Titles the Host sends this client after a Reply.
   *
   * A revision is the Host's second Answer to a Title this client opened and
   * the background refresh found different (ADR-0038 §2). It is not state and
   * does not enter the Snapshot: the screen that is showing that Title replaces
   * it, and a screen showing another Title ignores it (`decideRevision`).
   */
  onRevision = (handler: (title: Title) => void): (() => void) => {
    this.revisionHandlers.add(handler);
    return () => {
      this.revisionHandlers.delete(handler);
    };
  };

  /** Follow what the Host tells of the Streams this client is asking for. */
  onStreams = (handler: (soFar: StreamsSoFar) => void): (() => void) => {
    this.streamsHandlers.add(handler);
    // A screen that joins a question already out is told what it missed.
    for (const soFar of this.streamsTold.values()) {
      handler(soFar);
    }
    return () => {
      this.streamsHandlers.delete(handler);
    };
  };

  /** The state as it stands — one cached object, never a fresh Set per read. */
  getState = (): SessionState => this.current;

  /**
   * Take an Action and answer with what came of it, without touching the
   * alert: a caller that draws its own refusal reads this one.
   *
   * One run per key at a time. The key joins a caller to the run already in
   * flight, so a double press sends one Action and both callers see the same
   * answer. A repeated Action is a new step and is sent as one; it is not
   * joined and it does not join the pending keys.
   */
  ask = async (action: Action): Promise<ActionOutcome> => {
    if (repeats(action)) {
      return this.send(action);
    }

    const key = actionKey(action);
    const person = this.current.person;
    return this.inFlight.run(key, async () => {
      // The pending key belongs to the run that owns the dispatch: a joined
      // caller must not add it a second time, or free it while the first still
      // waits. `InFlight.run` calls this synchronously, before a screen paints.
      this.setPending(key, true);
      try {
        return await this.send(action);
      } finally {
        // Since the profile changed, the key may be a newer run's.
        if (person === this.current.person) {
          this.streamsTold.delete(key);
          this.setPending(key, false);
        }
      }
    });
  };

  /** Take an Action a person asked for: a refusal becomes the window's one alert. */
  take = async (action: Action): Promise<Response | null> => {
    this.setError(null);
    const person = this.current.person;
    const { response, error } = await this.ask(action);
    if (error && person === this.current.person) {
      this.setError(error);
    }
    return response;
  };

  /**
   * Raise the window's one alert for a refusal the caller read through `ask`.
   *
   * A screen that decides something on a refusal — Play opening the Streams
   * picker for an Up next the Host found no Stream for (#276) — takes the
   * Action with `ask`, acts on the kind, and reports anything it did not act
   * on here. It is the same alert `take` raises.
   */
  report = (error: ActionError | null): void => {
    this.setError(error);
  };

  /**
   * Take a fire-and-forget Action: a card a person only looked at.
   *
   * A look hint has no answer and publishes no Snapshot, so there is nothing to
   * keep and nothing to wait for (#278, ADR-0038 §3). A refusal is swallowed
   * rather than raised as the window's alert: resting on a card is not asking
   * for anything, and a Host too old to know the hint is not an error a person
   * can act on.
   */
  hint = (action: Action): void => {
    void this.link.dispatch(action).catch(() => undefined);
  };

  /** A Snapshot from either the subscription or the first read, kept if it is news. */
  private accept(snapshot: Snapshot): void {
    const held = this.current.snapshot;
    // A late answer to an older question never replaces what is already known;
    // an equal revision is a new fact and replaces it.
    if (!this.firstOwed && held && held.revision > snapshot.revision) {
      return;
    }
    this.firstOwed = false;
    const next = { ...this.current, snapshot, receivedAt: this.now() };
    if (held && personChanged(held, snapshot)) {
      next.person += 1;
      next.pending = new Set();
      next.error = null;
      this.current = next;
      this.inFlight = new InFlight();
      this.streamsTold.clear();
      this.freshStores();
    }
    this.publish(next);
    this.library.sync(snapshot);
  }

  /** One revised Title, on its way to whatever screen is showing it. */
  private revised(title: Title): void {
    for (const handler of [...this.revisionHandlers]) {
      handler(title);
    }
  }

  private arriving(soFar: StreamsSoFar): void {
    // Kept only while the question is out, so nothing builds up.
    const key = actionKey({ type: "find_streams", video: soFar.video });
    if (this.current.pending.has(key)) {
      const told = this.streamsTold.get(key)?.groups ?? [];
      this.streamsTold.set(key, { ...soFar, groups: [...told, ...soFar.groups] });
    }
    for (const handler of [...this.streamsHandlers]) {
      handler(soFar);
    }
  }

  /** A ready link owes one Snapshot; the next ready state asks again. */
  private follow(state: LinkState): void {
    if (state.kind !== "ready") {
      this.readReady = false;
      return;
    }
    if (this.readReady) {
      return;
    }
    this.readReady = true;
    this.connection += 1;
    this.firstOwed = true;
    void this.read();
  }

  private async read(): Promise<void> {
    const asked = this.connection;
    try {
      const snapshot = await this.link.snapshot();
      // An answer owed to an earlier ready link must not pass for this one's first.
      if (asked === this.connection) {
        this.accept(snapshot);
      }
    } catch (caught) {
      this.setError(asActionError(caught));
    }
  }

  /** The one door, with a refusal turned into an outcome and no token on the answer. */
  private async send(action: Action): Promise<ActionOutcome> {
    try {
      return { response: withoutToken(await this.link.dispatch(action)), error: null };
    } catch (caught) {
      const error = asActionError(caught);
      return error.kind === "interrupted"
        ? { response: null, error: null, interrupted: true }
        : { response: null, error };
    }
  }

  private setPending(key: string, pending: boolean): void {
    if (this.current.pending.has(key) === pending) {
      return;
    }
    const next = new Set(this.current.pending);
    if (pending) {
      next.add(key);
    } else {
      next.delete(key);
    }
    this.publish({ ...this.current, pending: next });
  }

  private setError(error: ActionError | null): void {
    if (this.current.error === error) {
      return;
    }
    this.publish({ ...this.current, error });
  }

  private publish(next: SessionState): void {
    this.current = next;
    for (const listener of [...this.listeners]) {
      listener();
    }
  }
}
