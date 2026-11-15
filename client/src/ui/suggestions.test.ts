import { afterEach, describe, expect, it, vi } from "vitest";
import { httpTransport } from "../capture/http-transport";
import { badgeLabel, kindLabel, refLabel, runMessage, statusLine } from "./suggestions";

describe("suggestions", () => {
  it("shows a badge only for open suggestions, capped at 9+", () => {
    expect(badgeLabel(0)).toBeUndefined();
    expect(badgeLabel(3)).toBe("3");
    expect(badgeLabel(12)).toBe("9+");
  });

  it("names a note by its file name and a task by its text and note", () => {
    expect(refLabel({ kind: "NOTE", path: "Projects/House.md" })).toBe("House");
    expect(refLabel({ kind: "TASK", path: "Projects/House.md", text: "Call the notary" })).toBe("☐ Call the notary · House");
    expect(kindLabel("NEXT_STEP")).toBe("Next step");
  });

  it("says what a run came to, or why none ran", () => {
    const round = { outcome: "SUGGESTED" as const, endedAt: "2026-11-15T09:00:00Z", notes: 1, tasks: 2, suggestions: 1 };
    expect(runMessage({ ran: true, round })).toBe("Read 1 note and 2 tasks; the Round left suggestions.");
    expect(runMessage({ ran: false, skipped: "turn" })).toMatch(/reply is being written/);
    expect(runMessage({ ran: false, skipped: "something new" })).toBe("No Round ran.");
  });

  it("says whether Rounds are on and how the last one ended", () => {
    expect(statusLine({ enabled: false, quiet: false, openCount: 0 })).toMatch(/^Rounds are off/);
    const last = { outcome: "UNCHANGED" as const, endedAt: "2026-11-15T09:00:00Z", notes: 0, tasks: 0, suggestions: 0 };
    expect(statusLine({ enabled: true, quiet: true, openCount: 0, last })).toBe(
      "Rounds are on; it is the quiet hours. The last Round found nothing new since the last Round.",
    );
  });
});

describe("the suggestions over HTTP", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("lists the open suggestions with null fields as absent and answers one by POST", async () => {
    const wire = {
      id: "s-1",
      createdAt: "2026-11-15T09:00:00Z",
      kind: "NEXT_STEP",
      title: "Call the notary",
      body: "Ask whether Friday works.",
      rationale: "The offer is due.",
      refs: [{ kind: "NOTE", path: "Projects/House.md", text: null }],
      status: "OPEN",
      statusAt: null,
      feedback: null,
      snoozeUntil: null,
    };
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(new Response(JSON.stringify([wire]), { status: 200 }))
      .mockResolvedValueOnce(new Response(JSON.stringify({ ...wire, status: "DISMISSED", feedback: "Done" }), { status: 200 }));
    vi.stubGlobal("fetch", fetchMock);

    const [listed] = await httpTransport().listSuggestions();
    const answered = await httpTransport().answerSuggestion("s-1", "DISMISS", "Done");

    expect(listed).toMatchObject({ title: "Call the notary", refs: [{ kind: "NOTE", path: "Projects/House.md", text: undefined }] });
    expect(listed!.feedback).toBeUndefined();
    expect(fetchMock.mock.calls[0]![0]).toBe("/suggestions");
    expect(fetchMock.mock.calls[1]![0]).toBe("/suggestions/s-1/answer");
    expect(fetchMock.mock.calls[1]![1]).toMatchObject({ method: "POST", body: JSON.stringify({ answer: "DISMISS", feedback: "Done" }) });
    expect(answered.status).toBe("DISMISSED");
  });

  it("reads why a run did not start", async () => {
    vi.stubGlobal("fetch", vi.fn().mockResolvedValue(new Response(JSON.stringify({ ran: false, round: null, skipped: "turn" }), { status: 200 })));

    expect(await httpTransport().runRound()).toEqual({ ran: false, skipped: "turn" });
  });
});
