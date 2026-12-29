import { act, fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, test } from "vitest";

import { ADDON_SYNC_LABELS, ADDON_SYNC_TITLE } from "../core/addonSync";
import type { Snapshot } from "../core/wire";
import { FakeHost } from "./fakeHost.testing";
import { NOTHING } from "./fakeSocket.testing";
import { RemoteApp } from "./RemoteApp";

async function openAddons(snapshot: Snapshot) {
  const host = new FakeHost(snapshot);
  render(<RemoteApp link={host} />);
  fireEvent.click(await screen.findByRole("button", { name: "Addons" }));
  await screen.findByTestId("remote-addon-sync");
  return host;
}

const signedIn = { ...NOTHING.protection, stremioHeld: true };

describe("Addon sync on the Remote", () => {
  test("sends nothing until the second press", async () => {
    const host = await openAddons({ ...NOTHING, protection: signedIn });
    fireEvent.click(screen.getByRole("switch", { name: ADDON_SYNC_TITLE }));
    expect(host.actions).toEqual([]);

    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: ADDON_SYNC_LABELS.confirm }));
    });
    expect(host.actions).toEqual([{ type: "set_addon_sync", enabled: true, profile: null }]);
  });

  test("tells the Host the page was opened, while on", async () => {
    const host = await openAddons({
      ...NOTHING,
      protection: signedIn,
      addonSync: { ...NOTHING.addonSync, on: true },
    });
    expect(host.actions).toEqual([{ type: "addons_opened" }]);
  });
});
