import { useEffect, useSyncExternalStore } from "react";

import {
  addonDiscoverPick,
  addonDiscoverView,
  discoverAddonOf,
} from "../core/marqueeDiscover";
import type { NewLevel } from "../core/navigation";
import type { Session, SessionState } from "../core/session";
import { BottomSheet } from "../kit/phone/BottomSheet";
import { TrackOption } from "../kit/TrackOption";
import type { RemotePayload } from "./levels";

export type DiscoverMenu = "catalog" | "filter";

/** One menu of an Addon's Discover, over the screen that holds its pill. */
export type RemoteDiscoverMenu = {
  kind: "discover-menu";
  menu: DiscoverMenu;
  addonId: string;
};

const TITLES: Record<DiscoverMenu, string> = { catalog: "Catalog", filter: "Filter" };

export function discoverMenuLevel(menu: DiscoverMenu, addonId: string): NewLevel<RemotePayload> {
  return {
    name: TITLES[menu],
    kind: "overlay",
    payload: { kind: "discover-menu", menu, addonId },
  };
}

/** An Addon may have twenty Catalogs and a filter fifty options: a sheet scrolls. */
export function DiscoverSheet({
  menu,
  addonId,
  session,
  state,
  pop,
}: {
  menu: DiscoverMenu;
  addonId: string;
  session: Session;
  state: SessionState;
  pop: () => void;
}) {
  const filters = useSyncExternalStore(
    session.discoverFilters.subscribe,
    session.discoverFilters.get,
  );
  const choice = useSyncExternalStore(
    session.addonDiscover.subscribe,
    session.addonDiscover.get,
  );
  const addon = discoverAddonOf(state.snapshot);
  const view = addon?.id === addonId ? addonDiscoverView(addon, filters.kind, choice) : null;
  const options = (menu === "catalog" ? view?.catalogs : view?.filters) ?? [];
  const selected = menu === "catalog" ? view?.catalog?.id : view?.filter;
  // The source moved on while the sheet was up: its choices are no longer offered.
  const gone = options.length === 0;

  useEffect(() => {
    if (gone) {
      pop();
    }
  }, [gone, pop]);

  if (!view || gone) {
    return null;
  }

  return (
    <BottomSheet open title={TITLES[menu]} onClose={pop} testId="discover-sheet">
      <div className="mq-remote-sheet" data-sheet="discover">
        <div className="mq-remote-sheet-list" role="group" aria-label={TITLES[menu]}>
          {options.map((option) => (
            <TrackOption
              key={option.id}
              title={option.label}
              selected={option.id === selected}
              onSelect={() => {
                session.addonDiscover.set(
                  addonDiscoverPick(
                    view,
                    menu === "catalog" ? { catalogId: option.id } : { filter: option.id },
                  ),
                );
                pop();
              }}
            />
          ))}
        </div>
      </div>
    </BottomSheet>
  );
}
