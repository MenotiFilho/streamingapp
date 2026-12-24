import type { ActionError } from "./errors";
import type {
  AddonStreams,
  CatalogRow,
  DeviceSummary,
  DiscoverRow,
  Library,
  Response,
  SearchRow,
  StremioAccount,
  StreamsSoFar,
  Title,
} from "./wire";

/**
 * The answer a client may hold: the same Response with the Device token taken
 * out, where a transport still delivered one.
 *
 * A token is the WebSocket link's to keep, not the core's to carry (ADR-0035
 * §1). The type already says `paired` is a Device and no token; this is the
 * runtime half of that promise for a transport that has not caught up. A
 * response with nothing to drop is returned untouched.
 */
export function withoutToken(response: Response): Response {
  const answer = response.answer;
  if (!answer || !("paired" in answer)) {
    return response;
  }
  const paired = answer.paired as { device: DeviceSummary; token?: string };
  if (!("token" in paired)) {
    return response;
  }
  return { ...response, answer: { ...answer, paired: { device: paired.device } } };
}

/**
 * The catalog rows an answer carries, when the Action was a browse or a search.
 * An empty list when it was something else, so a caller cannot read a Title's
 * answer as a row that is not there.
 */
export function answeredCatalogs(response: Response | null): CatalogRow[] {
  const answer = response?.answer;
  return answer && "catalogs" in answer ? answer.catalogs : [];
}

/** The Discover rows an answer carries, when the Action was a `discover` (#75). */
export function answeredDiscover(response: Response | null): DiscoverRow[] {
  const answer = response?.answer;
  return answer && "discover" in answer ? answer.discover : [];
}

/**
 * The Search row an answer carries, when the Action was a `search` (#78): one
 * kind's page, or null when the Action was something else.
 */
export function answeredSearch(response: Response | null): SearchRow | null {
  const answer = response?.answer;
  return answer && "search" in answer ? answer.search : null;
}

/** The Title an answer carries, when the Action was an `open_title`. */
export function answeredTitle(response: Response | null): Title | null {
  const answer = response?.answer;
  return answer && "title" in answer ? answer.title : null;
}

/**
 * The Title a revised Answer carries, where the payload is one.
 *
 * A revision arrives after the Response that opened its Title, on its own event
 * or frame (ADR-0038 §2). A link reads the payload it was handed and hands the
 * Title on; anything that is not one is ignored rather than guessed at.
 */
export function revisedTitleOf(answer: unknown): Title | null {
  if (typeof answer !== "object" || answer === null) {
    return null;
  }
  const revision = (answer as { revision?: unknown }).revision;
  if (typeof revision !== "object" || revision === null) {
    return null;
  }

  const title = revision as Title;
  return typeof title.id === "string" &&
    typeof title.type === "string" &&
    typeof title.name === "string" &&
    Array.isArray(title.videos)
    ? title
    : null;
}

/** The part of a `find_streams` answer a revised payload carries, where it is one. */
export function streamsSoFarOf(answer: unknown): StreamsSoFar | null {
  if (typeof answer !== "object" || answer === null) {
    return null;
  }
  const told = (answer as { streams_so_far?: unknown }).streams_so_far;
  if (typeof told !== "object" || told === null) {
    return null;
  }

  const soFar = told as StreamsSoFar;
  return typeof soFar.video?.id === "string" &&
    Array.isArray(soFar.groups) &&
    Array.isArray(soFar.waiting)
    ? soFar
    : null;
}

/**
 * The Stream groups an answer carries, when the Action was a `find_streams`:
 * one per Addon that answered, in the configured order.
 */
export function answeredStreams(response: Response | null): AddonStreams[] {
  const answer = response?.answer;
  return answer && "streams" in answer ? answer.streams : [];
}

/**
 * The still an answer carries, when the Action was a `preview` (#140): the
 * moment the Host answered about — echoed so a client that coalesces its asks
 * knows which one this is — and the image, where there is one.
 */
export function answeredPreview(
  response: Response | null,
): { at: number; image: string | null } | null {
  const answer = response?.answer;
  return answer && "preview" in answer ? answer.preview : null;
}

/** The account Library an answer carries, when the Action was `library`. */
export function answeredLibrary(response: Response | null): Library | null {
  const answer = response?.answer;
  return answer && "library" in answer ? answer.library : null;
}

/** Who the account is, when the Action was `stremio_account`. */
export function answeredStremioAccount(response: Response | null): StremioAccount | null {
  const answer = response?.answer;
  return answer && "stremio_account" in answer ? answer.stremio_account : null;
}

/**
 * What taking an Action came to: the answer, or why the Host refused it.
 *
 * It lives here, with the answers, because it is the shape both a window screen
 * and a remote screen read back from the one door.
 */
export type ActionOutcome = {
  response: Response | null;
  error: ActionError | null;
  /**
   * The connection dropped before a Change was answered: neither done nor
   * refused, and the next Snapshot says which. Nothing is to be shown.
   */
  interrupted?: true;
};
