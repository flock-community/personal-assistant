/**
 * The Approval prompts and Disclosures as the Session shows them (ADR 0020). Pure, like messages.ts, so it is testable
 * without React.
 */

import type { ApprovalChoice, ApprovalDecision, ApprovalId, ApprovalRequest, Disclosure, MessageId, SessionId } from "../capture/port";

export type ApprovalOutcome =
  | { kind: "decided"; decision: ApprovalDecision; alreadyRecorded: boolean }
  /** The request left the pending list without this device answering it. The recorded answer is not readable from here. */
  | { kind: "settled-elsewhere" };

export interface ApprovalCardState {
  request: ApprovalRequest;
  /** Epoch ms the device first saw the request. */
  addedAt: number;
  outcome?: ApprovalOutcome;
  /** Why the last answer did not go through. The card stays open. */
  error?: string;
}

/**
 * Folds the backend's pending list into the cards. A request not on screen yet gets a card. A card without an outcome
 * that is missing from the list was answered elsewhere, unless the device saw it after the list was fetched.
 */
export function mergePending(
  cards: ApprovalCardState[],
  pending: ApprovalRequest[],
  fetchedAt: number,
  now: number,
): ApprovalCardState[] {
  const pendingIds = new Set(pending.map((request) => request.approvalId));
  const known = new Set(cards.map((card) => card.request.approvalId));
  const settled = cards.map((card): ApprovalCardState =>
    !card.outcome && !pendingIds.has(card.request.approvalId) && card.addedAt < fetchedAt
      ? { ...card, outcome: { kind: "settled-elsewhere" } }
      : card,
  );
  const added = pending.filter((request) => !known.has(request.approvalId)).map((request) => ({ request, addedAt: now }));
  return [...settled, ...added];
}

/** An APPROVAL_NEEDED event: a card for the request, once. */
export function addRequest(cards: ApprovalCardState[], request: ApprovalRequest, now: number): ApprovalCardState[] {
  return cards.some((card) => card.request.approvalId === request.approvalId) ? cards : [...cards, { request, addedAt: now }];
}

export function withOutcome(cards: ApprovalCardState[], id: ApprovalId, outcome: ApprovalOutcome): ApprovalCardState[] {
  return cards.map((card) => (card.request.approvalId === id ? { ...card, outcome, error: undefined } : card));
}

export function withError(cards: ApprovalCardState[], id: ApprovalId, error: string): ApprovalCardState[] {
  return cards.map((card) => (card.request.approvalId === id ? { ...card, error } : card));
}

/** Requests still waiting for an answer in a Session other than the one on screen. */
export function waitingElsewhere(cards: ApprovalCardState[], sessionId: SessionId | undefined): ApprovalCardState[] {
  return cards.filter((card) => !card.outcome && card.request.sessionId !== sessionId);
}

const CHOICE_ORDER: ApprovalChoice[] = ["ONCE", "SESSION", "ALWAYS", "DENY"];

export const CHOICE_LABEL: Record<ApprovalChoice, string> = {
  ONCE: "Allow once",
  SESSION: "Allow for this Session",
  ALWAYS: "Always allow",
  DENY: "Deny",
};

/** Only what the tool offers, in a fixed order, so the buttons do not move between prompts. */
export function offeredChoices(request: ApprovalRequest): ApprovalChoice[] {
  return CHOICE_ORDER.filter((choice) => request.offered.includes(choice));
}

export function toolKindLabel(kind: ApprovalRequest["kind"]): string {
  return kind === "LOOKUP" ? "Lookup" : "Outward Act";
}

export function toolKindExplanation(kind: ApprovalRequest["kind"]): string {
  return kind === "LOOKUP"
    ? "A Lookup sends the arguments below to the Connector and reads an answer back."
    : "An Outward Act changes something outside this machine.";
}

/** The arguments pretty-printed, never shortened. Text that is not JSON is shown as it is. */
export function formatArguments(raw: string): string {
  try {
    return JSON.stringify(JSON.parse(raw), null, 2);
  } catch {
    return raw;
  }
}

const ALLOWED_SENTENCE: Record<ApprovalChoice, string> = {
  ONCE: "Allowed once.",
  SESSION: "Allowed for this Session.",
  ALWAYS: "Always allowed. Revoke it in Privacy Status.",
  DENY: "Denied.",
};

export function decisionSentence(decision: ApprovalDecision): string {
  switch (decision.status) {
    case "ALLOWED":
      return decision.choice === undefined ? "Allowed." : ALLOWED_SENTENCE[decision.choice];
    case "DENIED":
      return decision.reason ? `Denied. Reason: ${decision.reason}` : "Denied.";
    case "WITHDRAWN":
      return "Withdrawn. A new Message from you ended the request before it was answered.";
    case "PENDING":
      return "Waiting for an answer.";
  }
}

export function outcomeSentence(outcome: ApprovalOutcome): string {
  return outcome.kind === "settled-elsewhere"
    ? "Answered or withdrawn on another device."
    : outcome.alreadyRecorded
      ? `Already answered. ${decisionSentence(outcome.decision)}`
      : decisionSentence(outcome.decision);
}

/** Disclosures by the reply they were made for, oldest first within a reply. */
export function disclosuresByReply(disclosures: Disclosure[]): Map<MessageId, Disclosure[]> {
  const byReply = new Map<MessageId, Disclosure[]>();
  for (const disclosure of [...disclosures].sort((a, b) => a.disclosedAt.localeCompare(b.disclosedAt))) {
    byReply.set(disclosure.replyId, [...(byReply.get(disclosure.replyId) ?? []), disclosure]);
  }
  return byReply;
}
