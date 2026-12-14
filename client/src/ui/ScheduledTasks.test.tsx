import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { FeatureAction, FeatureField, FeatureView } from "../capture/port";
import { ScheduledTasks } from "./ScheduledTasks";
import { added, newTaskInputs, scheduledTasks, titleOf, triggerKind } from "./scheduled";

const field = (key: string, label: string, kind: FeatureField["kind"], patch: Partial<FeatureField> = {}): FeatureField => ({
  key,
  label,
  kind,
  values: [],
  options: [],
  ...patch,
});

const action = (id: string, label: string, patch: Partial<FeatureAction> = {}): FeatureAction => ({
  id,
  label,
  place: "SETTINGS",
  primary: false,
  enabled: true,
  ...patch,
});

const DAILY = "Every morning, list the three things on my calendar today.\nSkip weekends.";

function rounds(patch: Partial<FeatureView> = {}): FeatureView {
  return {
    id: "rounds",
    name: "Scheduled tasks",
    summary: "",
    group: "LOCAL",
    overview: "",
    screenshots: [],
    surfaces: [],
    requires: [],
    waitingFor: [],
    reach: [],
    crosses: false,
    appliesAtRestart: false,
    stage: "READY",
    on: true,
    confirmed: true,
    waitsForRestart: false,
    busy: false,
    fields: [
      field("rounds.quiet_start", "Quiet from", "NUMBER", { value: "22", unit: "h" }),
      field("rounds.quiet_end", "Quiet until", "NUMBER", { value: "8", unit: "h" }),
      field("rounds.sources.vault", "Read changed notes", "SWITCH", { value: "true" }),
      field("rounds.interval_minutes", "Every", "NUMBER", { value: "60", unit: "minutes" }),
      field("rounds.idle_minutes", "After you are idle for", "NUMBER", { value: "5", unit: "minutes" }),
      field("brief", "Latest brief", "FIXED", { value: "Two notes changed." }),
      field("task.prompt", "New task", "TEXT", { value: "" }),
      field("task.trigger", "Runs", "CHOICE", {
        value: "once",
        options: [
          { value: "once", label: "Once" },
          { value: "mail", label: "On a new mail" },
        ],
      }),
      field("task.at", "At", "TEXT", { value: "", shownWhen: { key: "task.trigger", values: ["once", "weekly"] } }),
      field("task.query", "Mail query", "TEXT", { value: "", shownWhen: { key: "task.trigger", values: ["mail"] } }),
      field("task.wait_for_idle", "Wait until you are idle", "SWITCH", { value: "true" }),
      field("task.scope", "May read", "MULTI", { options: [{ value: "gmail", label: "Gmail", note: "The inbox." }] }),
      field("task-on:1", "On", "SWITCH", {
        value: "false",
        note: "Every day · off · waits until you are idle",
        section: "One thing off the list · built-in task",
      }),
      field("task:1", "What it does", "LONG_TEXT", {
        value: "As a private, personal assistant, pick one thing.",
        section: "One thing off the list · built-in task",
      }),
      field("task-on:7", "On", "SWITCH", {
        value: "true",
        note: "Every day · next Mon 14 Dec 07:30 · last run: failed",
        section: "Every morning, list the three things on my calendar t…",
      }),
      field("task:7", "What it does", "LONG_TEXT", { value: DAILY, section: "Every morning, list the three things on my calendar t…" }),
      field("task-on:8", "On", "SWITCH", {
        value: "true",
        note: 'On a new mail for "from:school.nl" · looks next Mon 14 Dec 01:15 · reads Gmail',
        section: "When the school mails…",
      }),
      field("task:8", "What it does", "LONG_TEXT", { value: "When the school mails, tell me.", section: "When the school mails…" }),
    ],
    actions: [
      action("run", "Run a Round now", { note: "Runs one now.", section: "Latest developments · built-in task" }),
      action("run-task", "Run now", { argument: "1" }),
      action("run-task", "Run now", { argument: "7" }),
      action("delete-task", "Delete", { argument: "7", confirm: 'Delete "Every morning…" and its runs?' }),
      action("run-task", "Run now", { argument: "8" }),
      action("delete-task", "Delete", { argument: "8", confirm: 'Delete "When the school mails…" and its runs?' }),
    ],
    ...patch,
  };
}

const never = () => new Promise<never>(() => {});

