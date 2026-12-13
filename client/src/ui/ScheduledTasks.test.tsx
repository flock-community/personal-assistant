import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { FeatureAction, FeatureField, FeatureView } from "../capture/port";
import { ScheduledTasks } from "./ScheduledTasks";
import { added, newTaskInputs, scheduledTasks, titleOf } from "./scheduled";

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
      field("task.at", "At", "TEXT", { value: "" }),
      field("task.query", "Mail query", "TEXT", { value: "" }),
      field("task.wait_for_idle", "Wait until you are idle", "SWITCH", { value: "true" }),
      field("task.scope", "May read", "MULTI", { options: [{ value: "gmail", label: "Gmail", note: "The inbox." }] }),
      field("task:1", "One thing off the list", "TEXT", {
        value: "As a private, personal assistant, pick one thing.",
        note: "Every day · off · waits until you are idle",
      }),
      field("task-on:1", "On", "SWITCH", { value: "false" }),
      field("task:7", "Every morning, list the three things on my calendar t…", "TEXT", {
        value: DAILY,
        note: "Every day · next Mon 14 Dec 07:30 · last run: failed",
      }),
      field("task-on:7", "On", "SWITCH", { value: "true" }),
      field("task:8", "When the school mails…", "TEXT", {
        value: "When the school mails, tell me.",
        note: 'On a new mail for "from:school.nl" · looks next Mon 14 Dec 01:15 · reads Gmail',
      }),
      field("task-on:8", "On", "SWITCH", { value: "true" }),
    ],
    actions: [
      action("run", "Run a Round now", { note: "Runs one now." }),
      action("run-task", "Run now: One thing off the list", { argument: "1", note: "Runs it now, also outside its time." }),
      action("run-task", "Run now: Every morning…", { argument: "7", note: "Runs it now, also outside its time." }),
      action("delete-task", "Delete: Every morning…", { argument: "7", confirm: "Delete this task and its runs?" }),
      action("run-task", "Run now: When the school mails…", { argument: "8", note: "Runs it now, also outside its time." }),
      action("delete-task", "Delete: When the school mails…", { argument: "8", confirm: "Delete this task and its runs?" }),
    ],
    ...patch,
  };
}

const never = () => new Promise<never>(() => {});

describe("the tasks of Scheduled tasks", () => {
  it("are read from the Feature's fields: a title from the prompt's first line, the line without what the card says otherwise", () => {
    const model = scheduledTasks(rounds());
    const [builtIn, daily, mail] = model.tasks;

    expect(builtIn).toMatchObject({ title: "One thing off the list", builtIn: true, on: false, meta: ["Every day", "waits until you are idle"] });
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
    expect(model.quiet.map((each) => each.key)).toEqual(["rounds.quiet_start", "rounds.quiet_end"]);
    expect(model.runNote).toBe("Runs it now, also outside its time.");
  });

  it("are created with only the values their trigger uses, a time as the backend reads it", () => {
    expect(
      newTaskInputs({ prompt: "Bins", trigger: "weekly", at: "2026-12-20T19:00", query: "x", waitForIdle: true, scope: [] }),
    ).toEqual([
      { key: "task.prompt", value: "Bins" },
      { key: "task.trigger", value: "weekly" },
      { key: "task.at", value: "2026-12-20 19:00" },
      { key: "task.wait_for_idle", value: "true" },
      { key: "task.scope", values: [] },
    ]);
    expect(
      newTaskInputs({ prompt: "School", trigger: "mail", at: "2026-12-20T19:00", query: "from:school.nl", waitForIdle: false, scope: ["gmail"] }),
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
    const after = rounds({ fields: [...before.fields, field("task:9", "Bins", "TEXT", { value: "Bins" })] });
    expect(added(before, after)).toEqual(["9"]);
    expect(titleOf("  First line \n second")).toBe("First line");
  });

  it("draw one card per task, with its switch and actions, and the run note once", () => {
    const html = renderToStaticMarkup(<ScheduledTasks view={rounds()} disabled={false} onSave={never} onAction={never} />);

    expect(html).toContain("Your tasks <span class=\"tasks-count\">(2)</span>");
    expect(html).toContain('role="switch" aria-label="Every morning, list the three things on my calendar today."');
    expect(html).toContain('aria-label="Run now: Every morning…" title="Run now"');
    expect(html).toContain('aria-label="Delete: When the school mails…" title="Delete"');
    expect(html).not.toContain('aria-label="Delete: One thing off the list"');
    expect(html).toContain("Last run failed");
    expect(html).toContain("Reads Gmail");
    expect(html).toContain('aria-label="Run a Round now"');
    expect(html).toContain("Latest developments");
    expect(html.match(/Runs it now, also outside its time\./g)).toHaveLength(1);
    expect(html).not.toContain("Skip weekends.</button>");
  });

  it("invite the first task when the user has none", () => {
    const view = rounds();
    const html = renderToStaticMarkup(
      <ScheduledTasks
        view={{ ...view, fields: view.fields.filter((each) => !["task:7", "task:8"].includes(each.key)) }}
        disabled={false}
        onSave={never}
        onAction={never}
      />,
    );

    expect(html).toContain("No tasks of your own yet.");
    expect(html).toContain("(0)");
  });
});
