import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { FeatureAction, FeatureField, FeatureView } from "../capture/port";
import { ScheduledTasks } from "./ScheduledTasks";
import { added, keysOf, scheduledTasks, taskInputs, titleOf, triggerKind, valuesOf } from "./scheduled";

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
      field("task.name", "Name (optional)", "TEXT", { value: "" }),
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
        note: "Every day · next Mon 14 Dec 07:30 · last run: failed: the model could not be reached",
        section: "Every morning, list the three things on my calendar t…",
      }),
      field("task-name:7", "Name (optional)", "TEXT", { value: "" }),
      field("task:7", "What it does", "LONG_TEXT", { value: DAILY, section: "Every morning, list the three things on my calendar t…" }),
      field("task-trigger:7", "Runs", "CHOICE", {
        value: "daily",
        options: [
          { value: "daily", label: "Every day" },
          { value: "mail", label: "On a new mail" },
        ],
      }),
      field("task-at:7", "At", "TEXT", { value: "2026-12-14 07:30", shownWhen: { key: "task-trigger:7", values: ["daily"] } }),
      field("task-query:7", "Mail query", "TEXT", { value: "", shownWhen: { key: "task-trigger:7", values: ["mail"] } }),
      field("task-wait:7", "Wait until you are idle", "SWITCH", { value: "true" }),
      field("task-scope:7", "May read", "MULTI", { values: [], options: [{ value: "gmail", label: "Gmail" }] }),
      field("task-on:8", "On", "SWITCH", {
        value: "true",
        note: 'On a new mail for "from:school.nl" · looks next Mon 14 Dec 01:15 · reads Gmail',
        section: "When the school mails…",
      }),
      field("task-name:8", "Name (optional)", "TEXT", { value: "School mail" }),
      field("task:8", "What it does", "LONG_TEXT", { value: "When the school mails, tell me.", section: "School mail" }),
    ],
    actions: [
      action("run", "Run now", { note: "Runs one now.", section: "Latest developments · built-in task" }),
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
      failure: "the model could not be reached",
      subtitle: undefined,
      trigger: "time",
      meta: ["Every day", "next Mon 14 Dec 07:30"],
    });
    expect(mail).toMatchObject({
      title: "School mail",
      subtitle: "When the school mails, tell me.",
      trigger: "mail",
      readsGmail: true,
      failed: false,
    });
    expect(daily?.fields.map((each) => each.key)).toEqual([
      "task-name:7",
      "task:7",
      "task-trigger:7",
      "task-at:7",
      "task-query:7",
      "task-wait:7",
      "task-scope:7",
    ]);
    expect(builtIn?.fields.map((each) => each.key)).toEqual(["task:1"]);
    expect(model.round.fields.map((each) => each.key)).toEqual([
      "rounds.sources.vault",
      "rounds.interval_minutes",
      "rounds.idle_minutes",
    ]);
    expect(model.quiet.fields.map((each) => each.key)).toEqual(["rounds.quiet_start", "rounds.quiet_end"]);
    expect(model.round.title).toBe("Latest developments");
  });

  it("are created with only the values their trigger uses, a time as the backend reads it", () => {
    const form = rounds().fields;
    const values = { name: "", prompt: "Bins", trigger: "weekly", at: "2026-12-20T19:00", query: "x", waitForIdle: true, scope: [] };
    expect(taskInputs(form, keysOf(), values)).toEqual([
      { key: "task.name", value: "" },
      { key: "task.prompt", value: "Bins" },
      { key: "task.trigger", value: "weekly" },
      { key: "task.at", value: "2026-12-20 19:00" },
      { key: "task.wait_for_idle", value: "true" },
      { key: "task.scope", values: [] },
    ]);
    expect(
      taskInputs(form, keysOf(), { ...values, name: "School", trigger: "mail", query: "from:school.nl", scope: ["gmail"] }),
    ).toContainEqual({ key: "task.query", value: "from:school.nl" });
  });

  it("that exist are edited with the same form, its values read from their fields", () => {
    const fields = rounds().fields;
    const keys = keysOf("7");
    const values = valuesOf(fields, keys);
    expect(values).toEqual({
      name: "",
      prompt: DAILY,
      trigger: "daily",
      at: "2026-12-14T07:30",
      query: "",
      waitForIdle: true,
      scope: [],
    });
    expect(taskInputs(fields, keys, { ...values, trigger: "mail", query: "from:club" })).toEqual([
      { key: "task-name:7", value: "" },
      { key: "task:7", value: DAILY },
      { key: "task-trigger:7", value: "mail" },
      { key: "task-query:7", value: "from:club" },
      { key: "task-wait:7", value: "true" },
      { key: "task-scope:7", values: [] },
    ]);
    expect(taskInputs(fields, keysOf("1"), valuesOf(fields, keysOf("1")))).toEqual([
      { key: "task:1", value: "As a private, personal assistant, pick one thing." },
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

  it("draw one card per task: its switch beside the title, its prompt as text, and its own labelled buttons", () => {
    const html = renderToStaticMarkup(<ScheduledTasks view={rounds()} disabled={false} onSave={never} onAction={never} />);

    expect(html).toContain("Your tasks <span class=\"tasks-count\">(2)</span>");
    expect(html).toContain('role="switch" aria-label="Every morning, list the three things on my calendar today."');
    expect(html).toContain('aria-label="Run now: Every morning, list the three things on my calendar today." title="Run now: at once, also outside its time or in the quiet hours. It still gives way to a reply."');
    expect(html).toMatch(/aria-label="Delete: School mail" title="Delete this task and its runs" class="hud-button sched-action hud-button-danger sched-action-delete"/);
    expect(html).not.toContain('aria-label="Delete: One thing off the list"');
    expect(html).toMatch(/class="task-switch-word" data-on="true">On<\/span><input type="checkbox" role="switch" aria-label="School mail"/);
    expect(html).toMatch(/class="task-switch-word">Off<\/span><input type="checkbox" role="switch" aria-label="One thing off the list"/);
    expect(html).toContain('<span class="task-prompt-text">Skip weekends.</span>');
    expect(html).toContain('<span class="task-prompt-text">As a private, personal assistant, pick one thing.</span>');
    expect(html).toContain('<p class="task-why m-0">Why: the model could not be reached</p>');
    expect(html).not.toContain("hud-button-quiet");
    expect(html).toContain("Last run failed");
    expect(html).toContain("Reads Gmail");
    expect(html).toContain('class="task-title m-0" aria-label="School mail" title="School mail"><span>School mail</span></h4>');
    expect(html).toContain('<span class="task-prompt-text">When the school mails, tell me.</span>');
    expect(html).toContain('title="Why: the model could not be reached"');
    expect(html).toContain("Latest developments");
    expect(html).not.toContain("tasks-footnote");
    expect(html).toMatch(/task-state-line">.*Runs while Scheduled tasks is on<\/span><span class="task-meta-text task-meta-line">A brief of what/);
    expect(html).not.toContain("Always on");
    expect(html).toContain('title="Waits until you are idle"');
    expect(html).not.toContain("<button type=\"button\" tabindex=\"-1\"");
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