describe("the tasks of Scheduled tasks", () => {
  it("are read from the Feature's fields: a title from the prompt's first line, the line without what the card says otherwise", () => {
    const model = scheduledTasks(rounds());
    const [builtIn, daily, mail] = model.tasks;

    expect(builtIn).toMatchObject({ title: "One thing off the list", builtIn: true, on: false, waitsForIdle: true, meta: ["Every day"] });
    expect(builtIn?.remove).toBeUndefined();
    expect(daily).toMatchObject({
      title: "Every morning, list the three things on my calendar today.",
      on: true,
      failed: true,
      lastRun: "failed",
      trigger: "time",
      meta: ["Every day", "next Mon 14 Dec 07:30"],
    });
    expect(mail).toMatchObject({ trigger: "mail", readsGmail: true, failed: false });
    expect(model.round.fields.map((each) => each.key)).toEqual([
      "rounds.sources.vault",
      "rounds.interval_minutes",
      "rounds.idle_minutes",
    ]);
    expect(model.quiet.fields.map((each) => each.key)).toEqual(["rounds.quiet_start", "rounds.quiet_end"]);
    expect(model.round.title).toBe("Latest developments");
  });

  it("are created with only the values their trigger uses, a time as the backend reads it", () => {
    expect(
      newTaskInputs(rounds().fields, { prompt: "Bins", trigger: "weekly", at: "2026-12-20T19:00", query: "x", waitForIdle: true, scope: [] }),
    ).toEqual([
      { key: "task.prompt", value: "Bins" },
      { key: "task.trigger", value: "weekly" },
      { key: "task.at", value: "2026-12-20 19:00" },
      { key: "task.wait_for_idle", value: "true" },
      { key: "task.scope", values: [] },
    ]);
    expect(
      newTaskInputs(rounds().fields, { prompt: "School", trigger: "mail", at: "2026-12-20T19:00", query: "from:school.nl", waitForIdle: false, scope: ["gmail"] }),
    ).toEqual([
      { key: "task.prompt", value: "School" },
      { key: "task.trigger", value: "mail" },
      { key: "task.query", value: "from:school.nl" },
      { key: "task.wait_for_idle", value: "false" },
      { key: "task.scope", values: ["gmail"] },
    ]);
  });

  it("find the task just created", () => {
    const before = rounds();
    const after = rounds({ fields: [...before.fields, field("task-on:9", "On", "SWITCH", { value: "true" })] });
    expect(added(before, after)).toEqual(["9"]);
    expect(titleOf("  First line \n second")).toBe("First line");
    expect(["Once", "Every week", "Every hour", 'On a new mail for "x"', "On new Latest developments"].map(triggerKind)).toEqual([
      "time",
      "time",
      "interval",
      "mail",
      "developments",
    ]);
  });

  it("draw one card per task, with its switch and actions, and the run note as their tooltip", () => {
    const html = renderToStaticMarkup(<ScheduledTasks view={rounds()} disabled={false} onSave={never} onAction={never} />);

    expect(html).toContain("Your tasks <span class=\"tasks-count\">(2)</span>");
    expect(html).toContain('role="switch" aria-label="Every morning, list the three things on my calendar today."');
    expect(html).toContain('aria-label="Run now: Every morning, list the three things on my calendar today." title="Run now: at once, also outside its time or in the quiet hours. It still gives way to a reply."');
    expect(html).toContain('aria-label="Delete: When the school mails, tell me." title="Delete"');
    expect(html).not.toContain('aria-label="Delete: One thing off the list"');
    expect(html).toContain("Last run failed");
    expect(html).toContain("Reads Gmail");
    expect(html).toContain('aria-label="Run a Round now"');
    expect(html).toContain("Latest developments");
    expect(html).not.toContain("tasks-footnote");
    expect(html).toContain('title="Runs while Scheduled tasks is on"');
    expect(html).toMatch(/task-status" data-on="true"[^>]*>.*Always on<\/span>/);
    expect(html).toContain('title="Waits until you are idle"');
    expect(html).not.toContain("Skip weekends.</button>");
    expect(html).toContain("Saves what it reads and how often it runs.");
    expect(html).not.toContain("task-result ");
  });

  it("invite the first task when the user has none", () => {
    const view = rounds();
    const html = renderToStaticMarkup(
      <ScheduledTasks
        view={{ ...view, fields: view.fields.filter((each) => !["task-on:7", "task-on:8"].includes(each.key)) }}
        disabled={false}
        onSave={never}
        onAction={never}
      />,
    );

    expect(html).toContain("No tasks of your own yet.");
    expect(html).toContain("(0)");
    expect(html.match(/New task<\/button>/g)).toHaveLength(1);
  });
});
