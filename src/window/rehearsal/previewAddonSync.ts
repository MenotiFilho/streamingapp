/**
 * The rehearsal's Addon sync, from `?sync=`:
 *
 * - none or `signedout`: signed out (a sign-in there leads on to `off`);
 * - `off`: signed in, turning it on asks for the first choice;
 * - `long`: the same, with long lists;
 * - `stuck`: the same, and the choice is never carried out;
 * - `owed`: on, a choice owed and no preview in hand;
 * - `on`, `failed`, `notices`: on, in step, failing, or with every notice;
 * - `empty`: signed in on a Host with no Addons.
 *
 * Every Addon name here is invented.
 */

import { NOTICE_REASONS } from "../../core/addonSync";
import type { ActionError } from "../../core/errors";
import type { Action, AddonManifest, AddonSyncPreview, Response, Snapshot } from "../../core/wire";

const DELAY_MS = 900;

function addon(id: string, name: string): AddonManifest {
  return {
    id: `preview.sync.${id}`,
    name,
    version: "1.0.0",
    resources: [{ name: "subtitles", types: ["movie"], idPrefixes: ["tt"] }],
    types: ["movie"],
    catalogs: [],
    idPrefixes: ["tt"],
    behaviorHints: { configurable: false, configurationRequired: false },
    enabled: true,
  };
}

const ONLY_HERE = [addon("lantern", "Lantern Shelf"), addon("paper", "Paper Boat Subtitles")];
const COMING_IN = [addon("harbour", "Harbour Streams"), addon("atlas", "Quiet Atlas")];

const named = ({ id, name }: AddonManifest) => ({ id, name });

function many(addons: AddonManifest[], long: boolean): AddonManifest[] {
  return long
    ? Array.from({ length: 30 }, (_, at) => addons[at % addons.length]!).map((held, at) =>
        addon(`${held.id}.${at}`, `${held.name} ${at + 1}`),
      )
    : addons;
}

function previewOf(query: string | null): AddonSyncPreview {
  const long = query === "long";
  const onlyHere = many(ONLY_HERE, long).map(named);
  return { comingIn: many(COMING_IN, long).map(named), goingOut: onlyHere, onlyHere };
}

function withAddons(addons: AddonManifest[], more: AddonManifest[]): AddonManifest[] {
  return [...addons, ...more.filter((extra) => !addons.some((held) => held.id === extra.id))];
}

/** What the first Snapshot holds under `?sync=`. */
export function previewSyncStart(query: string | null, snapshot: Snapshot): Partial<Snapshot> {
  if (query === null || query === "signedout") {
    return {};
  }
  const signedIn = { protection: { ...snapshot.protection, stremioHeld: true } };
  if (query === "empty") {
    return { ...signedIn, addons: [], featuredCatalog: null };
  }
  const addons = withAddons(snapshot.addons, ONLY_HERE);
  const on = { ...snapshot.addonSync, on: true, lastSynced: Date.now() - 5 * 60_000 };
  switch (query) {
    case "owed":
      return { ...signedIn, addons, addonSync: { ...on, choiceOwed: true, lastSynced: null } };
    case "failed":
      return {
        ...signedIn,
        addons,
        addonSync: { ...on, failure: "Stremio could not be reached." },
      };
    case "notices":
      return {
        ...signedIn,
        // One switched off, for the words under it.
        addons: addons.map((held) =>
          held.id === ONLY_HERE[1]!.id ? { ...held, enabled: false } : held,
        ),
        addonSync: {
          ...on,
          notices: NOTICE_REASONS.map((reason, at) => ({
            id: null,
            name: `Invented Addon ${at + 1}`,
            reason,
          })),
        },
      };
    case "on":
      return { ...signedIn, addons, addonSync: on };
    default:
      return { ...signedIn, addons };
  }
}

type Rehearsal = {
  query: string | null;
  snapshot: () => Snapshot;
  change: (patch: (state: Snapshot) => Partial<Snapshot>) => Response;
};

const later = (run: () => void) => setTimeout(run, DELAY_MS);

/** The four sync Actions; null for any other. */
export function previewAddonSync(
  action: Action,
  { query, snapshot, change }: Rehearsal,
): Promise<Response> | null {
  const set = (patch: Partial<Snapshot["addonSync"]>, more?: Partial<Snapshot>) =>
    change((state) => ({ ...more, addonSync: { ...state.addonSync, ...patch } }));
  const nothing = { snapshots: [], answer: null };
  /** A sync that runs a while, then ends as the address says. */
  const run = () => {
    const response = set({ running: true });
    later(() =>
      set({
        running: false,
        ...(query === "failed"
          ? { failure: "Stremio could not be reached." }
          : { failure: null, lastSynced: Date.now() }),
      }),
    );
    return response;
  };

  switch (action.type) {
    case "set_addon_sync": {
      if (!action.enabled) {
        return Promise.resolve(
          set({
            on: false,
            choiceOwed: false,
            running: false,
            failure: null,
            lastSynced: null,
            notices: [],
          }),
        );
      }
      return new Promise((resolve, reject) =>
        later(() => {
          const state = snapshot();
          if (!state.protection.stremioHeld) {
            reject({ kind: "sync", detail: "Sign in to Stremio first." } satisfies ActionError);
          } else if (state.addons.length === 0) {
            set({ on: true }, { addons: COMING_IN });
            resolve(run());
          } else {
            const preview = previewOf(query);
            const addons = withAddons(state.addons, many(ONLY_HERE, query === "long"));
            const response = set({ on: true, choiceOwed: true, failure: null }, { addons });
            resolve({ ...response, answer: { addon_sync_preview: preview } });
          }
        }),
      );
    }
    case "choose_addon_sync": {
      if (!snapshot().addonSync.choiceOwed) {
        return Promise.resolve(nothing);
      }
      const response = set({ running: true, failure: null });
      later(() => {
        if (query === "stuck") {
          set({ running: false, failure: "The account did not take the Addon list." });
          return;
        }
        const removed = new Set(action.choice === "use_account" ? action.shown : []);
        const addons = withAddons(
          snapshot().addons.filter((held) => !removed.has(held.id)),
          many(COMING_IN, query === "long"),
        );
        set(
          { choiceOwed: false, running: false, lastSynced: Date.now() },
          { addons },
        );
      });
      return Promise.resolve(response);
    }
    case "sync_addons":
    case "addons_opened": {
      const { on, choiceOwed } = snapshot().addonSync;
      return Promise.resolve(on && !choiceOwed ? run() : nothing);
    }
    default:
      return null;
  }
}
