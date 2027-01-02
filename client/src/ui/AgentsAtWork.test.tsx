import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { Delegation, DelegationState } from "../capture/port";
import { AgentsAtWork, minutes } from "./AgentsAtWork";

const work = (id: string, state: DelegationState): Delegation => ({
  id,
  agent: "pi",
  folder: "/code/app",
  brief: `Work ${id}\nMore.`,
  state,
  createdAt: new Date().toISOString(),
});
const render = (...delegations: Delegation[]) =>
  renderToStaticMarkup(
    <AgentsAtWork
      listing={{ enabled: true, agents: [{ id: "pi", name: "Pi" }], folders: ["/code/app"], delegations }}
      onProgress={() => new Promise<never>(() => {})}
    />,
  );

describe("the agents at work", () => {
  it("names what works and what waits, and nothing that ended", () => {
    const html = render(work("a", "WORKING"), work("b", "WAITING"), work("c", "FINISHED"), work("d", "DRAFT"));

    expect(html).toContain("Work a</p>");
    expect(html).toContain("Pi in app · works for less than a minute");
    expect(html).toContain("waits for the work before it");
    expect(html).not.toMatch(/Work [cd]|More\./);
    expect(render(work("c", "FINISHED"))).toBe("");
  });

  it("counts whole minutes", () => {
    const now = new Date("2026-09-25T08:12:30Z");
    expect(minutes("2026-09-25T08:12:00Z", now)).toBe("less than a minute");
    expect(minutes("2026-09-25T08:11:00Z", now)).toBe("1 minute");
    expect(minutes("2026-09-25T08:00:00Z", now)).toBe("12 minutes");
  });
});
