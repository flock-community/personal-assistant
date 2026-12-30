import { describe, expect, it, vi } from "vitest";
import { answerCalendars, createCalendarData } from "./fake-calendars";
import { REPLY_DELAY_MS, answerApproval, calendar, closeSession, createStore, mailList, mailMessage, mailAssist, mailDrafts, mailAct, runMailInbox, informMailRunRow, undoInformMailRunRow, workMailList, vaultNotes, proposeMailAct, summarizeMail, checkMail, reviseMailDraft, saveMailDraft, deleteMailDraft, discussMail, removeSessionMail, eraseEverything, eraseFacts, eraseRelation, findFacts, getSession, listRelations, relationFacts, renameRelation, listSessions, modelHealth, openSession, pendingApprovals, postMessages, retryReply, switchModel } from "./fake-backend";

/**
 * The seed of the real server's test suite: the
 * same messageId posted twice stores once and returns the same sessionId.
 */
describe("postMessages idempotency", () => {
  it("stores a repeated messageId once and returns the same sessionId", () => {
    const store = createStore();
    const message = { messageId: "m1", authoredAt: "2026-09-23T10:00:00Z", text: "hi", mode: undefined, attachments: undefined };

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

describe("opening a session", () => {
  it("starts an Onboarding session with the opening message, every time it is asked", () => {
    const store = createStore();

    const first = openSession(store, true);
    expect(first.messages).toHaveLength(1);
    const opening = first.messages[0]!;
    expect(opening.text).toMatch(/^Hi, I'm Milo\./);
    expect(opening.role === "ASSISTANT" ? opening : undefined).toMatchObject({ answers: [] });
    expect(getSession(store, first.sessionId).status).toBe(200);

    expect(openSession(store, true).messages).toHaveLength(1);
  });

  it("opens an ordinary session empty", () => {
    const store = createStore();

    expect(openSession(store, false).messages).toHaveLength(0);
  });
});

describe("replies", () => {
  it("answers a message once, even when a lost ack makes the client post it again", () => {
    vi.useFakeTimers();
    try {
      const store = createStore();
      const message = { messageId: "m1", authoredAt: "2026-09-23T10:00:00Z", text: "hi", mode: undefined, attachments: undefined };

      const first = postMessages(store, { sessionId: undefined, clientGroupRef: "g", messages: [message] });
      postMessages(store, { sessionId: undefined, clientGroupRef: "g", messages: [message] });
      vi.advanceTimersByTime(REPLY_DELAY_MS);

      const sessionId = first.status === 200 ? first.body.sessionId : "";
      const session = getSession(store, sessionId);
      const replies = session.status === 200 ? session.body.messages.filter((m) => m.role === "ASSISTANT") : [];
      expect(replies).toHaveLength(1);
    } finally {
      vi.useRealTimers();
    }
  });
});

/**
 * Both messages it answers use a client-chosen authoredAt format without
 * milliseconds; the reply's authoredAt carries them. A naive string
 * comparison between the two formats does not order correctly at every
 * boundary — this pins the epoch comparison instead (ADR 0011: the reply is
 * a dated record against authoredAt, not arrival time; §2: messages is
 * ordered by authoredAt).
 */
describe("authoredAt ordering", () => {
  it("dates an assistant reply after every message it answers, and lists a session in ascending authoredAt order", () => {
    vi.useFakeTimers();
    try {
      const store = createStore();
      const messages = [
        { messageId: "m1", authoredAt: "2026-09-23T10:00:00Z", text: "a", mode: undefined, attachments: undefined },
        { messageId: "m2", authoredAt: "2026-09-23T10:00:01Z", text: "b", mode: undefined, attachments: undefined },
      ];

      const posted = postMessages(store, { sessionId: undefined, clientGroupRef: undefined, messages });
      expect(posted.status).toBe(200);
      const sessionId = posted.status === 200 ? posted.body.sessionId : "";

      vi.advanceTimersByTime(REPLY_DELAY_MS);

      const result = getSession(store, sessionId);
      expect(result.status).toBe(200);
      const session = result.status === 200 ? result.body : undefined;

      const epochs = session!.messages.map((m) => new Date(m.authoredAt).getTime());
      expect(epochs).toEqual([...epochs].sort((a, b) => a - b));

      const reply = session!.messages.find((m) => m.role === "ASSISTANT")!;
      for (const answered of session!.messages.filter((m) => m.role === "USER")) {
        expect(new Date(reply.authoredAt).getTime()).toBeGreaterThan(new Date(answered.authoredAt).getTime());
      }

      expect(new Date(session!.openedAt).getTime()).toBeLessThan(new Date(messages[0]!.authoredAt).getTime());
    } finally {
      vi.useRealTimers();
    }
  });
});

describe("listing sessions", () => {
  it("lists the Sessions the user said something in, newest first, named after the first words of the first message", () => {
    const store = createStore();
    const send = (text: string, authoredAt: string) =>
      postMessages(store, {
        sessionId: undefined,
        clientGroupRef: undefined,
        messages: [{ messageId: crypto.randomUUID(), authoredAt, text, mode: undefined, attachments: undefined }],
      });
    const older = send("Help me choose a new bike for commuting", "2026-09-23T10:00:00Z");
    const newer = send("Plan the garden", "2026-09-24T10:00:00Z");
    openSession(store, false);
    openSession(store, true);
    closeSession(store, older.status === 200 ? older.body.sessionId : "");

    const listed = listSessions(store);

    expect(listed.map(({ title, closedAt }) => ({ title, closed: closedAt !== undefined }))).toEqual([
      { title: "Plan the garden", closed: false },
      { title: "Help me choose a new", closed: true },
    ]);
    expect(listed[0]?.sessionId).toBe(newer.status === 200 ? newer.body.sessionId : "");
    expect(getSession(store, listed[0]!.sessionId).body).toMatchObject({ title: "Plan the garden" });
  });
});

describe("approvals", () => {
  const template = { connector: "Mailbox", tool: "search_messages", kind: "LOOKUP" as const, arguments: "{}", offered: ["ONCE" as const, "DENY" as const] };

  it("resumes the turn once every request of a group is answered, and makes the task writes it allowed", () => {
    vi.useFakeTimers();
    try {
      const store = createStore();
      const written: string[] = [];
      store.applyTaskWrite = (tool, args) => written.push(`${tool} ${args}`);
      const sent = postMessages(store, {
        sessionId: undefined,
        clientGroupRef: undefined,
        messages: [{ messageId: "m1", authoredAt: "2026-09-23T10:00:00Z", text: "plan", mode: undefined, attachments: undefined }],
      });
      const task = (title: string) => ({ connector: "tasks", tool: "create_task", kind: "OUTWARD_ACT" as const, arguments: JSON.stringify({ title }), offered: ["ONCE" as const, "DENY" as const] });
      store.nextApproval = [task("A"), task("B")];
      vi.advanceTimersByTime(REPLY_DELAY_MS);
      const [a, b] = pendingApprovals(store);
      expect(b!.group).toBe(a!.approvalId);

      answerApproval(store, a!.approvalId, { choice: "ONCE", reason: undefined, arguments: undefined });
      vi.advanceTimersByTime(REPLY_DELAY_MS * 2);
      expect(written).toEqual([]);
      answerApproval(store, b!.approvalId, { choice: "DENY", reason: undefined, arguments: undefined });
      vi.advanceTimersByTime(REPLY_DELAY_MS * 2);

      expect(written).toEqual(['create_task {"title":"A"}']);
      expect(store.disclosures).toEqual([]);
      expect(sent.status).toBe(200);
    } finally {
      vi.useRealTimers();
    }
  });

  it("records the first answer and returns it on a second", () => {
    vi.useFakeTimers();
    try {
      const store = createStore();
      const sent = postMessages(store, {
        sessionId: undefined,
        clientGroupRef: undefined,
        messages: [{ messageId: "m1", authoredAt: "2026-09-23T10:00:00Z", text: "hi", mode: undefined, attachments: undefined }],
      });
      store.nextApproval = template;
      vi.advanceTimersByTime(REPLY_DELAY_MS);
      expect(sent.status).toBe(200);
      const [request] = pendingApprovals(store);

      expect(answerApproval(store, request!.approvalId, { choice: "ALWAYS", reason: undefined, arguments: undefined }).status).toBe(400);
      expect(answerApproval(store, request!.approvalId, { choice: "DENY", reason: "no", arguments: undefined })).toMatchObject({ status: 200, body: { status: "DENIED", reason: "no" } });
      expect(answerApproval(store, request!.approvalId, { choice: "ONCE", reason: undefined, arguments: undefined })).toMatchObject({ status: 409, body: { status: "DENIED" } });
      expect(pendingApprovals(store)).toEqual([]);
    } finally {
      vi.useRealTimers();
    }
  });
});

describe("switching the model", () => {
  it("switches to a served model and refuses one it does not serve", () => {
    const store = createStore();

    expect(switchModel(store, { name: "gemma-4-26b-a4b-it-4bit" })).toEqual({
      status: 200,
      body: { current: "gemma-4-26b-a4b-it-4bit", available: store.models.available },
    });
    expect(switchModel(store, { name: "nope" })).toEqual({ status: 400, body: { code: "model-not-served", description: undefined } });
    expect(store.models.current).toBe("gemma-4-26b-a4b-it-4bit");
  });
});

describe("a reply refused for memory", () => {
  const shortfall = { model: "gemma", modelGb: 15, ceilingGb: 14.6, fits: ["qwen"], sizeUnknown: [], at: "2026-11-06T13:44:25Z" };
  const message = { messageId: "m1", authoredAt: "2026-09-23T10:00:00Z", text: "hi", mode: undefined, attachments: undefined };

  it("fails the next reply, reports the shortfall, and answers once on retry", () => {
    vi.useFakeTimers();
    try {
      const store = createStore();
      store.failNext = shortfall;
      const sent = postMessages(store, { sessionId: undefined, clientGroupRef: undefined, messages: [message] });
      const sessionId = sent.status === 200 ? sent.body.sessionId : "";
      vi.advanceTimersByTime(REPLY_DELAY_MS);

      expect(modelHealth(store).shortfall).toEqual(shortfall);
      expect(store.sessions.get(sessionId)?.messages).toHaveLength(1);

      expect(retryReply(store, sessionId, { answers: ["m1"] })).toEqual({ status: 200, body: { sessionId, accepted: ["m1"] } });
      retryReply(store, sessionId, { answers: ["m1"] });
      vi.advanceTimersByTime(REPLY_DELAY_MS);

      expect(store.sessions.get(sessionId)?.messages).toHaveLength(2);
      expect(modelHealth(store).shortfall).toBeUndefined();
      expect(retryReply(store, sessionId, { answers: ["m1"] }).status).toBe(409);
      expect(retryReply(store, "nope", { answers: ["m1"] }).status).toBe(404);
    } finally {
      vi.useRealTimers();
    }
  });
});

describe("calendar", () => {
  it("serves events from today on, soonest first, with an offset the client can slice", () => {
    const { events } = calendar(new Date("2026-11-06T12:00:00Z"));
    expect(events?.map((event) => event.start)).toEqual([
      "2026-11-06T09:30:00+00:00",
      "2026-11-07T14:00:00+00:00",
      "2026-11-08T10:00:00+00:00",
      "2026-11-09T00:00:00+00:00",
      "2026-11-10T17:30:00+00:00",
      "2026-11-11T12:00:00+00:00",
      "2026-11-12T07:00:00+00:00",
      "2026-11-13T19:00:00+00:00",
    ]);
  });
});

describe("calendars", () => {
  const now = new Date("2026-11-06T12:00:00Z");
  const call = (data: ReturnType<typeof createCalendarData>, method: string, url: string, body?: unknown) =>
    answerCalendars(data, method, url, body === undefined ? "" : JSON.stringify(body), now)!;

  it("starts with Personal and the read-only ICS calendar Work, and lists a range's events of both", () => {
    const data = createCalendarData(now);
    expect((call(data, "GET", "/calendars").body as { name: string }[]).map((calendar) => calendar.name)).toEqual(["Personal", "Work"]);
    const { events } = call(data, "GET", "/calendar?from=2026-11-05&to=2026-11-08").body as { events: { title: string }[] };
    expect(events.map((event) => event.title)).toEqual(["Sprint retro", "Standup", "Team lunch", "Dentist"]);
  });

  it("creates, moves and deletes an Event in a writable Calendar, and refuses one in Work", () => {
    const data = createCalendarData(now);
    const draft = { calendarId: "personal", title: "Call Mum", start: "2026-11-06T18:00", end: "2026-11-06T18:30", allDay: false };
    const created = call(data, "POST", "/calendar/events", draft);
    expect(created.body).toMatchObject({ title: "Call Mum", start: "2026-11-06T18:00:00+00:00", writable: true });
    const id = (created.body as { id: string }).id;
    expect(call(data, "PUT", `/calendar/events/${id}`, { ...draft, start: "2026-11-07", end: "2026-11-08", allDay: true }).body).toMatchObject({ start: "2026-11-07T00:00:00+00:00", allDay: true });
    expect(call(data, "PUT", `/calendar/events/${id}`, { ...draft, end: "2026-11-06T17:00" }).status).toBe(400);
    expect(call(data, "DELETE", `/calendar/events/${id}`).status).toBe(200);
    expect(call(data, "POST", "/calendar/events", { ...draft, calendarId: "ics-work" }).body).toMatchObject({ code: "read-only-calendar" });
    expect(call(data, "DELETE", "/calendar/events/e1").body).toMatchObject({ code: "read-only-calendar" });
  });

  it("keeps the last Local Calendar, and changes only the colour and switch of a Linked one", () => {
    const data = createCalendarData(now);
    expect(call(data, "DELETE", "/calendars/personal").body).toMatchObject({ code: "last-calendar" });
    expect(call(data, "DELETE", "/calendars/ics-work").body).toMatchObject({ code: "linked-calendar" });
    expect(call(data, "PUT", "/calendars/ics-work", { name: "Job" }).body).toMatchObject({ code: "linked-calendar" });
    expect(call(data, "PUT", "/calendars/ics-work", { name: "Work", colour: "#123456", assistantReads: false }).body).toMatchObject({ colour: "#123456", assistantReads: false });
    const added = call(data, "POST", "/calendars", { name: "Family", colour: "#8bd17c" }).body as { id: string };
    expect(call(data, "DELETE", "/calendars/personal").status).toBe(200);
    expect(call(data, "DELETE", `/calendars/${added.id}`).body).toMatchObject({ code: "last-calendar" });
  });

  it("adds an ICS calendar for an https address, never answering the address, and removes it with its Calendar", () => {
    const data = createCalendarData(now);
    expect(call(data, "POST", "/calendars/ics", { name: "Club", address: "http://x" }).body).toMatchObject({ code: "invalid-fields", description: "address" });
    const added = call(data, "POST", "/calendars/ics", { name: "Club", address: "https://x/basic.ics" }).body as { id: string };
    expect(added).toEqual({ id: added.id, name: "Club" });
    expect(call(data, "GET", "/calendars").body).toContainEqual(expect.objectContaining({ id: added.id, extension: "ics", writable: false }));
    expect(call(data, "DELETE", `/calendars/ics/${added.id}`).status).toBe(200);
    expect(call(data, "GET", "/calendars/ics").body).toEqual([{ id: "ics-work", name: "Work" }]);
  });
});

describe("erasing Facts", () => {
  it("finds the user messages that share a word with the request, and erases only those it holds", () => {
    const store = createStore();
    const message = (messageId: string, text: string) => ({ messageId, authoredAt: "2026-09-23T10:00:00Z", text, mode: undefined, attachments: undefined });
    postMessages(store, { sessionId: undefined, clientGroupRef: undefined, messages: [message("m1", "Mary lives in Lisbon"), message("m2", "I bike to work")] });

    expect(findFacts(store, "what I said about Mary").map((fact) => fact.factId)).toEqual(["m1"]);
    expect(eraseFacts(store, ["m1", "m1", "nope"])).toEqual({ erased: ["m1"] });
    expect(findFacts(store, "Mary")).toEqual([]);
  });
});

describe("Erase Everything", () => {
  it("erases nothing without ERASE, and with it every Session, Fact and person while the tools always allowed stay", () => {
    const store = createStore();
    const message = (id: string, text: string) => ({ messageId: id, authoredAt: "2026-09-23T10:00:00Z", text, mode: undefined, attachments: undefined });
    postMessages(store, { sessionId: undefined, clientGroupRef: undefined, messages: [message("m1", "Mary lives in Lisbon")] });
    const standing = [...store.standing];

    expect(eraseEverything(store, "erase").status).toBe(400);
    expect(listSessions(store)).toHaveLength(1);

    const erased = eraseEverything(store, "ERASE");
    expect(erased.status).toBe(200);
    expect(erased.body).toMatchObject({ sessions: 1, messages: 1, relations: 2 });
    expect(listSessions(store)).toEqual([]);
    expect(findFacts(store, "Mary")).toEqual([]);
    expect(listRelations(store)).toEqual([]);
    expect(store.standing).toEqual(standing);

    // The Message is gone, so the same id is a new Message, as on the real backend.
    postMessages(store, { sessionId: undefined, clientGroupRef: undefined, messages: [message("m1", "Mary lives in Lisbon")] });
    expect(listSessions(store)).toHaveLength(1);
  });
});

describe("the People view's Relations", () => {
  it("lists the seeded people with their links, renames, undoes a link and erases only what was shown", () => {
    const store = createStore();
    expect(listRelations(store).map((r) => [r.name, r.facts, r.links.map((l) => l.name)])).toEqual([
      ["Al", 1, ["Alice"]],
      ["Alice", 2, ["Al"]],
    ]);

    expect(renameRelation(store, "r-al", "alice").status).toBe(409);
    expect(renameRelation(store, "r-al", "Albert")).toEqual({ status: 200, body: { relationId: "r-al", name: "Albert" } });

    const held = relationFacts(store, "r-alice");
    if (held.status !== 200) throw new Error("Alice is held");
    expect(held.body.map((f) => f.factId)).toEqual(["rf-2", "rf-3", "rf-4"]);
    expect(eraseRelation(store, "r-alice", ["rf-2"]).status).toBe(409);

    expect(eraseFacts(store, ["rf-4"])).toEqual({ erased: ["rf-4"] });
    expect(listRelations(store).every((r) => r.links.length === 0)).toBe(true);
    expect(eraseRelation(store, "r-alice", ["rf-2", "rf-3"])).toEqual({ status: 200, body: { erased: ["rf-2", "rf-3"] } });
    expect(listRelations(store).map((r) => r.name)).toEqual(["Albert"]);
    expect(relationFacts(store, "r-alice").status).toBe(404);
  });
});

describe("mail", () => {
  it("lists the inbox and folders by label, and searches by word", () => {
    expect(mailList("in:inbox").messages.map((m) => m.id)).toEqual(["m1", "m2", "m3", "m4", "m6"]);
    expect(mailList('label:"Houses"').messages.map((m) => m.id)).toEqual(["m1", "m6"]);
    expect(mailList("is:starred").messages.map((m) => m.id)).toEqual(["m3"]);
    expect(mailList("passport").messages.map((m) => m.id)).toEqual(["m2"]);
  });
  it("pages a big mailbox by 25 and says when the 200 most recent are all it reads", () => {
    const first = mailList("many");
    expect([first.messages.length, first.next, first.capped]).toEqual([25, "25", false]);
    const last = mailList("many", "175");
    expect([last.messages[24]!.id, last.next, last.capped]).toEqual(["big-200", undefined, true]);
  });
  it("has a second account only when asked, which lists its inbox in pages, is searched, and refuses a term it does not take", () => {
    const store = createStore();
    const first = workMailList("in:inbox");
    const id = "mail-work_1-fake";

    expect(first.body).toMatchObject({ messages: expect.arrayContaining([expect.objectContaining({ id })]), next: "25" });
    expect(workMailList("in:inbox", "25").body).toMatchObject({ next: undefined });
    expect(workMailList("planning").body).toMatchObject({ messages: [{ id }], next: undefined });
    expect(workMailList("in:sent").body).toMatchObject({ messages: [] });
    expect(workMailList("has:attachment")).toMatchObject({ status: 400, body: { code: "mail-search-refused" } });
    expect(mailMessage(id, store)).toBeUndefined();
    expect(mailMessage(id, { ...store, secondMailAccount: true })?.account).toBe("mail-work");
  });
  it("reads one mail and nothing for an unknown id", () => {
    expect(mailMessage("m2")?.subject).toBe("Your appointment for a new passport");
    expect(mailMessage("m2")).not.toHaveProperty("labels");
    expect(mailMessage("nope")).toBeUndefined();
  });
  it("stores a summary, a verdict and a draft per mail, and a revision names the instruction and stays unstored", () => {
    const store = createStore();
    expect(mailAssist(store, "m1")).toEqual({ summary: undefined, verdict: undefined, draft: undefined });

    expect(summarizeMail(store, "m1").status).toBe(200);
    expect(checkMail(store, "m4").body).toMatchObject({ spamOrPhishing: true, auth: "fail" });
    const revision = reviseMailDraft(store, "m1", { current: "Yes.", instruction: "warmer" });
    expect(revision.status === 200 && revision.body.body).toContain("warmer");
    expect(mailAssist(store, "m1").draft).toBeUndefined();
    expect(saveMailDraft(store, "m1", "Dear Anna").status).toBe(200);

    expect(mailAssist(store, "m1").summary).toContain("Anna de Vries");
    expect(mailAssist(store, "m1").draft?.body).toBe("Dear Anna");
    deleteMailDraft(store, "m1");
    expect(mailAssist(store, "m1").draft).toBeUndefined();
    expect(mailAssist(store, "m1").summary).toBeDefined();
    expect(summarizeMail(store, "nope").status).toBe(404);
  });
  it("lists the mails with a draft, newest save first, and one Gmail does not return with its draft", () => {
    const store = createStore();
    saveMailDraft(store, "m1", "First");
    saveMailDraft(store, "m2", "Second  reply");
    saveMailDraft(store, "m1", "Edited");
    store.mailAssist.set("gone", { ...mailAssist(store, "gone"), draft: { body: "Old", keptUntil: "2026-12-01T00:00:00Z" } });
    summarizeMail(store, "m3");

    const listed = mailDrafts(store).messages;

    expect(listed.map((hit) => [hit.id, hit.snippet])).toEqual([["gone", "Old"], ["m1", "Edited"], ["m2", "Second reply"]]);
    expect(listed[0]).toMatchObject({ from: "", subject: "Gmail did not return this mail" });
    expect(listed[1]!.subject).toBe(mailMessage("m1")!.subject);
  });
  it("refuses a new draft past the cap and keeps replacing one that exists", () => {
    const store = createStore();
    store.harness.mailAssist!.draft = { cap: 1, ttlDays: 60 };

    expect(saveMailDraft(store, "m1", "a").status).toBe(200);
    expect(saveMailDraft(store, "m2", "b")).toEqual({ status: 409, body: { code: "drafts-full", description: undefined } });
    expect(saveMailDraft(store, "m1", "c").status).toBe(200);
  });
  it("asks for an Approval on archive, offers always only for a checked mail without flags, and refuses a choice it did not offer", () => {
    const store = createStore();

    expect(mailAct(store, "m1", "archive")).toEqual({
      status: 200,
      body: { status: "APPROVAL_NEEDED", connector: "gmail", tool: "archive_message", arguments: '{"message_id":"m1"}', offered: ["ONCE", "DENY"], alwaysWithheld: "UNCHECKED" },
    });
    expect(mailAct(store, "m1", "archive", "ALWAYS")).toMatchObject({ status: 400, body: { code: "approval-choice-not-offered" } });
    checkMail(store, "m4");
    expect(mailAct(store, "m4", "archive").body).toMatchObject({ offered: ["ONCE", "DENY"], alwaysWithheld: "FLAGGED" });
    checkMail(store, "m2");
    expect(mailAct(store, "m2", "archive").body).toMatchObject({ offered: ["ONCE", "ALWAYS", "DENY"], alwaysWithheld: undefined });
    expect(store.disclosures).toEqual([]);
    expect(mailMessage("m2", store)?.inInbox).toBe(true);
  });
  it("archives on an answer, writes a Disclosure without a Session, and an always for the button covers the next archive only", () => {
    const store = createStore();
    checkMail(store, "m2");
    checkMail(store, "m3");

    expect(mailAct(store, "m1", "archive", "DENY").body).toMatchObject({ status: "DENIED" });
    expect(mailList("in:inbox", undefined, store).messages.map((m) => m.id)).toEqual(["m1", "m2", "m3", "m4", "m6"]);
    expect(mailAct(store, "m2", "archive", "ALWAYS").body).toMatchObject({ status: "DONE" });
    expect(mailList("in:inbox", undefined, store).messages.map((m) => m.id)).toEqual(["m1", "m3", "m4", "m6"]);
    expect(mailList("passport", undefined, store).messages.map((m) => m.id)).toEqual(["m2"]);
    expect(mailMessage("m2", store)).toMatchObject({ inInbox: false, archived: true });
    expect(mailMessage("m1", store)).toMatchObject({ inInbox: true, archived: false });
    expect(store.disclosures[0]).toMatchObject({ sessionId: undefined, replyId: undefined, connector: "gmail", tool: "archive_message", choice: "ALWAYS" });
    expect(store.standing).toMatchObject([{ connector: "gmail", tool: "archive_message", origin: "BUTTON" }]);
    expect(mailAct(store, "m3", "archive").body).toMatchObject({ status: "DONE" });
    expect(mailAct(store, "m1", "archive").body).toMatchObject({ status: "APPROVAL_NEEDED" });
    expect(mailAct(store, "m2", "unarchive").body).toMatchObject({ status: "APPROVAL_NEEDED", tool: "unarchive_message" });
    expect(mailAct(store, "m2", "unarchive", "ONCE").body).toMatchObject({ status: "DONE" });
    expect(mailList("in:inbox", undefined, store).messages.map((m) => m.id)).toEqual(["m1", "m2", "m4", "m6"]);
    expect(store.disclosures).toHaveLength(3);
    expect(mailAct(store, "nope", "archive").status).toBe(424);
  });
  it("reports a mail as spam on an answer of ONCE only, for every mail, writes a Disclosure, keeps no grant, and Not spam moves it back", () => {
    const store = createStore();
    checkMail(store, "m2");
    runMailInbox(store);

    for (const id of ["m1", "m2", "m4"]) {
      expect(mailAct(store, id, "spam").body).toMatchObject({ status: "APPROVAL_NEEDED", tool: "report_spam", offered: ["ONCE", "DENY"], alwaysWithheld: "NEVER" });
    }
    expect(mailAct(store, "m2", "spam", "ALWAYS")).toMatchObject({ status: 400, body: { code: "approval-choice-not-offered" } });
    expect(mailAct(store, "m2", "spam", "DENY").body).toMatchObject({ status: "DENIED" });
    expect(store.disclosures).toEqual([]);
    expect(mailAct(store, "m2", "spam", "ONCE").body).toMatchObject({ status: "DONE" });

    expect(store.disclosures[0]).toMatchObject({ tool: "report_spam", choice: "ONCE", sessionId: undefined });
    expect(store.standing).toEqual([]);
    expect(mailMessage("m2", store)).toMatchObject({ inInbox: false, archived: false, inSpam: true });
    expect(mailList("in:inbox", undefined, store).messages.map((m) => m.id)).not.toContain("m2");
    expect(mailList("in:spam", undefined, store).messages.map((m) => m.id)).toEqual(["m2", "m5"]);
    expect(store.mailRun?.rows.find((r) => r.mailId === "m2")).toMatchObject({ closed: "SPAM" });
    expect(store.mailRun?.open).toBe(4);

    expect(mailAct(store, "m2", "unspam").body).toMatchObject({ status: "APPROVAL_NEEDED", tool: "unreport_spam", offered: ["ONCE", "DENY"] });
    expect(mailAct(store, "m2", "unspam", "ONCE").body).toMatchObject({ status: "DONE" });
    expect(mailMessage("m2", store)).toMatchObject({ inInbox: true, inSpam: false });
    expect(store.mailRun?.rows.find((r) => r.mailId === "m2")?.closed).toBeUndefined();
    const written = store.disclosures.length;
    expect(mailAct(store, "m1", "unspam")).toMatchObject({ status: 409, body: { code: "mail-not-in-spam" } });
    expect(mailAct(store, "m1", "unspam", "ONCE")).toMatchObject({ status: 409, body: { code: "mail-not-in-spam" } });
    expect(store.disclosures).toHaveLength(written);
  });
  it("proposes one act for a mail, checks an unchecked mail first, and proposes nothing for a flagged mail", () => {
    const store = createStore();

    expect(proposeMailAct(store, "m2")).toMatchObject({ status: 200, body: { act: "ARCHIVE" } });
    expect(mailAssist(store, "m2")).toMatchObject({ proposal: { act: "ARCHIVE" }, verdict: { spamOrPhishing: false } });
    expect(proposeMailAct(store, "m4")).toMatchObject({ status: 409, body: { code: "mail-flagged" } });
    expect(mailAssist(store, "m4")).toMatchObject({ proposal: undefined, verdict: { spamOrPhishing: true } });
    expect(proposeMailAct(store, "nope").status).toBe(404);
  });
  it("opens a Session on a mail, left out of the list until the user writes, and removes the mail once asked", () => {
    const store = createStore();

    const discussed = discussMail(store, "m1");

    expect(discussed.status === 200 && discussed.body.mail).toEqual({ mailId: "m1" });
    const sessionId = discussed.status === 200 ? discussed.body.sessionId : "";
    expect(listSessions(store)).toEqual([]);
    expect(removeSessionMail(store, sessionId).body).toMatchObject({ mail: { mailId: undefined } });
    expect(discussMail(store, "nope").status).toBe(404);
    const atWork = discussMail({ ...store, secondMailAccount: true }, "mail-work_1-fake");
    expect(atWork.status === 200 && atWork.body.messages[0]).toMatchObject({ text: expect.stringContaining("your mail account work") });
    expect(removeSessionMail(store, openSession(store, false).sessionId).status).toBe(404);
  });
});

describe("Inform in the fake backend", () => {
  const request = { note: "Projects/Kerkstraat.md", text: "Viewing at 14:00.", choice: "ONCE" as const };

  it("refuses a row whose proposals do not include Inform, and text the note already holds, as the real backend does", () => {
    const store = createStore();
    runMailInbox(store);
    // m2 is a clean row whose proposals are Waiting-for, Task and Archive.
    expect(informMailRunRow(store, "m2", request)).toMatchObject({ status: 409, body: { code: "mail-inform-refused" } });

    expect(informMailRunRow(store, "m6", request).body).toMatchObject({ status: "DONE" });
    const notes = vaultNotes(store);
    const held = notes.get("Projects/Kerkstraat.md")!;
    notes.set("Projects/Kerkstraat.md", `${held}${held}`); // the text twice: Undo cannot take it out
    expect(undoInformMailRunRow(store, "m6", "ONCE").body).toMatchObject({ status: "STAYS" });

    expect(informMailRunRow(store, "m6", request)).toMatchObject({ status: 409, body: { code: "mail-inform-refused" } });
    expect(notes.get("Projects/Kerkstraat.md")).toBe(`${held}${held}`);
  });
});
