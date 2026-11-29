import { describe, expect, it } from "vitest";
import type { Message } from "../capture/port";
import type { BackendStatus } from "./Header";
import { awaitingReply, mergeServerMessages, replyInProgress, toLocalMessage } from "./messages";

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

  it("labels an interrupted user message answered, so no reply is awaited for it after a reload", () => {
    const stopped: Message = { messageId: "u1", authoredAt: "2026-09-23T09:00:00Z", text: "hi", role: "user", interrupted: true };

    const merged = mergeServerMessages([], [stopped]);

    expect(merged).toEqual([{ ...stopped, status: "answered" }]);
    expect(replyInProgress(merged, { kind: "reachable", at: "09:00" })).toBe(false);
    expect(awaitingReply(merged)).toBe(false);
  });

  it("labels a user message stored, not answered, before any assistant message names it", () => {
    const userMessage: Message = { messageId: "u1", authoredAt: "2026-09-23T09:00:00Z", text: "hi", role: "user" };

    const merged = mergeServerMessages([], [userMessage]);

    expect(merged).toEqual([{ ...userMessage, status: "stored" }]);
  });

  it("labels a user message answered once a later user message in the session is answered", () => {
    const withdrawn: Message = { messageId: "u1", authoredAt: "2026-09-23T09:00:00Z", text: "find it", role: "user" };
    const next: Message = { messageId: "u2", authoredAt: "2026-09-23T09:01:00Z", text: "never mind", role: "user" };
    const reply: Message = {
      messageId: "a1",
      authoredAt: "2026-09-23T09:01:05Z",
      text: "ok",
      role: "assistant",
      answers: ["u2"],
    };

    const merged = mergeServerMessages([], [withdrawn, next, reply]);

    expect(merged.map((message) => message.status)).toEqual(["answered", "answered", "answered"]);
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

const user: Message = { messageId: "u1", authoredAt: "2026-09-23T09:00:00Z", text: "hi", role: "user" };
const reply: Message = {
  messageId: "a1",
  authoredAt: "2026-09-23T09:00:05Z",
  text: "hello",
  role: "assistant",
  answers: ["u1"],
};

describe("awaitingReply", () => {
  it("is true while a stored user message has no reply", () => {
    expect(awaitingReply([toLocalMessage(user, "stored")])).toBe(true);
  });

  it("is false once every user message is answered", () => {
    expect(awaitingReply([toLocalMessage(user, "answered"), toLocalMessage(reply, "answered")])).toBe(false);
  });

  it("is false for an empty session", () => {
    expect(awaitingReply([])).toBe(false);
  });
});

describe("replyInProgress", () => {
  const reachable: BackendStatus = { kind: "reachable", at: "09:00" };
  const unreachable: BackendStatus = { kind: "unreachable" };

  it("is true while a stored user message has no reply", () => {
    expect(replyInProgress([toLocalMessage(user, "stored")], reachable)).toBe(true);
  });

  it("is false for a pending message the server has not received", () => {
    expect(replyInProgress([toLocalMessage(user, "pending")], reachable)).toBe(false);
  });

  it("is false once the reply arrives", () => {
    expect(replyInProgress([toLocalMessage(user, "answered"), toLocalMessage(reply, "answered")], reachable)).toBe(false);
  });

  it("is false while the backend is unreachable", () => {
    expect(replyInProgress([toLocalMessage(user, "stored")], unreachable)).toBe(false);
  });
});
