import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, describe, expect, it, vi } from "vitest";
import { chooseChannel, desktop, readDesktop, type DesktopState } from "./desktop";
import { UpdatesSection } from "./UpdatesSection";

const stable: DesktopState = {
  updateAvailable: false,
  relaunchPending: false,
  busy: null,
  channel: "stable",
  version: { name: "v0.1.0", released: true },
};
const ahead = { name: "v0.1.0 + 12 commits", released: false };
const WAITS = "move to Stable at the next release";

const html = (state: DesktopState | null) => {
  desktop.set(state);
  return renderToStaticMarkup(<UpdatesSection />);
};

afterEach(() => {
  desktop.set(null);
  vi.unstubAllGlobals();
});

describe("UpdatesSection", () => {
  it("shows the channel in use and the version", () => {
    const shown = html(stable);
    expect(shown).toMatch(/aria-pressed="true"[^>]*>(?:(?!<\/button>).)*Stable/);
    expect(shown).toMatch(/aria-pressed="false"[^>]*>(?:(?!<\/button>).)*Latest/);
    expect(shown).toContain("before they&#x27;re released. May break.");
    expect(shown).toContain("v0.1.0");
    expect(shown).not.toContain(WAITS);
  });

  it("is hidden when no app answers, or one built before the channels", () => {
    expect(html(null)).toBe("");
    expect(html({ updateAvailable: false, relaunchPending: false, busy: null })).toBe("");
  });

  it("says that Stable waits only while the checkout is ahead of the newest release", () => {
    expect(html({ ...stable, version: ahead })).toContain(WAITS);
    expect(html({ ...stable, version: ahead, updateAvailable: true })).not.toContain(WAITS);
    expect(html({ ...stable, channel: "latest", version: ahead })).not.toContain(WAITS);
  });
});

describe("the test drive", () => {
  it("is offered only by an app that knows it", () => {
    expect(html(stable)).not.toContain("Test drive");
    expect(html({ ...stable, restoresFrom: null })).toContain("Test drive");
  });

  it("says when Update puts the data back", () => {
    const back: DesktopState = { ...stable, updateAvailable: true, restoresFrom: 1_798_821_600 };
    expect(html(back)).toContain("Update puts your data back to 1 January");
    expect(html({ ...back, restoresFrom: null })).not.toContain("puts your data back");
  });
});

describe("chooseChannel", () => {
  it("confirms the choice and shares the app's answer", async () => {
    const answer = { ...stable, channel: "latest", updateAvailable: true };
    const fetched = vi.fn(async () => Response.json(answer));
    vi.stubGlobal("fetch", fetched);
    expect(await chooseChannel("latest")).toBe(true);
    expect(fetched).toHaveBeenCalledWith("/desktop/channel/latest", { method: "POST", headers: { "x-desktop-control": "1" } });
    expect(desktop.state()).toEqual(answer);
  });

  it("keeps the channel when the app refuses or does not answer", async () => {
    desktop.set(stable);
    vi.stubGlobal("fetch", async () => new Response(null, { status: 500 }));
    expect(await chooseChannel("latest")).toBe(false);
    vi.stubGlobal("fetch", async () => Promise.reject(new TypeError("offline")));
    expect(await chooseChannel("latest")).toBe(false);
    expect(desktop.state()).toEqual(stable);
  });

  it("drops the answer of a poll from before the choice", async () => {
    desktop.set(stable);
    let answerPoll = (_: Response) => {};
    vi.stubGlobal("fetch", (path: string) =>
      path === "/desktop/state"
        ? new Promise<Response>((resolve) => (answerPoll = resolve))
        : Promise.resolve(Response.json({ ...stable, channel: "latest" })),
    );
    const poll = readDesktop();
    await chooseChannel("latest");
    answerPoll(Response.json(stable));
    expect((await poll)?.channel).toBe("latest");
  });
});
