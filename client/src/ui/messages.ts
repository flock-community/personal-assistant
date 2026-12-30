/**
 * The seam between "a reply exists on the server" and "the user sees it":
 * folding a GetSession poll's messages into what's rendered. Pulled out of
 * App.tsx so it is testable without rendering React.
 */

import type { MessageId, Message } from "../capture/port";
import type { BackendStatus } from "./Header";

export type Status = "pending" | "stored" | "answered";

export interface LocalMessage extends Message {
  status: Status;
}

export function toLocalMessage(message: Message, status: Status): LocalMessage {
  return { ...message, status };
}

/**
 * Replaces every message the server now knows about with the server's version,
 * labelled stored/answered, and keeps only the messages still local-only (not
 * yet drained) from the previous state.
 */
export function mergeServerMessages(current: LocalMessage[], serverMessages: Message[]): LocalMessage[] {
  const answeredIds = new Set<MessageId>(
    serverMessages.flatMap((message) => (message.role === "assistant" ? (message.answers ?? []) : [])),
  );
  // A Message whose Approval a later Message withdrew gets no reply of its own in Sessions from before the backend fix.
  const lastAnswered = serverMessages
    .filter((message) => message.role === "user" && answeredIds.has(message.messageId))
    .reduce((latest, message) => (message.authoredAt > latest ? message.authoredAt : latest), "");
  const merged = serverMessages.map((message) => {
    const status: Status =
      message.role === "assistant" ||
      message.interrupted ||
      answeredIds.has(message.messageId) ||
      message.authoredAt <= lastAnswered
        ? "answered"
        : "stored";
    return toLocalMessage(message, status);
  });

  const serverIds = new Set(merged.map((message) => message.messageId));
  const stillLocalOnly = current.filter((message) => message.status === "pending" && !serverIds.has(message.messageId));

  return [...merged, ...stillLocalOnly].sort((a, b) => a.authoredAt.localeCompare(b.authoredAt));
}

/** True while a user message has no reply yet. Polling for replies runs only while this holds. */
export function awaitingReply(messages: LocalMessage[]): boolean {
  return messages.some((message) => message.role === "user" && message.status !== "answered");
}

/**
 * True while the server holds a user message it has not answered. False while
 * the backend is unreachable: the client cannot observe progress then.
 */
export function replyInProgress(messages: LocalMessage[], backend: BackendStatus): boolean {
  return backend.kind !== "unreachable" && messages.some((message) => message.role === "user" && message.status === "stored");
}
