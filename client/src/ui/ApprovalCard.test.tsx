import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { ApprovalRequest } from "../capture/port";
import { ApprovalCard, ApprovalGroupCard } from "./ApprovalCard";
import type { ApprovalCardState } from "./approvals";

const write = (approvalId: string, tool: string, args: object, diff: string): ApprovalCardState => ({
  request: {
    approvalId,
    group: "t1",
    sessionId: "s-1",
    connector: "tasks",
    tool,
    kind: "OUTWARD_ACT",
    arguments: JSON.stringify(args),
    diff,
    offered: ["ONCE", "DENY"],
    requestedAt: "2026-11-29T10:00:00Z",
  } satisfies ApprovalRequest,
  addedAt: 1,
});

const plan = [
  write("t1", "create_project", { title: "House" }, "+ Create project 'House'"),
  write("t2", "create_task", { project: "House", title: "Paint the hall" }, "+ Create task 'Paint the hall' in project 'House'"),
];
const card = (cards: ApprovalCardState[]) => renderToStaticMarkup(<ApprovalGroupCard cards={cards} onAnswer={async () => undefined} />);

describe("ApprovalGroupCard", () => {
  it("lists each change with its exact arguments and its own Deny, and offers one answer for all", () => {
    const html = card(plan);
    expect(html).toContain("2 changes");
    expect(html).toContain("+ Create project &#x27;House&#x27;");
    expect(html).toContain("&quot;title&quot;: &quot;Paint the hall&quot;");
    expect(html.match(/Deny this one/g)).toHaveLength(2);
    expect(html).toContain("Allow all 2");
    expect(html).toContain("Deny all");
  });

  it("after one is answered shows its outcome and offers the answer for the others", () => {
    const [first, second] = plan;
    const html = card([
      { ...first!, outcome: { kind: "decided", decision: { approvalId: "t1", status: "DENIED", choice: "DENY" }, alreadyRecorded: false } },
      second!,
    ]);
    expect(html).toContain("Denied.");
    expect(html.match(/Deny this one/g)).toHaveLength(1);
    expect(html).toContain("Allow the other 1");
  });
});

describe("ApprovalCard", () => {
  it("shows the brief an agent gets with its own line breaks, and the exact arguments next to it", () => {
    const asked = write("a1", "hand_over", { agent: "pi", folder: "/code/app", brief: "Add a dark theme.\nRun the tests." }, "");
    const request = { ...asked.request, connector: "agents", diff: undefined };
    const html = renderToStaticMarkup(<ApprovalCard card={{ ...asked, request }} onAnswer={async () => undefined} />);

    expect(html).toContain("Add a dark theme.\nRun the tests.</pre>");
    expect(html).toContain("/code/app");
    expect(html).toContain("It runs with your rights");
    expect(html).toContain("Exactly what is sent");
  });
});
