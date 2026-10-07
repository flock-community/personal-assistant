import { afterEach, describe, expect, it, vi } from "vitest";
import { BackendRejected, Unreachable } from "./port";
import { httpTransport } from "./http-transport";

const batch = {
  messages: [{ messageId: "a", authoredAt: "2026-09-23T10:00:00Z", text: "hi" }],
};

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
    await expect(httpTransport().getModels()).rejects.toBeInstanceOf(BackendRejected);
  });

  it("throws BackendRejected when the answer is not JSON, e.g. a dev server that does not proxy the route", async () => {
    vi.stubGlobal("fetch", vi.fn().mockImplementation(async () => new Response("<!doctype html>", { status: 200 })));

    await expect(httpTransport().getAudit()).rejects.toBeInstanceOf(BackendRejected);
    await expect(httpTransport().getNotebook()).rejects.toBeInstanceOf(BackendRejected);
    await expect(httpTransport().getModels()).rejects.toBeInstanceOf(BackendRejected);
  });

  it("returns the Models overview, with an absent running model as undefined", async () => {
    const overview = {
      machine: { description: "Apple M4 Max", memoryBytes: 1, gpuBudgetBytes: 1 },
      contextTokens: 16000,
      running: null,
      models: [],
    };
    vi.stubGlobal("fetch", vi.fn().mockResolvedValue(new Response(JSON.stringify(overview), { status: 200 })));

    await expect(httpTransport().getModels()).resolves.toEqual({ ...overview, running: undefined });
  });

  it("throws BackendRejected with the code on a 409 Problem from the Models endpoint", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(new Response(JSON.stringify({ code: "hardware-unknown", description: "no sysctl" }), { status: 409 })),
    );

    await expect(httpTransport().getModels()).rejects.toMatchObject({ code: "hardware-unknown", message: "no sysctl" });
  });

  it("posts the chosen model and returns the Models overview", async () => {
    const overview = {
      machine: { description: "Apple M4 Max", memoryBytes: 1, gpuBudgetBytes: 1 },
      contextTokens: 16000,
      running: "gemma-4-12B-it-4bit",
      switchable: true,
      models: [],
    };
    const fetchMock = vi.fn().mockResolvedValue(new Response(JSON.stringify(overview), { status: 200 }));
    vi.stubGlobal("fetch", fetchMock);

    await expect(httpTransport().chooseModel("gemma-4-12B-it-4bit")).resolves.toEqual(overview);

    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe("/models/running");
    expect(init.method).toBe("POST");
    expect(JSON.parse(init.body as string)).toEqual({ serveName: "gemma-4-12B-it-4bit" });
  });

  it("throws BackendRejected with the code on a 409 Problem from choosing a model", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(new Response(JSON.stringify({ code: "not-on-disk", description: "not downloaded" }), { status: 409 })),
    );

    await expect(httpTransport().chooseModel("x")).rejects.toMatchObject({ code: "not-on-disk", message: "not downloaded" });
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
              { role: "USER", messageId: "a", authoredAt: "2026-09-23T09:00:00Z", text: "hi" },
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
      { messageId: "a", authoredAt: "2026-09-23T09:00:00Z", text: "hi", role: "user" },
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
    expect(JSON.parse(init.body as string)).toEqual({ onboarding: true });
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

  it("lists the sessions with GET /sessions, and carries a session's title", async () => {
    const listed = [{ sessionId: "s2", openedAt: "2026-09-25T09:00:00Z", title: "Choosing a bike", thread: "Bikes" }];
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

  it("reads a field the backend sends as null as absent, so an open session is not taken for closed", async () => {
    const wire = { sessionId: "s1", openedAt: "2026-09-25T09:00:00Z", closedAt: null, thread: null, title: null };
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(new Response(JSON.stringify([wire]), { status: 200 }))
      .mockResolvedValueOnce(new Response(JSON.stringify({ ...wire, messages: [] }), { status: 200 }));
    vi.stubGlobal("fetch", fetchMock);

    const [listed] = await httpTransport().listSessions();
    expect(listed?.closedAt).toBeUndefined();
    expect(listed?.title).toBeUndefined();
    expect(listed?.thread).toBeUndefined();
    const view = await httpTransport().getSession("s1");
    expect([view.closedAt, view.thread, view.title]).toEqual([undefined, undefined, undefined]);
  });
});
