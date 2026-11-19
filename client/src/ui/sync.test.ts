import { describe, expect, it } from "vitest";
import type { SyncView } from "../capture/port";
import { dropped, modeOf, needsConfirm, settingsFor, settingsOf, stage, validInterval } from "./sync";

const view: SyncView = {
  id: "acme",
  name: "Acme",
  tokenVariable: "ACME_API_TOKEN",
  tokenSet: true,
  connected: true,
  changesApproved: true,
  deletesWaiting: 0,
  intervalMinutes: 5,
  keepAll: false,
  keptIds: ["a"],
  running: false,
  projects: [
    { projectId: "a", name: "Shopping List", chosen: true },
    { projectId: "b", name: "Inbox", chosen: false },
  ],
};

describe("sync", () => {
  it("with no token the section offers no connect", () => {
    expect(stage({ ...view, tokenSet: false, connected: false })).toBe("no-token");
    expect(stage({ ...view, connected: false })).toBe("offer");
    expect(stage(view)).toBe("connected");
  });

  it("an answer given to an earlier text asks again; one that is current, or none, does not", () => {
    expect(needsConfirm({ ...view, changesApproved: false })).toBe(true);
    expect(needsConfirm(view)).toBe(false);
    expect(needsConfirm({ ...view, connected: false, changesApproved: false })).toBe(false);
  });

  it("the settings of a view are its choice and its interval", () => {
    expect(settingsOf(view)).toEqual({ keepAll: false, projectIds: ["a"], intervalMinutes: 5 });
    expect(settingsOf({ ...view, keepAll: true, intervalMinutes: 15 })).toEqual({ keepAll: true, projectIds: [], intervalMinutes: 15 });
  });

  it("the choice comes from the kept ids, so a list of projects that is empty or lacks a kept id does not lose them", () => {
    const erased: SyncView = { ...view, projects: [], keptIds: ["a", "gone"] };

    expect(modeOf(erased)).toBe("some");
    expect(settingsOf({ ...erased, intervalMinutes: 15 })).toEqual({ keepAll: false, projectIds: ["a", "gone"], intervalMinutes: 15 });
    expect(dropped(erased, { keepAll: false, projectIds: ["a", "gone"], intervalMinutes: 15 })).toEqual([]);
  });

  it("dropped names the projects the new choice no longer holds and that are kept now", () => {
    const all: SyncView = {
      ...view,
      keptIds: ["a", "b"],
      projects: [
        { projectId: "a", name: "Shopping List", chosen: true },
        { projectId: "b", name: "Inbox", chosen: true },
        { projectId: "c", name: "Garden", chosen: false },
      ],
    };

    expect(dropped(all, { keepAll: false, projectIds: ["a"], intervalMinutes: 5 })).toEqual(["Inbox"]);
    expect(dropped(all, { keepAll: false, projectIds: [], intervalMinutes: 5 })).toEqual(["Shopping List", "Inbox"]);
    expect(dropped(all, { keepAll: true, projectIds: [], intervalMinutes: 5 })).toEqual([]);
    expect(dropped({ ...all, keepAll: true }, { keepAll: false, projectIds: ["c"], intervalMinutes: 5 })).toEqual(["Shopping List", "Inbox"]);
    expect(dropped({ ...all, keepAll: true }, { keepAll: true, projectIds: [], intervalMinutes: 15 })).toEqual([]);
  });

  it("a choice is saved as all, none or the ticked projects, and the interval is 1 to 1440 minutes", () => {
    expect(modeOf(view)).toBe("some");
    expect(modeOf({ ...view, keptIds: [], projects: [{ projectId: "a", name: "A", chosen: false }] })).toBe("none");
    expect(modeOf({ ...view, keepAll: true })).toBe("all");
    expect(settingsFor("all", ["a"], 5)).toEqual({ keepAll: true, projectIds: [], intervalMinutes: 5 });
    expect(settingsFor("none", ["a"], 5)).toEqual({ keepAll: false, projectIds: [], intervalMinutes: 5 });
    expect(settingsFor("some", ["a"], 10)).toEqual({ keepAll: false, projectIds: ["a"], intervalMinutes: 10 });
    expect([0, 1, 1440, 1441, 2.5].map(validInterval)).toEqual([false, true, true, false, false]);
  });
});
