import { describe, expect, it } from "vitest";
import { shouldLoadUpdate, type Moment } from "./update";

const idle: Moment = { ready: true, composerHasText: false, edited: false, busy: false, hidden: false, interacted: false };

describe("shouldLoadUpdate", () => {
  it("loads a new build in a page that was just opened and not yet used", () => {
    expect(shouldLoadUpdate(idle)).toBe(true);
  });

  it("loads nothing when there is no new build", () => {
    expect(shouldLoadUpdate({ ...idle, ready: false, hidden: true })).toBe(false);
  });

  it("waits while the user is in the page, and loads once the page is off screen", () => {
    expect(shouldLoadUpdate({ ...idle, interacted: true })).toBe(false);
    expect(shouldLoadUpdate({ ...idle, interacted: true, hidden: true })).toBe(true);
  });

  it("never loads over text in the composer, a reply or a capture that waits, not even off screen", () => {
    expect(shouldLoadUpdate({ ...idle, composerHasText: true })).toBe(false);
    expect(shouldLoadUpdate({ ...idle, composerHasText: true, hidden: true })).toBe(false);
    expect(shouldLoadUpdate({ ...idle, busy: true, hidden: true })).toBe(false);
  });

  it("never loads over text typed in another field, not even off screen", () => {
    expect(shouldLoadUpdate({ ...idle, edited: true, interacted: true, hidden: true })).toBe(false);
  });
});
