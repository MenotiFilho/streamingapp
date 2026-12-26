/**
 * The window's link on a TV (ADR-0058 §1): the same one door, over a message
 * port the Android app hands the page. `android/.../client/PageMessages.kt` is
 * the other end.
 */

import { textEntry } from "./keyboard/field";
import { ReadyLink } from "./readyLink";
import type { Transport } from "./transport";

/** The origin the app serves its own copy of the client from. */
const TV_HOSTNAME = "appassets.androidplatform.net";

/** What the app posts with the port. */
const PORT_MESSAGE = "streamingapp-port";

export type TvPort = {
  postMessage(text: string): void;
  onmessage: ((event: { data: unknown }) => void) | null;
};

export type TvTransport = Transport & {
  /** Ask the app to be left. */
  leave: () => void;
  /** Whether a text field has the focus: the app then opens Android's keyboard on OK. */
  field: (on: boolean) => void;
  /** Ask for Android's keyboard now, for a press the app does not see. */
  keyboard: () => void;
};

export function isTvPage(location: Pick<Location, "protocol" | "hostname">): boolean {
  return location.protocol === "https:" && location.hostname === TV_HOSTNAME;
}

/**
 * The port, once the app posts it. Listen before the page has loaded, for the
 * app posts it as soon as it has. A message from another window is not the app's.
 */
export function nativePort(page: EventTarget): Promise<TvPort> {
  return new Promise((resolve) => {
    const take = (event: Event) => {
      const { data, source, ports } = event as MessageEvent;
      const port = ports?.[0];
      if (data !== PORT_MESSAGE || !port || (source && source !== page)) {
        return;
      }
      page.removeEventListener("message", take);
      resolve(port as unknown as TvPort);
    };
    page.addEventListener("message", take);
  });
}

type Waiting = {
  resolve: (reply: unknown) => void;
  reject: (refusal: unknown) => void;
};

export function tvTransport(port: Promise<TvPort>): TvTransport {
  let asked = 0;
  const waiting = new Map<number, Waiting>();
  const listeners = new Map<string, Set<(event: { payload: unknown }) => void>>();

  const receive = ({ data }: { data: unknown }) => {
    const message = JSON.parse(String(data)) as {
      id?: number;
      reply?: unknown;
      event?: string;
      payload?: unknown;
    };
    if (message.event !== undefined) {
      for (const listener of listeners.get(message.event) ?? []) {
        listener({ payload: message.payload });
      }
      return;
    }
    const held = waiting.get(message.id ?? -1);
    if (!held) {
      return;
    }
    waiting.delete(message.id!);
    const reply = message.reply;
    if (typeof reply === "object" && reply !== null && "error" in reply) {
      held.reject(reply.error);
    } else {
      held.resolve(reply);
    }
  };

  const open = port.then((held) => {
    held.onmessage = receive;
    return held;
  });
  const send = (message: object) => {
    void open.then((held) => held.postMessage(JSON.stringify(message)));
  };

  return {
    invoke: <T>(command: string, args?: Record<string, unknown>): Promise<T> => {
      if (command !== "snapshot" && command !== "dispatch") {
        return Promise.reject(new Error(`the TV has no ${command}`));
      }
      const id = ++asked;
      return new Promise<T>((resolve, reject) => {
        waiting.set(id, { resolve: resolve as (reply: unknown) => void, reject });
        send(
          command === "dispatch"
            ? { id, command, envelope: JSON.stringify(args?.envelope) }
            : { id, command },
        );
      });
    },
    listen: <T>(event: string, handler: (event: { payload: T }) => void) => {
      const held = listeners.get(event) ?? new Set();
      listeners.set(event, held);
      const listener = handler as (event: { payload: unknown }) => void;
      held.add(listener);
      return Promise.resolve(() => {
        held.delete(listener);
      });
    },
    leave: () => send({ command: "leave" }),
    field: (on) => send({ command: "field", on }),
    keyboard: () => send({ command: "keyboard" }),
  };
}

/** Say when the focus enters a text field and when it leaves. Returns the stop. */
export function tellFields(page: Document, tell: (on: boolean) => void): () => void {
  let held = false;
  const look = () => {
    // Between a `focusout` and its `focusin` the page holds nothing.
    queueMicrotask(() => {
      const on = textEntry(page.activeElement) !== null;
      if (on !== held) {
        held = on;
        tell(on);
      }
    });
  };
  page.addEventListener("focusin", look);
  page.addEventListener("focusout", look);
  look();
  return () => {
    page.removeEventListener("focusin", look);
    page.removeEventListener("focusout", look);
  };
}

export class TvLink extends ReadyLink {
  constructor(transport: Transport) {
    super(transport, "the client closed");
  }
}
