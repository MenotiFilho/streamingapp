import { useCallback, useEffect, useRef, useSyncExternalStore } from "react";

import { libraryControl, type TitleRef } from "../libraryMembership";
import type { Session } from "../session";
import type { Snapshot, TitleStub } from "../wire";

/** The Session's one Library, following the Snapshot this screen is drawn from. */
export function useLibrary(session: Session, snapshot: Snapshot | null) {
  const store = session.library;
  const state = useSyncExternalStore(store.subscribe, store.getState);
  const held = snapshot?.protection.stremioHeld;
  const revision = snapshot?.libraryRevision;
  useEffect(() => {
    store.sync(snapshot);
  }, [store, held, revision]);
  return { store, state };
}

/**
 * One Title's Library control: what it says, and what a press does. `opened` is
 * for a Title page, whose Title the Host has just answered.
 */
export function useLibraryControl(
  session: Session,
  snapshot: Snapshot | null,
  title: TitleRef,
  { opened = false }: { opened?: boolean } = {},
) {
  const { store, state } = useLibrary(session, snapshot);
  const held = state.held;
  const { type, id } = title;

  useEffect(() => {
    if (opened) {
      store.opened({ type, id });
    } else {
      store.ensure();
    }
  }, [store, held, opened, type, id]);

  const here = useRef(true);
  useEffect(() => {
    here.current = true;
    return () => {
      here.current = false;
      store.forgetFailure({ type, id });
    };
  }, [store, type, id]);

  const control = libraryControl(store.status(title), store.failure(title));

  /** Do what the control says. `signIn` is where this client offers the sign-in. */
  const press = useCallback(
    async (stub: TitleStub, signIn: () => void) => {
      const does = libraryControl(store.status(stub), store.failure(stub)).press;
      if (does === null) {
        return null;
      }
      if (does === "sign_in") {
        signIn();
        return null;
      }
      const failure = does === "save" ? await store.save(stub) : await store.remove(stub);
      // Whoever left still hears that nothing was saved.
      if (failure && !here.current) {
        session.report(failure);
        store.forgetFailure(stub);
      }
      return { failure };
    },
    [session, store],
  );

  return { control, press };
}
