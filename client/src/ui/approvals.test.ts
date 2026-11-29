import { describe, expect, it } from "vitest";
import type { ApprovalRequest, Disclosure } from "../capture/port";
import {
  addRequest,
  decisionSentence,
  disclosuresByReply,
  formatArguments,
  dropAfterReply,
  mergePending,
  offeredChoices,
  withdrawSession,
  outcomeSentence,
  toolKindExplanation,
  waitingElsewhere,
  withOutcome,
} from "./approvals";

const request = (approvalId: string, sessionId = "s-1", offered: ApprovalRequest["offered"] = ["DENY", "ALWAYS", "ONCE"]): ApprovalRequest => ({
  approvalId,
  sessionId,
  connector: "Mailbox",
  tool: "search",
  kind: "LOOKUP",
  arguments: '{"query":"bike"}',
  offered,
  requestedAt: "2026-10-06T10:00:00Z",
});

describe("mergePending", () => {
  it("adds a card for each request not on screen yet, once", () => {
    const cards = mergePending([], [request("a1")], 100, 100);
    expect(mergePending(cards, [request("a1")], 200, 200)).toEqual(cards);
  });

  it("marks a card that left the pending list as settled elsewhere", () => {
    const cards = mergePending([], [request("a1")], 100, 100);
    const [card] = mergePending(cards, [], 200, 200);
    expect(card?.outcome).toEqual({ kind: "settled-elsewhere" });
  });

  it("leaves a card seen after the list was fetched alone", () => {
    const cards = addRequest([], request("a1"), 300);
    expect(mergePending(cards, [], 200, 400)[0]?.outcome).toBeUndefined();
  });

  it("keeps a recorded outcome", () => {
    const decided = withOutcome(addRequest([], request("a1"), 100), "a1", {
      kind: "decided",
      decision: { approvalId: "a1", status: "ALLOWED", choice: "ONCE" },
      alreadyRecorded: false,
    }, 0);
    expect(mergePending(decided, [], 200, 200)).toEqual(decided);
  });
});

describe("waitingElsewhere", () => {
  it("lists unanswered requests of other Sessions only", () => {
    const cards = [addRequest([], request("a1", "s-1"), 1), addRequest([], request("a2", "s-2"), 1)].flat();
    expect(waitingElsewhere(cards, "s-1").map((card) => card.request.approvalId)).toEqual(["a2"]);
  });
});

describe("toolKindExplanation", () => {
  it("says a task write changes the Tasks, not something outside this machine", () => {
    expect(toolKindExplanation({ connector: "tasks", kind: "OUTWARD_ACT" })).toMatch(/^A change to your Tasks\./);
    expect(toolKindExplanation({ connector: "gmail", kind: "OUTWARD_ACT" })).toBe(
      "An Outward Act changes something outside this machine.",
    );
  });
});

describe("offeredChoices", () => {
  it("offers only what the tool declares, in a fixed order", () => {
    expect(offeredChoices(request("a1"))).toEqual(["ONCE", "ALWAYS", "DENY"]);
  });
});

describe("formatArguments", () => {
  it("pretty-prints JSON without dropping anything", () => {
    expect(formatArguments("not json")).toBe("not json");
    expect(formatArguments('{"to":["a@example.org"],"body":"hello"}')).toBe('{\n  "to": [\n    "a@example.org"\n  ],\n  "body": "hello"\n}');
  });
});

describe("formatArguments verbatim", () => {
  it("shows a 20-digit integer exactly as received", () => {
    const raw = '{"id":12345678901234567890}';
    expect(formatArguments(raw)).toBe(raw);
  });

  it("shows a repeated key exactly as received", () => {
    const raw = '{"to":"a@example.org","to":"b@example.org"}';
    expect(formatArguments(raw)).toBe(raw);
  });
});

describe("offeredChoices without DENY", () => {
  it("still offers DENY", () => {
    expect(offeredChoices(request("a1", "s-1", ["ONCE"]))).toEqual(["ONCE", "DENY"]);
  });
});

describe("withdrawSession and dropAfterReply", () => {
  it("withdraws the waiting requests of the Session, and drops them once a later reply is stored", () => {
    const cards = [addRequest([], request("a1", "s-1"), 1), addRequest([], request("a2", "s-2"), 1)].flat();
    const withdrawn = withdrawSession(cards, "s-1", 2);
    expect(withdrawn[0]?.outcome).toMatchObject({ kind: "decided", decision: { status: "WITHDRAWN" } });
    expect(withdrawn[1]?.outcome).toBeUndefined();
    expect(dropAfterReply(withdrawn, "s-1", 2)).toBe(withdrawn);
    expect(dropAfterReply(withdrawn, "s-1", 3).map((card) => card.request.approvalId)).toEqual(["a2"]);
  });
});

describe("outcomeSentence", () => {
  it("names a withdrawn request and a recorded denial with its reason", () => {
    expect(decisionSentence({ approvalId: "a1", status: "WITHDRAWN" })).toMatch(/^Withdrawn/);
    expect(outcomeSentence({ kind: "settled-elsewhere" })).toBe("No longer waiting. It was answered or withdrawn.");
    expect(
      outcomeSentence({ kind: "decided", decision: { approvalId: "a1", status: "DENIED", choice: "DENY", reason: "too broad" }, alreadyRecorded: true }),
    ).toBe("Already answered. Denied. Reason: too broad");
  });
});

describe("disclosuresByReply", () => {
  it("groups by reply, oldest first", () => {
    const disclosure = (disclosureId: string, replyId: string, disclosedAt: string): Disclosure => ({
      disclosureId,
      sessionId: "s-1",
      replyId,
      connector: "Mailbox",
      tool: "search",
      arguments: "{}",
      approvalId: "a1",
      choice: "ONCE",
      disclosedAt,
    });
    const grouped = disclosuresByReply([disclosure("d2", "r1", "2026-10-06T10:02:00Z"), disclosure("d1", "r1", "2026-10-06T10:01:00Z"), disclosure("d3", "r2", "2026-10-06T10:03:00Z")]);
    expect(grouped.get("r1")?.map((d) => d.disclosureId)).toEqual(["d1", "d2"]);
    expect(grouped.get("r2")).toHaveLength(1);
  });
});
