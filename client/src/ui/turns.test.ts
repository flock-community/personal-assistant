import { describe, expect, it } from "vitest";
import type { Turn } from "../capture/port";
import { mergeServerTurns, toLocalTurn } from "./turns";

describe("mergeServerTurns", () => {
  it("renders an assistant reply the poll just fetched", () => {
    const userTurn: Turn = { messageId: "u1", authoredAt: "2026-09-23T09:00:00Z", text: "hi", author: "user" };
    const current = [toLocalTurn(userTurn, "stored")];

    const assistantTurn: Turn = {
      messageId: "a1",
      authoredAt: "2026-09-23T09:00:05Z",
      text: "hello",
      author: "assistant",
      answers: ["u1"],
    };

    const merged = mergeServerTurns(current, [userTurn, assistantTurn]);

    expect(merged.map((turn) => ({ messageId: turn.messageId, status: turn.status }))).toEqual([
      { messageId: "u1", status: "answered" },
      { messageId: "a1", status: "answered" },
    ]);
  });

  it("labels a user turn stored, not answered, before any assistant turn names it", () => {
    const userTurn: Turn = { messageId: "u1", authoredAt: "2026-09-23T09:00:00Z", text: "hi", author: "user" };

    const merged = mergeServerTurns([], [userTurn]);

    expect(merged).toEqual([{ ...userTurn, status: "stored" }]);
  });

  it("keeps a local-only pending capture the server has not received yet", () => {
    const pendingTurn = toLocalTurn(
      { messageId: "u2", authoredAt: "2026-09-23T09:00:10Z", text: "still pending", author: "user" },
      "pending",
    );

    const merged = mergeServerTurns([pendingTurn], []);

    expect(merged).toEqual([pendingTurn]);
  });

  it("orders the merged turns by authoredAt", () => {
    const earlier: Turn = { messageId: "u1", authoredAt: "2026-09-23T09:00:00Z", text: "first", author: "user" };
    const later: Turn = {
      messageId: "a1",
      authoredAt: "2026-09-23T09:00:05Z",
      text: "reply",
      author: "assistant",
      answers: ["u1"],
    };

    const merged = mergeServerTurns([], [later, earlier]);

    expect(merged.map((turn) => turn.messageId)).toEqual(["u1", "a1"]);
  });
});
