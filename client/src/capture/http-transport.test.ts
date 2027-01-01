import { afterEach, describe, expect, it, vi } from "vitest";
import { BackendRejected, ServerFailed, Unreachable } from "./port";
import { httpTransport, onBackendAnswer } from "./http-transport";

const batch = {
  messages: [{ messageId: "a", authoredAt: "2026-09-23T10:00:00Z", text: "hi" }],
};

/** A JSON body as it is given to fetch, and the JSON of one. */
const written = (body: unknown) => new TextEncoder().encode(JSON.stringify(body));
const read = (body: unknown) => JSON.parse(new TextDecoder().decode(body as Uint8Array));

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("httpTransport", () => {
  it("throws Unreachable when fetch rejects with a network error", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockRejectedValue(new TypeError("Failed to fetch")),
    );

    await expect(httpTransport().postMessages(batch)).rejects.toBeInstanceOf(Unreachable);
  });

  it("throws Unreachable when fetch aborts, e.g. a timeout", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockRejectedValue(new DOMException("The operation was aborted.", "AbortError")),
    );

    await expect(httpTransport().postMessages(batch)).rejects.toBeInstanceOf(Unreachable);
  });

  it("throws Unreachable on a 5xx, e.g. a proxy in front of a sleeping backend", async () => {
    vi.stubGlobal("fetch", vi.fn().mockResolvedValue(new Response("Bad Gateway", { status: 502 })));

    await expect(httpTransport().postMessages(batch)).rejects.toBeInstanceOf(Unreachable);
    await expect(httpTransport().getSession("s1")).rejects.toBeInstanceOf(Unreachable);
  });

  it("tells a 500 the backend answered with a body from the empty 500 of a proxy that cannot reach it", async () => {
    vi.stubGlobal("fetch", vi.fn().mockImplementation(async () => new Response("store error", { status: 500 })));
    await expect(httpTransport().listFeatures()).rejects.toBeInstanceOf(ServerFailed);

    vi.stubGlobal("fetch", vi.fn().mockImplementation(async () => new Response("", { status: 500 })));
    const failure = httpTransport().listFeatures();
    await expect(failure).rejects.toBeInstanceOf(Unreachable);
    await expect(failure).rejects.not.toBeInstanceOf(ServerFailed);
  });

  it("tells the listener of an answer, a refusal too, and not of a proxy's 502 or a page that is not the backend's", async () => {
    const heard = vi.fn();
    const stop = onBackendAnswer(heard);
    const answer = (body: string, status: number) => vi.stubGlobal("fetch", vi.fn().mockImplementation(async () => new Response(body, { status })));

    answer("Bad Gateway", 502);
    await expect(httpTransport().getSession("s1")).rejects.toBeInstanceOf(Unreachable);
    answer("<!doctype html>", 200);
    await expect(httpTransport().listSessions()).rejects.toBeInstanceOf(BackendRejected);
    expect(heard).not.toHaveBeenCalled();

    answer("[]", 200);
    await httpTransport().listSessions();
    answer(JSON.stringify({ code: "session-not-found" }), 404);
    await expect(httpTransport().getSession("s1")).rejects.toMatchObject({ code: "session-not-found" });
    expect(heard).toHaveBeenCalledTimes(2);

    stop();
    answer("[]", 200);
    await httpTransport().listSessions();
    expect(heard).toHaveBeenCalledTimes(2);
  });

  it("throws BackendRejected on the model's 503 model-unavailable, and Unreachable on any other 503", async () => {
    vi.stubGlobal("fetch", vi.fn().mockImplementation(async () => new Response(JSON.stringify({ code: "model-unavailable" }), { status: 503 })));
    await expect(httpTransport().summarizeMail("m1")).rejects.toMatchObject({ code: "model-unavailable" });

    vi.stubGlobal("fetch", vi.fn().mockImplementation(async () => new Response("Service Unavailable", { status: 503 })));
    await expect(httpTransport().summarizeMail("m1")).rejects.toBeInstanceOf(Unreachable);
    await expect(httpTransport().postMessages(batch)).rejects.toBeInstanceOf(Unreachable);
  });

  it("passes on every 5xx the backend answers with a Problem", async () => {
    const answers = (status: number, code: string) =>
      vi.stubGlobal("fetch", vi.fn().mockImplementation(async () => new Response(JSON.stringify({ code }), { status })));

    answers(500, "mail-run-undo-failed");
    await expect(httpTransport().undoMailRunRow("m1")).rejects.toMatchObject({ code: "mail-run-undo-failed" });
    answers(503, "models-unavailable");
    await expect(httpTransport().switchModel("qwen")).rejects.toMatchObject({ code: "models-unavailable" });
  });

  it("throws BackendRejected on an answer the contract does not declare for the Session calls", async () => {
    vi.stubGlobal("fetch", vi.fn().mockImplementation(async () => new Response("Payload Too Large", { status: 413 })));

    const transport = httpTransport();
    for (const call of [transport.postMessages(batch), transport.openSession(false), transport.getSession("s1"), transport.closeSession("s1")]) {
      await expect(call).rejects.toMatchObject({ code: "unexpected-response" });
    }
  });

  it("throws BackendRejected, not Unreachable, on a 400 from a backend that answered", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(
        new Response(JSON.stringify({ code: "unknown-session" }), { status: 400 }),
      ),
    );

    const failure = httpTransport().postMessages(batch);

    await expect(failure).rejects.toBeInstanceOf(BackendRejected);
    await expect(failure).rejects.not.toBeInstanceOf(Unreachable);
  });

  it("throws BackendRejected when a backend without the endpoint answers 404", async () => {
    vi.stubGlobal("fetch", vi.fn().mockImplementation(async () => new Response(JSON.stringify({ status: 404 }), { status: 404 })));

    await expect(httpTransport().getAudit()).rejects.toBeInstanceOf(BackendRejected);
    await expect(httpTransport().getNotebook()).rejects.toBeInstanceOf(BackendRejected);
  });

  it("throws BackendRejected when the answer is not JSON, e.g. a dev server that does not proxy the route", async () => {
    vi.stubGlobal("fetch", vi.fn().mockImplementation(async () => new Response("<!doctype html>", { status: 200 })));

    await expect(httpTransport().getAudit()).rejects.toBeInstanceOf(BackendRejected);
    await expect(httpTransport().getNotebook()).rejects.toBeInstanceOf(BackendRejected);
  });

  it("sends the mode the user sent a message in", async () => {
    const fetch = vi.fn().mockResolvedValue(new Response(JSON.stringify({ sessionId: "s1", accepted: ["a"] }), { status: 200 }));
    vi.stubGlobal("fetch", fetch);

    await httpTransport().postMessages({ messages: [{ ...batch.messages[0]!, mode: "DECIDE" }] });

    expect(read(fetch.mock.calls[0]![1].body).messages[0].mode).toBe("DECIDE");
  });

  it("names each attachment by its id and sends no role", async () => {
    const fetch = vi.fn().mockResolvedValue(new Response(JSON.stringify({ sessionId: "s1", accepted: ["a"] }), { status: 200 }));
    vi.stubGlobal("fetch", fetch);
    const attachment = { attachmentId: "f1", name: "cat.png", mediaType: "image/png", size: 3, blob: new Blob(["png"]) };

    await httpTransport().postMessages({ messages: [{ ...batch.messages[0]!, attachments: [attachment] }] });

    expect(read(fetch.mock.calls[0]![1].body).messages[0]).toEqual({
      messageId: "a",
      authoredAt: "2026-09-23T10:00:00Z",
      text: "hi",
      attachments: [{ attachmentId: "f1" }],
    });
  });

  it("maps a 200 receipt to the port's Receipt shape", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(
        new Response(
          JSON.stringify({ sessionId: "s1", accepted: ["a"] }),
          { status: 200 },
        ),
      ),
    );

    await expect(httpTransport().postMessages(batch)).resolves.toEqual({
      sessionId: "s1",
      accepted: ["a"],
    });
  });

  it("splits a session's messages into user and assistant messages by role", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(
        new Response(
          JSON.stringify({
            sessionId: "s1",
            openedAt: "2026-09-23T09:00:00Z",
            messages: [
              { role: "USER", messageId: "a", authoredAt: "2026-09-23T09:00:00Z", text: "hi", mode: "PLAN" },
              {
                role: "ASSISTANT",
                messageId: "b",
                authoredAt: "2026-09-23T09:00:05Z",
                text: "hello",
                answers: ["a"],
              },
            ],
          }),
          { status: 200 },
        ),
      ),
    );

    const session = await httpTransport().getSession("s1");

    expect(session.messages).toEqual([
      { messageId: "a", authoredAt: "2026-09-23T09:00:00Z", text: "hi", role: "user", mode: "PLAN" },
      {
        messageId: "b",
        authoredAt: "2026-09-23T09:00:05Z",
        text: "hello",
        role: "assistant",
        answers: ["a"],
      },
    ]);
  });

  it("requests the session by its bare id, not a JSON-quoted one", async () => {
    const fetchMock = vi.fn().mockResolvedValue(
      new Response(
        JSON.stringify({ sessionId: "s1", openedAt: "2026-09-23T09:00:00Z", messages: [] }),
        { status: 200 },
      ),
    );
    vi.stubGlobal("fetch", fetchMock);

    await httpTransport().getSession("s1");

    const [url] = fetchMock.mock.calls[0] as [string];
    expect(url).toBe("/sessions/s1");
  });

  it("opens an Onboarding session with POST /sessions and maps the opening message", async () => {
    const fetchMock = vi.fn().mockResolvedValue(
      new Response(
        JSON.stringify({
          sessionId: "s1",
          openedAt: "2026-09-24T09:00:00Z",
          messages: [
            { role: "ASSISTANT", messageId: "o", authoredAt: "2026-09-24T09:00:00Z", text: "Hi, I'm Milo.", answers: [] },
          ],
        }),
        { status: 200 },
      ),
    );
    vi.stubGlobal("fetch", fetchMock);

    const session = await httpTransport().openSession(true);

    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe("/sessions");
    expect(init.method).toBe("POST");
    expect(read(init.body)).toEqual({ onboarding: true });
    expect(session.sessionId).toBe("s1");
    expect(session.messages).toEqual([
      { messageId: "o", authoredAt: "2026-09-24T09:00:00Z", text: "Hi, I'm Milo.", role: "assistant", answers: [] },
    ]);
  });

  it("throws Unreachable when opening a session hits a 5xx", async () => {
    vi.stubGlobal("fetch", vi.fn().mockResolvedValue(new Response("Bad Gateway", { status: 502 })));

    await expect(httpTransport().openSession(false)).rejects.toBeInstanceOf(Unreachable);
  });

  it("throws BackendRejected on a 404 session lookup", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(
        new Response(JSON.stringify({ code: "not-found" }), { status: 404 }),
      ),
    );

    await expect(httpTransport().getSession("missing")).rejects.toBeInstanceOf(BackendRejected);
  });

  it("lists the sessions with GET /sessions, and carries a session's title and last activity", async () => {
    const listed = [{ sessionId: "s2", openedAt: "2026-09-25T09:00:00Z", title: "Choosing a bike", thread: "Bikes", lastActivityAt: "2026-09-25T10:00:00Z" }];
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(new Response(JSON.stringify(listed), { status: 200 }))
      .mockResolvedValueOnce(new Response(JSON.stringify({ ...listed[0], messages: [] }), { status: 200 }));
    vi.stubGlobal("fetch", fetchMock);

    expect(await httpTransport().listSessions()).toEqual(listed);
    expect(fetchMock.mock.calls[0]).toEqual(["/sessions", expect.objectContaining({ method: "GET" })]);
    expect((await httpTransport().getSession("s2")).title).toBe("Choosing a bike");
  });

  it("throws BackendRejected when a backend without the session list answers 404", async () => {
    vi.stubGlobal("fetch", vi.fn().mockResolvedValue(new Response("", { status: 404 })));

    await expect(httpTransport().listSessions()).rejects.toBeInstanceOf(BackendRejected);
  });

  it("lists the models with GET /models, and no current model", async () => {
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(new Response(JSON.stringify({ current: "gemma", available: ["gemma", "qwen"] }), { status: 200 }))
      .mockResolvedValueOnce(new Response(JSON.stringify({ available: [] }), { status: 200 }));
    vi.stubGlobal("fetch", fetchMock);

    expect(await httpTransport().listModels()).toEqual({ current: "gemma", available: ["gemma", "qwen"] });
    expect(fetchMock.mock.calls[0]).toEqual(["/models", expect.objectContaining({ method: "GET" })]);
    expect((await httpTransport().listModels()).current).toBeUndefined();
  });

  it("reads the calendar with GET /calendar, without events when there is no calendar", async () => {
    const event = { id: "e1", calendarId: "personal", title: "Dentist", start: "2026-10-27T14:00:00+01:00", end: "2026-10-27T15:00:00+01:00", allDay: false, writable: true };
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(new Response(JSON.stringify({ configured: true, events: [event] }), { status: 200 }))
      .mockResolvedValueOnce(new Response(JSON.stringify({ configured: false }), { status: 200 }))
      .mockResolvedValueOnce(new Response(JSON.stringify({ configured: true, events: [] }), { status: 200 }))
      .mockResolvedValueOnce(new Response(JSON.stringify({ code: "invalid-fields", description: "from, to" }), { status: 400 }));
    vi.stubGlobal("fetch", fetchMock);

    expect(await httpTransport().getCalendar()).toEqual({ configured: true, events: [{ ...event, location: undefined, notes: undefined, attendees: undefined }] });
    expect(fetchMock.mock.calls[0]).toEqual(["/calendar", expect.objectContaining({ method: "GET" })]);
    expect(await httpTransport().getCalendar()).toEqual({ configured: false, events: undefined });
    expect(await httpTransport().getCalendar("2026-10-26", "2026-11-02")).toEqual({ configured: true, events: [] });
    expect(fetchMock.mock.calls[2]![0]).toBe("/calendar?from=2026-10-26&to=2026-11-02");
    await expect(httpTransport().getCalendar("2026-11-02", "2026-10-26")).rejects.toThrow();
  });

  it("lists and changes the Calendars, and their Events under /calendar/events, rejecting with the backend's code", async () => {
    const info = { id: "personal", name: "Personal", assistantReads: true, writable: true };
    const event = { id: "a b", calendarId: "personal", title: "Call", start: "2026-10-27T18:00:00+01:00", end: "2026-10-27T18:30:00+01:00", allDay: false, notes: "n", writable: true };
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(new Response(JSON.stringify([info]), { status: 200 }))
      .mockResolvedValueOnce(new Response(JSON.stringify({ code: "last-calendar" }), { status: 409 }))
      .mockResolvedValueOnce(new Response(JSON.stringify(event), { status: 200 }))
      .mockResolvedValueOnce(new Response(JSON.stringify({ id: "ics-1", name: "Club" }), { status: 200 }));
    vi.stubGlobal("fetch", fetchMock);

    expect(await httpTransport().listCalendars()).toEqual([info]);
    await expect(httpTransport().deleteCalendar("personal")).rejects.toMatchObject({ code: "last-calendar" });
    expect(fetchMock.mock.calls[1]).toEqual(["/calendars/personal", expect.objectContaining({ method: "DELETE" })]);
    const draft = { calendarId: "personal", title: "Call", start: "2026-10-27T18:00", end: "2026-10-27T18:30", allDay: false };
    expect(await httpTransport().editEvent("a b", draft)).toMatchObject({ id: "a b", notes: "n" });
    expect(fetchMock.mock.calls[2]![0]).toBe("/calendar/events/a%20b");
    expect(read(fetchMock.mock.calls[2]![1].body)).toMatchObject({ start: "2026-10-27T18:00", allDay: false });
    expect(await httpTransport().addIcsCalendar("Club", "https://x/basic.ics")).toEqual({ id: "ics-1", name: "Club" });
    expect(fetchMock.mock.calls[3]).toEqual(["/calendars/ics", expect.objectContaining({ method: "POST" })]);
  });

  it("reads the mailbox with GET /mail, leaving q out for the inbox, and one mail with GET /mail/{id}", async () => {
    const hit = { id: "m1", from: "Anna <a@x.nl>", subject: "Hi", date: "Tue, 10 Nov 2026 09:12:00 +0100", snippet: "Hello" };
    const message = { ...hit, to: "me@x.nl", body: "Hello", truncated: false };
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(new Response(JSON.stringify({ configured: true, messages: [hit], next: "25:abc", capped: false }), { status: 200 }))
      .mockResolvedValueOnce(new Response(JSON.stringify({ configured: true, messages: [], capped: true }), { status: 200 }))
      .mockResolvedValueOnce(new Response(JSON.stringify({ configured: true, labels: [{ id: "INBOX", name: "INBOX", kind: "system" }] }), { status: 200 }))
      .mockResolvedValueOnce(new Response(JSON.stringify(message), { status: 200 }))
      .mockResolvedValueOnce(new Response(JSON.stringify({ code: "mail-not-found" }), { status: 404 }))
      .mockResolvedValueOnce(new Response(JSON.stringify({ configured: true, messages: [hit], capped: false }), { status: 200 }));
    vi.stubGlobal("fetch", fetchMock);

    const page = await httpTransport().listMail("from:anna newer_than:7d");
    expect(page).toEqual({ configured: true, messages: [hit], next: "25:abc", capped: false });
    expect(fetchMock.mock.calls[0]![0]).toBe("/mail?q=from%3Aanna%20newer_than%3A7d");
    expect(await httpTransport().listMail("  ", "25:abc")).toEqual({ configured: true, messages: [], next: undefined, capped: true });
    expect(fetchMock.mock.calls[1]![0]).toBe("/mail?after=25%3Aabc");
    expect((await httpTransport().listMailLabels()).labels[0]!.name).toBe("INBOX");
    expect(fetchMock.mock.calls[2]![0]).toBe("/mail/labels");
    expect(await httpTransport().getMail("m1")).toEqual(message);
    expect(fetchMock.mock.calls[3]![0]).toBe("/mail/m1");
    expect(await httpTransport().getMail("gone")).toBeUndefined();
    expect(await httpTransport().listMailDrafts("25")).toEqual({ configured: true, messages: [hit], next: undefined, capped: false });
    expect(fetchMock.mock.calls[5]![0]).toBe("/mail/drafts?after=25");
  });

  it("reads the mail accounts, and names the account of a list, whose refused search says why", async () => {
    const work = { id: "mail-work", name: "work", address: "me@example.org", labels: false, archive: false, spam: false };
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(new Response(JSON.stringify([work]), { status: 200 }))
      .mockResolvedValueOnce(new Response(JSON.stringify({ code: "mail-search-refused", description: "Only the inbox." }), { status: 400 }));
    vi.stubGlobal("fetch", fetchMock);

    expect(await httpTransport().listMailAccounts()).toEqual([work]);
    expect(fetchMock.mock.calls[0]![0]).toBe("/mail/accounts");
    await expect(httpTransport().listMail("from:x", undefined, "mail-work")).rejects.toMatchObject({
      code: "mail-search-refused",
      message: "Only the inbox.",
    });
    expect(fetchMock.mock.calls[1]![0]).toBe("/mail?q=from%3Ax&account=mail-work");
  });

  it("archives and moves a mail back with POST /mail/{id}/archive and /unarchive, sends the choice, and rejects a Problem", async () => {
    const outcome = { status: "APPROVAL_NEEDED", connector: "gmail", tool: "archive_message", arguments: '{"message_id":"m1"}', offered: ["ONCE", "DENY"], alwaysWithheld: "UNCHECKED" };
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(new Response(JSON.stringify(outcome), { status: 200 }))
      .mockResolvedValueOnce(new Response(JSON.stringify({ ...outcome, status: "DONE", tool: "unarchive_message", alwaysWithheld: undefined }), { status: 200 }))
      .mockResolvedValueOnce(new Response(JSON.stringify({ code: "mail-act-failed", description: "The change may have been made" }), { status: 424 }))
      .mockResolvedValueOnce(new Response(JSON.stringify({ act: "ARCHIVE", reason: "A receipt." }), { status: 200 }))
      .mockResolvedValueOnce(new Response(JSON.stringify({ code: "mail-act-refused", description: "Nothing was changed" }), { status: 409 }));
    vi.stubGlobal("fetch", fetchMock);

    expect(await httpTransport().archiveMail("m1")).toEqual(outcome);
    expect(fetchMock.mock.calls[0]![0]).toBe("/mail/m1/archive");
    expect(read(fetchMock.mock.calls[0]![1].body)).toEqual({});
    expect((await httpTransport().unarchiveMail("m1", "ONCE")).alwaysWithheld).toBeUndefined();
    expect(fetchMock.mock.calls[1]![0]).toBe("/mail/m1/unarchive");
    expect(read(fetchMock.mock.calls[1]![1].body)).toEqual({ choice: "ONCE" });
    await expect(httpTransport().archiveMail("m1", "ONCE")).rejects.toMatchObject({ code: "mail-act-failed" });
    expect(await httpTransport().proposeMailAct("m1")).toEqual({ act: "ARCHIVE", reason: "A receipt." });
    expect(fetchMock.mock.calls[3]![0]).toBe("/mail/m1/proposal");
    await expect(httpTransport().unarchiveMail("m1", "ONCE")).rejects.toMatchObject({ code: "mail-act-refused" });
  });

  it("reports a mail as spam and moves it back with POST /mail/{id}/spam and /unspam, reads NEVER, and rejects a Problem", async () => {
    const outcome = { status: "APPROVAL_NEEDED", connector: "gmail", tool: "report_spam", arguments: '{"message_id":"m1"}', offered: ["ONCE", "DENY"], alwaysWithheld: "NEVER" };
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(new Response(JSON.stringify(outcome), { status: 200 }))
      .mockResolvedValueOnce(new Response(JSON.stringify({ ...outcome, status: "DONE", tool: "unreport_spam" }), { status: 200 }))
      .mockResolvedValueOnce(new Response(JSON.stringify({ code: "approval-choice-not-offered" }), { status: 400 }));
    vi.stubGlobal("fetch", fetchMock);

    expect(await httpTransport().reportSpamMail("m1")).toEqual(outcome);
    expect(fetchMock.mock.calls[0]![0]).toBe("/mail/m1/spam");
    expect(read(fetchMock.mock.calls[0]![1].body)).toEqual({});
    expect((await httpTransport().unreportSpamMail("m1", "ONCE")).tool).toBe("unreport_spam");
    expect(fetchMock.mock.calls[1]![0]).toBe("/mail/m1/unspam");
    expect(read(fetchMock.mock.calls[1]![1].body)).toEqual({ choice: "ONCE" });
    await expect(httpTransport().reportSpamMail("m1", "ALWAYS")).rejects.toMatchObject({ code: "approval-choice-not-offered" });
  });

  it("runs the Mail Inbox Run, reads its report, closes a row and says so when there is no report", async () => {
    const row = {
      mailId: "m1", runId: 1, from: "Anna", subject: "Viewing", date: "", found: true, state: "PROPOSED", spam: false,
      proposal: { act: "KEEP", reason: "Anna asks." },
    };
    const report = { id: 1, startedAt: "2026-11-01T08:00:00Z", olderNotRead: false, open: 1, running: true, rows: [row] };
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(new Response(JSON.stringify(report), { status: 202 }))
      .mockResolvedValueOnce(new Response(JSON.stringify({ code: "mail-run-off" }), { status: 409 }))
      .mockResolvedValueOnce(new Response(JSON.stringify({ code: "mail-run-not-found" }), { status: 404 }))
      .mockResolvedValueOnce(new Response(JSON.stringify({ ...report, rows: [{ ...row, closed: "KEPT" }] }), { status: 200 }));
    vi.stubGlobal("fetch", fetchMock);

    const ran = await httpTransport().runMailInbox();
    expect(ran.summary).toBeUndefined();
    expect(ran.rows[0]).toMatchObject({ mailId: "m1", state: "PROPOSED" });
    expect(fetchMock.mock.calls[0]).toEqual(["/mail/runs", expect.objectContaining({ method: "POST" })]);
    await expect(httpTransport().runMailInbox()).rejects.toMatchObject({ code: "mail-run-off" });
    expect(await httpTransport().getMailRun()).toBeUndefined();
    expect(fetchMock.mock.calls[2]![0]).toBe("/mail/runs/latest");
    expect((await httpTransport().closeMailRunRow("m1", "KEPT")).rows[0]!.closed).toBe("KEPT");
    expect(fetchMock.mock.calls[3]![0]).toBe("/mail/runs/mails/m1/close");
    expect(read(fetchMock.mock.calls[3]![1].body)).toEqual({ closed: "KEPT" });
  });

  it("sends Inform and its undo to the two Inform routes and answers the Approval or the refusal", async () => {
    const asked = { status: "APPROVAL_NEEDED", connector: "vault", tool: "edit", arguments: "{}", offered: ["ONCE", "DENY"] };
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(new Response(JSON.stringify(asked), { status: 200 }))
      .mockResolvedValueOnce(new Response(JSON.stringify({ code: "mail-inform-refused" }), { status: 409 }))
      .mockResolvedValueOnce(new Response(JSON.stringify({ ...asked, status: "DONE" }), { status: 200 }));
    vi.stubGlobal("fetch", fetchMock);

    const outcome = await httpTransport().informMailRunRow("m1", "Projects/House.md", "Offer accepted.");
    expect(outcome).toMatchObject({ status: "APPROVAL_NEEDED", tool: "edit", offered: ["ONCE", "DENY"] });
    expect(outcome.alwaysWithheld).toBeUndefined();
    expect(fetchMock.mock.calls[0]![0]).toBe("/mail/runs/mails/m1/inform");
    expect(read(fetchMock.mock.calls[0]![1].body)).toEqual({ note: "Projects/House.md", text: "Offer accepted." });
    await expect(httpTransport().informMailRunRow("m1", "x", "y", "ONCE")).rejects.toMatchObject({ code: "mail-inform-refused" });
    expect((await httpTransport().undoInformMailRunRow("m1", "ONCE")).status).toBe("DONE");
    expect(fetchMock.mock.calls[2]![0]).toBe("/mail/runs/mails/m1/inform/undo");
    expect(read(fetchMock.mock.calls[2]![1].body)).toEqual({ choice: "ONCE" });
  });

  it("applies the Tasks of a row and undoes them with the two row routes", async () => {
    const report = { id: 1, startedAt: "t", olderNotRead: false, open: 0, running: false, rows: [] };
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(new Response(JSON.stringify(report), { status: 200 }))
      .mockResolvedValueOnce(new Response(JSON.stringify({ code: "mail-run-apply-refused" }), { status: 409 }))
      .mockResolvedValueOnce(new Response(JSON.stringify(report), { status: 200 }));
    vi.stubGlobal("fetch", fetchMock);

    await httpTransport().applyMailRunRow("m1", [{ act: "TASK", title: "Pay", due: "2026-10-01" }]);
    expect(fetchMock.mock.calls[0]![0]).toBe("/mail/runs/mails/m1/apply");
    expect(read(fetchMock.mock.calls[0]![1].body)).toEqual({ tasks: [{ act: "TASK", title: "Pay", due: "2026-10-01" }] });
    await expect(httpTransport().applyMailRunRow("m1", [])).rejects.toMatchObject({ code: "mail-run-apply-refused" });
    await httpTransport().undoMailRunRow("m1");
    expect(fetchMock.mock.calls[2]![0]).toBe("/mail/runs/mails/m1/undo");
    expect(fetchMock.mock.calls[2]![1]).toEqual(expect.objectContaining({ method: "POST" }));
  });

  it("switches the model with PUT /models/current and returns the new list", async () => {
    const fetchMock = vi
      .fn()
      .mockResolvedValue(new Response(JSON.stringify({ current: "qwen", available: ["gemma", "qwen"] }), { status: 200 }));
    vi.stubGlobal("fetch", fetchMock);

    expect((await httpTransport().switchModel("qwen")).current).toBe("qwen");
    expect(fetchMock.mock.calls[0]).toEqual([
      "/models/current",
      expect.objectContaining({ method: "PUT", body: written({ name: "qwen" }) }),
    ]);
  });

  it("throws BackendRejected with the Problem code when the model server cannot switch", async () => {
    vi.stubGlobal("fetch", vi.fn().mockResolvedValue(new Response(JSON.stringify({ code: "model-fixed" }), { status: 409 })));

    await expect(httpTransport().switchModel("qwen")).rejects.toMatchObject({ code: "model-fixed" });
  });

  it("reads the model health, with and without a shortfall", async () => {
    const shortfall = { model: "gemma", ceilingGb: 14.6, fits: ["qwen"], sizeUnknown: [], at: "2026-11-06T13:44:25Z" };
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(new Response(JSON.stringify({ shortfall, waiting: 2 }), { status: 200 }))
      .mockResolvedValueOnce(new Response(JSON.stringify({ waiting: 0 }), { status: 200 }));
    vi.stubGlobal("fetch", fetchMock);

    expect(await httpTransport().getModelHealth()).toEqual({
      shortfall: { model: "gemma", modelGb: undefined, ceilingGb: 14.6, fits: ["qwen"], sizeUnknown: [], at: "2026-11-06T13:44:25Z" },
      waiting: 2,
    });
    expect(fetchMock.mock.calls[0]).toEqual(["/models/health", expect.objectContaining({ method: "GET" })]);
    expect(await httpTransport().getModelHealth()).toEqual({ shortfall: undefined, waiting: 0 });
  });

  it("retries a failed reply with POST /sessions/{id}/retry and returns the Messages it answers", async () => {
    const fetchMock = vi.fn().mockResolvedValue(new Response(JSON.stringify({ sessionId: "s1", accepted: ["u1"] }), { status: 200 }));
    vi.stubGlobal("fetch", fetchMock);

    expect(await httpTransport().retryReply("s1", ["u1"])).toEqual(["u1"]);
    expect(fetchMock.mock.calls[0]).toEqual([
      "/sessions/s1/retry",
      expect.objectContaining({ method: "POST", body: written({ answers: ["u1"] }) }),
    ]);
  });

  it("throws BackendRejected nothing-to-retry when the reply was answered since", async () => {
    vi.stubGlobal("fetch", vi.fn().mockResolvedValue(new Response(JSON.stringify({ code: "nothing-to-retry" }), { status: 409 })));

    await expect(httpTransport().retryReply("s1", ["u1"])).rejects.toMatchObject({ code: "nothing-to-retry" });
  });

  it("finds Facts to erase with POST /facts/find", async () => {
    const fact = { factId: "f1", statement: "Mary lives in Lisbon.", provenance: "ASSERTED", validFrom: "2026-09-20T08:00:00Z" };
    const fetchMock = vi.fn().mockResolvedValue(new Response(JSON.stringify([fact]), { status: 200 }));
    vi.stubGlobal("fetch", fetchMock);

    expect(await httpTransport().findFacts("what I said about Mary")).toEqual([fact]);
    expect(fetchMock.mock.calls[0]).toEqual([
      "/facts/find",
      expect.objectContaining({ method: "POST", body: written({ request: "what I said about Mary" }) }),
    ]);
  });

  it("erases the confirmed Facts with POST /facts/erase and returns the ids erased", async () => {
    const fetchMock = vi.fn().mockResolvedValue(new Response(JSON.stringify({ erased: ["f1"] }), { status: 200 }));
    vi.stubGlobal("fetch", fetchMock);

    expect(await httpTransport().eraseFacts(["f1", "f2"])).toEqual(["f1"]);
    expect(fetchMock.mock.calls[0]).toEqual([
      "/facts/erase",
      expect.objectContaining({ method: "POST", body: written({ factIds: ["f1", "f2"] }) }),
    ]);
  });

  it("throws BackendRejected with the Problem code when an id to erase is refused", async () => {
    vi.stubGlobal("fetch", vi.fn().mockResolvedValue(new Response(JSON.stringify({ code: "invalid-fields" }), { status: 400 })));

    await expect(httpTransport().eraseFacts(["nope"])).rejects.toMatchObject({ code: "invalid-fields" });
  });

  it("erases everything with POST /personal-data/erase and the typed word, and rejects with not-confirmed", async () => {
    const erased = { sessions: 2, messages: 9, facts: 4, relations: 1, disclosures: 0, notebookFiles: 3, vaultNotes: 0, vaultNotesKept: 0 };
    const fetchMock = vi.fn().mockImplementation(async () => new Response(JSON.stringify(erased), { status: 200 }));
    vi.stubGlobal("fetch", fetchMock);

    expect(await httpTransport().eraseEverything("ERASE")).toEqual(erased);
    expect(fetchMock.mock.calls[0]).toEqual([
      "/personal-data/erase",
      expect.objectContaining({ method: "POST", body: written({ confirmation: "ERASE", vaultNotes: false }) }),
    ]);

    await httpTransport().eraseEverything("ERASE", true);
    expect(fetchMock.mock.calls[1]?.[1]).toMatchObject({ body: written({ confirmation: "ERASE", vaultNotes: true }) });

    vi.stubGlobal("fetch", vi.fn().mockResolvedValue(new Response(JSON.stringify({ code: "not-confirmed" }), { status: 400 })));
    await expect(httpTransport().eraseEverything("erase")).rejects.toMatchObject({ code: "not-confirmed" });
  });

  it("throws Unreachable, not BackendRejected, when the answer to erase everything is cut off after its 200", async () => {
    // The backend erased and answered 200; the connection dropped before the body arrived.
    const cutOff = new ReadableStream({
      start(controller) {
        controller.error(new TypeError("terminated"));
      },
    });
    vi.stubGlobal("fetch", vi.fn().mockResolvedValue(new Response(cutOff, { status: 200 })));

    await expect(httpTransport().eraseEverything("ERASE")).rejects.toBeInstanceOf(Unreachable);
  });

  it("reads the Notebook with GET /notebook, a page without a mail search as one without mailQuery", async () => {
    const pages = [
      { title: "Move", markdown: "## Move", mailQuery: '"Move"' },
      { title: "Anna", markdown: "## Anna" },
    ];
    vi.stubGlobal("fetch", vi.fn().mockResolvedValue(new Response(JSON.stringify({ markdown: "# Notebook\n", pages }), { status: 200 })));

    expect(await httpTransport().getNotebook()).toEqual({
      markdown: "# Notebook\n",
      pages,
    });
  });

  it("lists Relations with GET /relations", async () => {
    const alice = { relationId: "r1", name: "Alice", facts: 2, links: [{ factId: "f9", statement: "Al is Alice.", relationId: "r2", name: "Al" }], addresses: [] };
    const fetchMock = vi.fn().mockResolvedValue(new Response(JSON.stringify([alice]), { status: 200 }));
    vi.stubGlobal("fetch", fetchMock);

    expect(await httpTransport().listRelations()).toEqual([alice]);
    expect(fetchMock.mock.calls[0]?.[0]).toBe("/relations");
  });

  it("reads what erasing a Relation destroys, then erases exactly those Facts", async () => {
    const fact = { factId: "f1", statement: "Alice lives in Lisbon.", provenance: "ASSERTED", validFrom: "2026-09-20T08:00:00Z" };
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(new Response(JSON.stringify([fact]), { status: 200 }))
      .mockResolvedValueOnce(new Response(JSON.stringify({ erased: ["f1"] }), { status: 200 }));
    vi.stubGlobal("fetch", fetchMock);

    expect(await httpTransport().relationFacts("r1")).toEqual([fact]);
    expect(await httpTransport().eraseRelation("r1", ["f1"])).toEqual(["f1"]);
    expect(fetchMock.mock.calls[0]?.[0]).toBe("/relations/r1/facts");
    expect(fetchMock.mock.calls[1]).toEqual([
      "/relations/r1/erase",
      expect.objectContaining({ method: "POST", body: written({ factIds: ["f1"] }) }),
    ]);
  });

  it("throws BackendRejected relation-changed when the Relation holds a Fact the confirmation did not list", async () => {
    vi.stubGlobal("fetch", vi.fn().mockResolvedValue(new Response(JSON.stringify({ code: "relation-changed" }), { status: 409 })));

    await expect(httpTransport().eraseRelation("r1", [])).rejects.toMatchObject({ code: "relation-changed" });
  });

  it("renames a Relation with PUT /relations/{id}/name and throws name-taken for another Relation's name", async () => {
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(new Response(JSON.stringify({ relationId: "r1", name: "Alice" }), { status: 200 }))
      .mockResolvedValueOnce(new Response(JSON.stringify({ code: "name-taken" }), { status: 409 }));
    vi.stubGlobal("fetch", fetchMock);

    await httpTransport().renameRelation("r1", "Alice");
    expect(fetchMock.mock.calls[0]).toEqual([
      "/relations/r1/name",
      expect.objectContaining({ method: "PUT", body: written({ name: "Alice" }) }),
    ]);
    await expect(httpTransport().renameRelation("r1", "Al")).rejects.toMatchObject({ code: "name-taken" });
  });

  it("adds and removes a mail address of a Relation with the address encoded in the path", async () => {
    const anna = { relationId: "r1", name: "Anna", facts: 1, links: [], addresses: ["a+b@example.com"], mailQuery: "from:a+b@example.com OR to:a+b@example.com" };
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(new Response(JSON.stringify(anna), { status: 200 }))
      .mockResolvedValueOnce(new Response(JSON.stringify({ ...anna, addresses: [], mailQuery: undefined }), { status: 200 }))
      .mockResolvedValueOnce(new Response(JSON.stringify({ code: "address-taken", description: "Bob has this address. Remove it there first" }), { status: 409 }));
    vi.stubGlobal("fetch", fetchMock);

    expect(await httpTransport().addRelationAddress("r1", "a+b@example.com")).toEqual(anna);
    expect((await httpTransport().removeRelationAddress("r1", "a+b@example.com")).mailQuery).toBeUndefined();
    await expect(httpTransport().addRelationAddress("r1", "x/y@example.com")).rejects.toMatchObject({ code: "address-taken" });
    expect(fetchMock.mock.calls.map((call) => [call[0], call[1]?.method])).toEqual([
      ["/relations/r1/addresses/a%2Bb%40example.com", "PUT"],
      ["/relations/r1/addresses/a%2Bb%40example.com", "DELETE"],
      ["/relations/r1/addresses/x%2Fy%40example.com", "PUT"],
    ]);
  });

  it("reads the related pages of a mail, an absent sender part as undefined", async () => {
    const body = { pages: [{ title: "Moving", kind: "thread", reason: "TOPIC" }], sender: { address: "anna@example.com", unconfirmed: false } };
    const fetchMock = vi.fn().mockResolvedValue(new Response(JSON.stringify(body), { status: 200 }));
    vi.stubGlobal("fetch", fetchMock);

    expect(await httpTransport().relatedPages("m/1")).toEqual({ pages: body.pages, sender: { address: "anna@example.com", relationId: undefined, name: undefined, unconfirmed: false } });
    expect(fetchMock.mock.calls[0]?.[0]).toBe("/mail/m%2F1/related-pages");
  });

  describe("uploadAttachment", () => {
    const attachment = { attachmentId: "a-1", name: "Café.png", mediaType: "image/png", size: 3, blob: new Blob(["png"]) };

    it("puts the file with its declared type and its name percent-encoded", async () => {
      const fetch = vi.fn().mockResolvedValue(
        new Response(JSON.stringify({ attachmentId: "a-1", name: "Café.png", mediaType: "image/png", size: 3, kind: "IMAGE" }), {
          status: 200,
        }),
      );
      vi.stubGlobal("fetch", fetch);

      const stored = await httpTransport().uploadAttachment(attachment);

      expect(stored).toEqual({ attachmentId: "a-1", name: "Café.png", mediaType: "image/png", size: 3, kind: "IMAGE" });
      const [url, init] = fetch.mock.calls[0]!;
      expect(url).toBe("/attachments/a-1");
      expect(init.method).toBe("PUT");
      expect(Object.fromEntries(new Headers(init.headers))).toEqual({ "content-type": "image/png", "attachment-name": "Caf%C3%A9.png" });
      expect(init.body).toEqual(new Uint8Array(await attachment.blob.arrayBuffer()));
    });

    it("rejects with the backend's code when it refuses the file, and Unreachable when it is not there", async () => {
      vi.stubGlobal(
        "fetch",
        vi.fn().mockResolvedValue(new Response(JSON.stringify({ code: "attachment-too-large", description: "At most 25 MiB" }), { status: 413 })),
      );
      await expect(httpTransport().uploadAttachment(attachment)).rejects.toMatchObject({ code: "attachment-too-large" });

      vi.stubGlobal("fetch", vi.fn().mockRejectedValue(new TypeError("Failed to fetch")));
      await expect(httpTransport().uploadAttachment(attachment)).rejects.toBeInstanceOf(Unreachable);
    });
  });

  describe("transcribe", () => {
    it("posts the WAV as bytes with its type, and reads a 503 transcription-off as a refusal the user reads", async () => {
      const fetch = vi.fn().mockResolvedValue(new Response(JSON.stringify({ text: "hello" }), { status: 200 }));
      vi.stubGlobal("fetch", fetch);
      const wav = new Blob(["RIFF"]);

      expect(await httpTransport().transcribe(wav)).toBe("hello");
      const [url, init] = fetch.mock.calls[0]!;
      expect(url).toBe("/transcriptions");
      expect(init.method).toBe("POST");
      expect(Object.fromEntries(new Headers(init.headers))).toEqual({ "content-type": "audio/wav" });
      expect(init.body).toEqual(new Uint8Array(await wav.arrayBuffer()));

      vi.stubGlobal(
        "fetch",
        vi.fn().mockResolvedValue(new Response(JSON.stringify({ code: "transcription-off", description: "Off" }), { status: 503 })),
      );
      await expect(httpTransport().transcribe(wav)).rejects.toMatchObject({ code: "transcription-off" });

      vi.stubGlobal("fetch", vi.fn().mockResolvedValue(new Response("Bad Gateway", { status: 502 })));
      await expect(httpTransport().transcribe(wav)).rejects.toBeInstanceOf(Unreachable);
    });
  });
});
