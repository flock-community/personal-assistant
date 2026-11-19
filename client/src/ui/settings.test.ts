import { afterEach, describe, expect, it, vi } from "vitest";
import { BackendRejected, type HarnessView } from "../capture/port";
import { flattenHarness, httpTransport, nestHarness } from "../capture/http-transport";
import { FIELDS, SECTIONS, changes, draftOf, parseField, refusedKey } from "./settings";

const saved = { "context.window": 16000, "context.parts.backstory": true, "place.location": "Mykonos", "context.recall.max_distance": 0.55 };

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("settings", () => {
  it("keeps a typed number as text and sends only the values that changed", () => {
    const draft = { ...draftOf(saved), "context.window": "32000", "context.parts.backstory": false };

    expect(draftOf(saved)["context.window"]).toBe("16000");
    expect(changes(draft, saved)).toEqual({
      values: { "context.window": 32000, "context.parts.backstory": false },
      problems: {},
    });
  });

  it("names a value out of its range, a fraction for a count and an empty text by key, and sends nothing for them", () => {
    const draft = { ...draftOf(saved), "context.window": "100", "context.recall.max_distance": "3", "place.location": " " };

    const { problems } = changes(draft, saved);

    expect(Object.keys(problems).sort()).toEqual(["context.recall.max_distance", "context.window", "place.location"]);
    const count = FIELDS.find((field) => field.key === "calendar.days")!;
    expect(parseField(count, "2.5")).toEqual({ problem: "A whole number." });
    expect(parseField(count, "3")).toEqual({ value: 3 });
  });

  it("the mail assist section has its twelve settings with the backend's ranges", () => {
    const section = SECTIONS.find((s) => s.id === "mail-assist")!;

    expect(section.fields.map((f) => f.key)).toEqual([
      "mail_assist.summary.cap",
      "mail_assist.summary.ttl_days",
      "mail_assist.verdict.cap",
      "mail_assist.verdict.ttl_days",
      "mail_assist.draft.cap",
      "mail_assist.draft.ttl_days",
      "mail_assist.wake_minutes",
      "mail_assist.sweep_every_hours",
      "mail_assist.summarize_on_open",
      "mail_assist.prefetch",
      "mail_assist.prefetch_every_hours",
      "mail_assist.prefetch_max_mails",
    ]);
    const field = (key: string) => FIELDS.find((f) => f.key === key)!;
    expect(parseField(field("mail_assist.summary.cap"), "0")).toEqual({ problem: expect.any(String) });
    expect(parseField(field("mail_assist.summary.cap"), "10001")).toEqual({ problem: expect.any(String) });
    expect(parseField(field("mail_assist.prefetch_max_mails"), "0")).toEqual({ problem: expect.any(String) });
    expect(parseField(field("mail_assist.prefetch_max_mails"), "1")).toEqual({ value: 1 });
    expect(field("mail_assist.prefetch").kind).toBe("switch");
    expect(field("mail_assist.summarize_on_open").kind).toBe("switch");
    expect(field("mail_assist.prefetch_every_hours").shownWhen).toBe("mail_assist.prefetch");
    expect(field("mail_assist.prefetch_max_mails").shownWhen).toBe("mail_assist.prefetch");
    expect(field("mail_assist.wake_minutes").shownWhen).toBeUndefined();
    expect(parseField(field("mail_assist.prefetch_max_mails"), "201")).toEqual({ problem: expect.any(String) });
    expect(parseField(field("mail_assist.wake_minutes"), "1441")).toEqual({ problem: expect.any(String) });
  });

  it("the rounds section has the backend's keys, with the mail source as its own switch, and its ranges", () => {
    const section = SECTIONS.find((s) => s.id === "rounds")!;

    expect(section.fields.map((f) => f.key)).toEqual([
      "rounds.enabled",
      "rounds.interval_minutes",
      "rounds.idle_minutes",
      "rounds.quiet_start",
      "rounds.quiet_end",
      "rounds.lookback_hours",
      "rounds.max_round_seconds",
      "rounds.sources.vault",
      "rounds.sources.note_tasks",
      "rounds.sources.calendar",
      "rounds.sources.mail",
    ]);
    const field = (key: string) => FIELDS.find((f) => f.key === key)!;
    expect(field("rounds.sources.mail").kind).toBe("switch");
    expect(parseField(field("rounds.interval_minutes"), "14")).toEqual({ problem: expect.any(String) });
    expect(parseField(field("rounds.quiet_start"), "24")).toEqual({ problem: expect.any(String) });
    expect(parseField(field("rounds.idle_minutes"), "0")).toEqual({ value: 0 });
    expect(field("rounds.interval_minutes").shownWhen).toBe("rounds.enabled");
  });

  it("keeps on top only what a user changes day to day, and the tuning knobs advanced", () => {
    const essentials = FIELDS.filter((field) => !field.advanced).map((field) => field.key);

    expect(essentials).toEqual([
      "inference.enable_thinking",
      "place.location",
      "place.zone",
      "calendar.days",
      "mail_assist.summarize_on_open",
      "mail_assist.prefetch",
      "rounds.enabled",
      "rounds.quiet_start",
      "rounds.quiet_end",
      "rounds.sources.vault",
      "rounds.sources.note_tasks",
      "rounds.sources.calendar",
      "rounds.sources.mail",
      "attachments.vision",
      "attachments.video",
      "connectors.gmail.enabled",
      "connectors.web_search.enabled",
    ]);
  });

  describe("a field that is shown only while a switch is on", () => {
    const stored = { "mail_assist.prefetch": false, "mail_assist.prefetch_every_hours": 1, "mail_assist.prefetch_max_mails": 25 };

    it("is ignored while the switch is off: a cleared value is no problem, is not counted and is not sent", () => {
      const on = { ...draftOf(stored), "mail_assist.prefetch": true, "mail_assist.prefetch_max_mails": "" };
      expect(changes(on, stored).problems).toEqual({ "mail_assist.prefetch_max_mails": "Required." });

      const off = { ...on, "mail_assist.prefetch": false };

      expect(changes(off, stored)).toEqual({ values: {}, problems: {} });
    });

    it("is not checked when the saved value is out of range, as 0 from an older config.toml is", () => {
      const old = { ...stored, "mail_assist.prefetch_max_mails": 0 };

      expect(changes(draftOf(old), old)).toEqual({ values: {}, problems: {} });
    });

    it("is not counted or saved when it changed while hidden, and is again when the switch is on", () => {
      const hidden = { ...draftOf(stored), "mail_assist.prefetch_max_mails": "50" };
      expect(changes(hidden, stored)).toEqual({ values: {}, problems: {} });

      expect(changes({ ...hidden, "mail_assist.prefetch": true }, stored)).toEqual({
        values: { "mail_assist.prefetch": true, "mail_assist.prefetch_max_mails": 50 },
        problems: {},
      });
    });
  });

  it("reads the refused key from an invalid-setting description", () => {
    expect(refusedKey("context.window: the context window leaves no room for the current Message")).toBe("context.window");
    expect(refusedKey("something else")).toBeUndefined();
  });

  it("flattens the contract's nesting to config.toml keys and back", () => {
    const wire = { context: { part5Floor: 1500, recall: { maxDistance: 0.55 } }, mailAssist: { summary: { ttlDays: 14 }, prefetchMaxMails: 25 }, connectors: { webSearch: { enabled: true } } } as unknown as Parameters<typeof flattenHarness>[0];

    const flat = flattenHarness(wire);

    expect(flat).toEqual({ "context.part5_floor": 1500, "context.recall.max_distance": 0.55, "mail_assist.summary.ttl_days": 14, "mail_assist.prefetch_max_mails": 25, "connectors.web_search.enabled": true });
    expect(nestHarness(flat)).toEqual(wire);
  });

  it("saves with PUT /harness and rejects with the backend's problem", async () => {
    const view = { settings: { calendar: { days: 3 } }, defaults: { calendar: { days: 7 } }, overridden: ["calendar.days"], atRestart: [], restartPending: [], fixed: [], secrets: [{ name: "Calendar address", source: "CALENDAR_ICS_URL", set: true }], unreachable: [] };
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(new Response(JSON.stringify(view), { status: 200 }))
      .mockResolvedValueOnce(new Response(JSON.stringify({ code: "invalid-setting", description: "calendar.days: must be from 1 to 60" }), { status: 400 }));
    vi.stubGlobal("fetch", fetchMock);

    const result: HarnessView = await httpTransport().saveHarness({ "calendar.days": 3 });

    expect(result.settings).toEqual({ "calendar.days": 3 });
    expect(result.secrets).toEqual([{ name: "Calendar address", source: "CALENDAR_ICS_URL", set: true }]);
    expect(fetchMock.mock.calls[0]![0]).toBe("/harness");
    expect(fetchMock.mock.calls[0]![1]).toMatchObject({ method: "PUT", body: JSON.stringify({ calendar: { days: 3 } }) });
    const refused = httpTransport().saveHarness({ "calendar.days": 99 });
    await expect(refused).rejects.toBeInstanceOf(BackendRejected);
    await expect(refused).rejects.toMatchObject({ code: "invalid-setting" });
  });
});
