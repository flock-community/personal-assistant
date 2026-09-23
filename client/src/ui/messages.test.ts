import { describe, expect, it } from "vitest";
import type { Message } from "../capture/port";
import { mergeServerMessages, toLocalMessage } from "./messages";

describe("mergeServerMessages", () => {
  it("renders an assistant reply the poll just fetched", () => {
    const userMessage: Message = { messageId: "u1", authoredAt: "2026-09-23T09:00:00Z", text: "hi", role: "user" };
    const current = [toLocalMessage(userMessage, "stored")];

    const assistantMessage: Message = {
      messageId: "a1",
      authoredAt: "2026-09-23T09:00:05Z",
      text: "hello",
      role: "assistant",
      answers: ["u1"],
    };

    const merged = mergeServerMessages(current, [userMessage, assistantMessage]);

    expect(merged.map((message) => ({ messageId: message.messageId, status: message.status }))).toEqual([
      { messageId: "u1", status: "answered" },
      { messageId: "a1", status: "answered" },
    ]);
  });

  it("labels a user message stored, not answered, before any assistant message names it", () => {
    const userMessage: Message = { messageId: "u1", authoredAt: "2026-09-23T09:00:00Z", text: "hi", role: "user" };

    const merged = mergeServerMessages([], [userMessage]);

    expect(merged).toEqual([{ ...userMessage, status: "stored" }]);
  });

  it("keeps a local-only pending capture the server has not received yet", () => {
    const pendingMessage = toLocalMessage(
      { messageId: "u2", authoredAt: "2026-09-23T09:00:10Z", text: "still pending", role: "user" },
      "pending",
    );

    const merged = mergeServerMessages([pendingMessage], []);

    expect(merged).toEqual([pendingMessage]);
  });

  it("orders the merged messages by authoredAt", () => {
    const earlier: Message = { messageId: "u1", authoredAt: "2026-09-23T09:00:00Z", text: "first", role: "user" };
    const later: Message = {
      messageId: "a1",
      authoredAt: "2026-09-23T09:00:05Z",
      text: "reply",
      role: "assistant",
      answers: ["u1"],
    };

    const merged = mergeServerMessages([], [later, earlier]);

    expect(merged.map((message) => message.messageId)).toEqual(["u1", "a1"]);
  });
});
