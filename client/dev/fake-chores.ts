import type { Chore, ChoreRequest, ChorePlaces, Message, Problem } from "../src/generated/model/index.ts";

/** Look into this (ADR 0100). Each read of a running Chore moves it on one note or mail; the fourth finishes it. */
interface ChoreStore {
  sessions: Map<string, { messages: Message[] }>;
  chores: Chore[];
  harness: { chore?: { enabled?: boolean } };
  secondMailAccount?: boolean;
}

const TO_READ = 3;

export function chorePlaces(store: ChoreStore): ChorePlaces {
  return {
    on: Boolean(store.harness.chore?.enabled),
    notes: true,
    accounts: [{ id: "gmail", name: "Gmail" }, ...(store.secondMailAccount ? [{ id: "mail-work", name: "work" }] : [])],
  };
}

export function startChore(
  store: ChoreStore,
  body: ChoreRequest,
  openSession: () => string,
): { status: 202; body: Chore } | { status: 400 | 404 | 409; body: Problem } {
  if (!store.harness.chore?.enabled)
    return { status: 409, body: { code: "chore-off", description: "Look into this is switched off." } };
  const known = chorePlaces(store).accounts.map((account) => account.id);
  const question = body.question.trim();
  if (!question || (!body.notes && body.accounts.length === 0) || body.accounts.some((id) => !known.includes(id)))
    return { status: 400, body: { code: "invalid-fields", description: undefined } };
  if (body.sessionId && !store.sessions.has(body.sessionId))
    return { status: 404, body: { code: "unknown-session", description: undefined } };
  const chore: Chore = {
    ...body,
    question,
    id: crypto.randomUUID(),
    sessionId: body.sessionId ?? openSession(),
    replyId: crypto.randomUUID(),
    state: "WAITING",
    searches: [],
    read: 0,
    toRead: 0,
    now: "Choosing searches",
    waiting: undefined,
    startedAt: new Date().toISOString(),
    endedAt: undefined,
  };
  store.chores.push(chore);
  return { status: 202, body: chore };
}

export function listChores(store: ChoreStore, sessionId: string): Chore[] {
  const chores = store.chores.filter((chore) => chore.sessionId === sessionId);
  for (const chore of chores) {
    if (chore.endedAt) continue;
    if (chore.state === "WAITING")
      Object.assign(chore, { state: "WORKING", searches: ["kitchen", "worktop"], toRead: TO_READ, now: 'Reading "Kitchen quote"' });
    else if (++chore.read === TO_READ) end(store, chore, "FINISHED");
  }
  return chores;
}

export function stopChore(store: ChoreStore, id: string): Chore | undefined {
  const chore = store.chores.find((each) => each.id === id);
  if (chore && !chore.endedAt) end(store, chore, "STOPPED");
  return chore;
}

function end(store: ChoreStore, chore: Chore, state: Chore["state"]) {
  const endedAt = new Date().toISOString();
  Object.assign(chore, { state, now: undefined, endedAt });
  store.sessions.get(chore.sessionId)?.messages.push({
    role: "ASSISTANT",
    messageId: chore.replyId,
    authoredAt: endedAt,
    text:
      state === "STOPPED"
        ? "You stopped this before I had an answer."
        : `You asked: ${chore.question}\n\nYou chose the oak worktop.\n\n- Oak worktop: "we go for the oak one" ([mail from Peter, 12 November 2026](#/mail/kitchen-quote))\n\nFound 3, read 3.`,
    answers: [],
    recalled: [],
    links: [],
  });
}
