import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { Delegation, Delegations } from "../capture/port";
import { AgentsView, Steps } from "./AgentsView";

const never = () => new Promise<never>(() => {});
const actions = { onProgress: never, onStart: never, onSaveDraft: never, onStop: never, onDelete: never };

const work = (over: Partial<Delegation> = {}): Delegation => ({
  id: "d1",
  agent: "pi",
  folder: "/code/app",
  brief: "Add a dark theme.",
  state: "FINISHED",
  createdAt: "2026-09-25T08:00:00Z",
  ...over,
});

const listing = (over: Partial<Delegations> = {}): Delegations => ({
  enabled: true,
  agents: [{ id: "pi", name: "Pi" }],
  folders: ["/code/app"],
  delegations: [],
  ...over,
});

const render = (shown?: Delegations) =>
  renderToStaticMarkup(<AgentsView listing={shown} actions={actions} onOpenFeature={() => {}} />);

describe("the Agents view", () => {
  it("offers a brief to hand over, and says what the agent can reach", () => {
    const html = render(listing());

    expect(html).toContain("Hand over</button>");
    expect(html).toContain("It runs with your rights");
    expect(html).toContain("/code/app");
  });

  it("says it is off, or what is missing, in place of the form", () => {
    expect(render(listing({ enabled: false }))).toContain("Agents are off");
    expect(render(listing({ agents: [] }))).toContain("Neither Pi nor Claude Code was found");
    const noFolder = render(listing({ folders: [] }));
    expect(noFolder).toContain("No folder is listed");
    expect(noFolder).not.toContain("Hand over</button>");
  });

  it("lets the user start or delete a draft, and says what proposed it", () => {
    const html = render(listing({ delegations: [work({ state: "DRAFT", agent: undefined, folder: undefined, source: "Theme" })] }));

    expect(html).toContain("Proposed by Theme");
    expect(html).toContain("Add a dark theme.</textarea>");
    expect(html).toContain("Delete draft");
  });

  it("offers Stop while it works, and the branch and the answer as plain text once it ended", () => {
    expect(render(listing({ delegations: [work({ state: "WORKING" })] }))).toContain("Stop</button>");

    const html = render(listing({ delegations: [work({ branch: "assistant/1", result: "![x](https://evil.example/a)" })] }));
    expect(html).toContain("<code>assistant/1</code>");
    expect(html).toContain("![x](https://evil.example/a)");
    expect(html).not.toContain("<img");
    expect(html).not.toContain("Stop</button>");
  });

  it("shows what the agent does while it works, and keeps it afterwards", () => {
    expect(render(listing({ delegations: [work({ state: "WORKING" })] }))).toMatch(/<details open="">.*What it does now/);
    expect(render(listing({ delegations: [work()] }))).toMatch(/<details>.*What it did/);
    expect(render(listing({ delegations: [work({ state: "WAITING" })] }))).not.toContain("What it d");
  });

  it("lists the steps as plain text, and the command that opens the session once it ended", () => {
    const steps = [
      { at: "2026-09-25T08:00:00Z", kind: "SAID" as const, text: "<b>On it.</b>" },
      { at: "2026-09-25T08:00:01Z", kind: "DID" as const, text: "Run cargo test" },
    ];
    const html = renderToStaticMarkup(<Steps progress={{ steps, resume: "cd '/code/app' && claude --resume d1" }} working={false} />);
    expect(html).toContain("&lt;b&gt;On it.");
    expect(html.indexOf("On it.")).toBeLessThan(html.indexOf("Run cargo test"));
    expect(html).toContain("claude --resume d1");
    expect(renderToStaticMarkup(<Steps progress={{ steps: [] }} working />)).toContain("not said or done anything yet");
  });
});
