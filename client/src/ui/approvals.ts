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
  /** Replies the Session had when the outcome was recorded: the card goes once a later one is stored. */
  repliesAtOutcome?: number;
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

export function withOutcome(cards: ApprovalCardState[], id: ApprovalId, outcome: ApprovalOutcome, replies: number): ApprovalCardState[] {
  return cards.map((card) => (card.request.approvalId === id ? { ...card, outcome, repliesAtOutcome: replies, error: undefined } : card));
}

/** A new Message from the user withdraws every request of the Session still waiting (ADR 0020). */
export function withdrawSession(cards: ApprovalCardState[], sessionId: SessionId, replies: number): ApprovalCardState[] {
  return cards.map((card) =>
    card.request.sessionId === sessionId && !card.outcome
      ? {
          ...card,
          outcome: { kind: "decided", decision: { approvalId: card.request.approvalId, status: "WITHDRAWN" }, alreadyRecorded: false },
          repliesAtOutcome: replies,
        }
      : card,
  );
}

/** Drops the cards of the Session whose outcome came before the latest stored reply. */
export function dropAfterReply(cards: ApprovalCardState[], sessionId: SessionId, replies: number): ApprovalCardState[] {
  const kept = cards.filter(
    (card) => card.request.sessionId !== sessionId || card.repliesAtOutcome === undefined || card.repliesAtOutcome >= replies,
  );
  return kept.length === cards.length ? cards : kept;
}

export function withError(cards: ApprovalCardState[], id: ApprovalId, error: string): ApprovalCardState[] {
  return cards.map((card) => (card.request.approvalId === id ? { ...card, error } : card));
}

/**
 * The cards in the order they came, with the requests of one group together (ADR 0070): the task writes the model asked
 * for in one turn, shown as one card. A request alone is a group of one.
 */
export function groupCards(cards: ApprovalCardState[]): ApprovalCardState[][] {
  const groups = new Map<string, ApprovalCardState[]>();
  for (const card of cards) groups.set(card.request.group, [...(groups.get(card.request.group) ?? []), card]);
  return [...groups.values()];
}

/** The cards of a group the user has not answered yet. */
export function unanswered(group: ApprovalCardState[]): ApprovalCardState[] {
  return group.filter((card) => !card.outcome);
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
  return CHOICE_ORDER.filter((choice) => choice === "DENY" || request.offered.includes(choice));
}

export function toolKindLabel(kind: ApprovalRequest["kind"]): string {
  return kind === "LOOKUP" ? "Lookup" : "Outward Act";
}

/** A task write asks only while the turn holds outside content, and changes nothing outside this machine (ADR 0065). */
export function toolKindExplanation({ connector, kind }: Pick<ApprovalRequest, "connector" | "kind">): string {
  if (connector === "tasks") {
    return "A change to your Tasks. The assistant read outside content in this turn, so it asks first.";
  }
  return kind === "LOOKUP"
    ? "A Lookup sends the arguments below to the Connector and reads an answer back."
    : "An Outward Act changes something outside this machine.";
}

/**
 * The arguments as the Connector receives them. Indented only when parsing and writing back gives the same text, so a
 * 20-digit integer or a repeated key, which parsing would change, is shown exactly as received.
 */
export function formatArguments(raw: string): string {
  try {
    const parsed: unknown = JSON.parse(raw);
    return JSON.stringify(parsed) === raw ? JSON.stringify(parsed, null, 2) : raw;
  } catch {
    return raw;
  }
}

/** What a Disclosure says the user allowed, in the past tense. */
export const DISCLOSED_LABEL: Record<ApprovalChoice, string> = {
  ONCE: "Allowed once",
  SESSION: "Allowed for this Session",
  ALWAYS: "Allowed always",
  DENY: "Denied",
};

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
    ? "No longer waiting. It was answered or withdrawn."
    : outcome.alreadyRecorded
      ? `Already answered. ${decisionSentence(outcome.decision)}`
      : decisionSentence(outcome.decision);
}

/** Disclosures by the reply they were made for, oldest first within a reply. */
export function disclosuresByReply(disclosures: Disclosure[]): Map<MessageId, Disclosure[]> {
  const byReply = new Map<MessageId, Disclosure[]>();
  for (const disclosure of [...disclosures].sort((a, b) => a.disclosedAt.localeCompare(b.disclosedAt))) {
    if (disclosure.replyId === undefined) continue;
    byReply.set(disclosure.replyId, [...(byReply.get(disclosure.replyId) ?? []), disclosure]);
  }
  return byReply;
}
