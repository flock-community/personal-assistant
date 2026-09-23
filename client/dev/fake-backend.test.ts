import { describe, expect, it } from "vitest";
import { createStore, postMessages } from "./fake-backend";

/**
 * The seed of the real server's test suite (build-decisions.md §6): the
 * same messageId posted twice stores once and returns the same sessionId.
 */
describe("postMessages idempotency", () => {
  it("stores a repeated messageId once and returns the same sessionId", () => {
    const store = createStore();
    const message = { role: "USER" as const, messageId: "m1", authoredAt: "2026-09-23T10:00:00Z", text: "hi" };

    const first = postMessages(store, { sessionId: undefined, clientGroupRef: undefined, messages: [message] });
    expect(first.status).toBe(200);
    const sessionId = first.status === 200 ? first.body.sessionId : undefined;

    const second = postMessages(store, { sessionId, clientGroupRef: undefined, messages: [message] });

    expect(second.status).toBe(200);
    expect(second.status === 200 && second.body.sessionId).toBe(sessionId);
    expect(second.status === 200 && second.body.accepted).toEqual(["m1"]);

    const session = store.sessions.get(sessionId!);
    expect(session?.messages).toHaveLength(1);
  });
});
