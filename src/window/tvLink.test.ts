import { describe, expect, test, vi } from "vitest";

import type { ActionError } from "../core/errors";
import { describeLinkContract } from "../core/testing/linkContract";
import { NOTHING } from "../core/testing/snapshot";
import { ACTION_VERSION, REVISION_EVENT, SNAPSHOT_EVENT } from "../core/wire";
import type { Action, Response, Snapshot, Title } from "../core/wire";
import { isTvPage, nativePort, tellFields, TvLink, tvTransport, type TvPort } from "./tvLink";
import { NO_TITLE_FACTS } from "../core/testing/titleFacts";

const ACCEPTED: Action = { type: "preview", at: 12 };
const REFUSED: Action = { type: "set_volume", level: 999 };
const REFUSAL: ActionError = { kind: "invalid_volume", level: "999" };

/**
 * The app's end of the port, as `ClientView.kt` speaks it: one JSON text each
 * way, a reply under its request's id and an event under the Host's name.
 */
function fakeApp() {
  let held = NOTHING;
  const sent: Array<Record<string, unknown>> = [];
  const actions: Action[] = [];
  const answers: Response[] = [];
  const port: TvPort = {
    onmessage: null,
    postMessage: (text) => {
      const request = JSON.parse(text) as Record<string, unknown>;
      sent.push(request);
      if (request.command !== "snapshot" && request.command !== "dispatch") {
        return;
      }
      let reply: unknown = held;
      if (request.command === "dispatch") {
        const { action } = JSON.parse(request.envelope as string) as { action: Action };
        actions.push(action);
        if (action.type === "set_volume") {
          reply = { error: REFUSAL };
        } else {
          const answer: Response = { snapshots: [], answer: null };
          answers.push(answer);
          reply = answer;
        }
      }
      deliver({ id: request.id, reply });
    },
  };
  const deliver = (message: unknown) => {
    queueMicrotask(() => port.onmessage?.({ data: JSON.stringify(message) }));
  };

  return {
    port,
    sent,
    received: (): readonly Action[] => actions,
    answered: (): readonly Response[] => answers,
    snapshot: async (): Promise<Snapshot> => held,
    publish: async (): Promise<Snapshot> => {
      // The page holds the port by the time the app has anything to tell it.
      await Promise.resolve();
      held = { ...held, revision: held.revision + 1 };
      port.onmessage?.({ data: JSON.stringify({ event: SNAPSHOT_EVENT, payload: held }) });
      return held;
    },
    emit: (event: string, payload: unknown) =>
      port.onmessage?.({ data: JSON.stringify({ event, payload }) }),
  };
}

describeLinkContract(
  "TvLink over a fake app bridge",
  () => {
    const app = fakeApp();
    return {
      link: new TvLink(tvTransport(Promise.resolve(app.port))),
      host: {
        accepts: ACCEPTED,
        refuses: { action: REFUSED, error: REFUSAL },
        snapshot: app.snapshot,
        received: app.received,
        answered: app.answered,
        publish: app.publish,
      },
    };
  },
  {
    startsReady: true,
    paired: true,
    publishes: true,
    refuses: true,
    refusalMovesState: false,
    revokes: false,
  },
);

describe("the TV's bridge", () => {
  test("the Action goes as the versioned envelope, in text the app hands on untouched", async () => {
    const app = fakeApp();
    await new TvLink(tvTransport(Promise.resolve(app.port))).dispatch(ACCEPTED);

    expect(app.sent).toEqual([
      {
        id: 1,
        command: "dispatch",
        envelope: JSON.stringify({ version: ACTION_VERSION, action: ACCEPTED }),
      },
    ]);
  });

  test("what is asked before the port arrives is sent once it does", async () => {
    const app = fakeApp();
    let arrive: (port: TvPort) => void = () => undefined;
    const link = new TvLink(
      tvTransport(
        new Promise<TvPort>((resolve) => {
          arrive = resolve;
        }),
      ),
    );

    const snapshot = link.snapshot();
    expect(app.sent).toEqual([]);
    arrive(app.port);

    await expect(snapshot).resolves.toEqual(NOTHING);
  });

  test("a command the app has not is refused without asking it", async () => {
    const app = fakeApp();
    const transport = tvTransport(Promise.resolve(app.port));

    await expect(transport.invoke("export_data")).rejects.toThrow("export_data");
    expect(app.sent).toEqual([]);
  });

  test("a revised Title arrives as the Title it revises", async () => {
    const app = fakeApp();
    const link = new TvLink(tvTransport(Promise.resolve(app.port)));
    const seen: Title[] = [];
    link.onRevision((title) => seen.push(title));
    await link.snapshot();
    const title: Title = {
      addon: "cinemeta",
      id: "tt1",
      ...NO_TITLE_FACTS,
      key: { kind: "addon", addon: "cinemeta", id: "tt1" },
      type: "movie",
      name: "One",
      poster: null,
      background: null,
      logo: null,
      description: null,
      releaseInfo: null,
      runtime: null,
      imdbRating: null,
      genres: [],
      videos: [],
    };

    app.emit(REVISION_EVENT, { revision: title });

    expect(seen).toEqual([title]);
  });

  test("leaving asks the app, once the port is there", async () => {
    const app = fakeApp();
    const transport = tvTransport(Promise.resolve(app.port));

    transport.leave();

    await vi.waitFor(() => expect(app.sent).toEqual([{ command: "leave" }]));
  });

  test("the port is taken from the app's own message and no other", async () => {
    const page = new EventTarget();
    const port = { postMessage: () => undefined, onmessage: null } as TvPort;
    const taken = nativePort(page);

    page.dispatchEvent(new MessageEvent("message", { data: "something else" }));
    const framed = new MessageEvent("message", { data: "streamingapp-port" });
    Object.defineProperty(framed, "source", { value: {} });
    Object.defineProperty(framed, "ports", { value: [{} as MessagePort] });
    page.dispatchEvent(framed);
    const native = new MessageEvent("message", { data: "streamingapp-port" });
    Object.defineProperty(native, "ports", { value: [port] });
    page.dispatchEvent(native);

    await expect(taken).resolves.toBe(port);
  });

  test("only the app's own origin is the TV", () => {
    expect(isTvPage({ protocol: "https:", hostname: "appassets.androidplatform.net" })).toBe(true);
    expect(isTvPage({ protocol: "http:", hostname: "appassets.androidplatform.net" })).toBe(false);
    expect(isTvPage({ protocol: "http:", hostname: "localhost" })).toBe(false);
    expect(isTvPage({ protocol: "https:", hostname: "tauri.localhost" })).toBe(false);
  });
});

describe("what the app is told of typing", () => {
  test("it is told when a text field takes the focus and when it lets it go", async () => {
    const app = fakeApp();
    const transport = tvTransport(Promise.resolve(app.port));
    document.body.innerHTML = '<input id="a" type="text"><input id="b" type="url"><button id="c"></button>';
    const stop = tellFields(document, transport.field);
    const focus = async (id: string) => {
      document.getElementById(id)!.focus();
      await new Promise((done) => setTimeout(done, 0));
    };

    await focus("a");
    await focus("b");
    await focus("c");

    expect(app.sent).toEqual([
      { command: "field", on: true },
      { command: "field", on: false },
    ]);
    stop();
  });

  test("it can be asked for the keyboard", async () => {
    const app = fakeApp();
    tvTransport(Promise.resolve(app.port)).keyboard();
    await Promise.resolve();
    await Promise.resolve();

    expect(app.sent).toEqual([{ command: "keyboard" }]);
  });
});
