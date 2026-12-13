import type {
  FeatureAction,
  FeatureField,
  FeatureFieldInput,
  FeatureView,
} from "../capture/port";

/** The Feature whose Settings the client draws as a list of tasks (ADR 0079). */
export const SCHEDULED_TASKS = "rounds";

const PROMPT = "task:";
const SWITCH = "task-on:";
const FORM = "task.";
const QUIET = ["rounds.quiet_start", "rounds.quiet_end"];

/** One task as its card shows it, read from the fields and actions the backend gives for it. */
export interface ScheduledTask {
  id: string;
  title: string;
  prompt: string;
  promptKey: string;
  switchKey: string;
  on: boolean;
  /** The parts of its line that say when it runs, without "off" (its switch says that) and its last run. */
  meta: string[];
  trigger: "mail" | "time";
  lastRun?: string;
  failed: boolean;
  readsGmail: boolean;
  builtIn: boolean;
  run?: FeatureAction;
  remove?: FeatureAction;
}

export interface ScheduledTasksModel {
  tasks: ScheduledTask[];
  /** The built-in Round: its own settings, its brief and Run now. */
  round: {
    fields: FeatureField[];
    brief?: FeatureField;
    run?: FeatureAction;
    every?: string;
    idle?: string;
  };
  quiet: FeatureField[];
  form: FeatureField[];
  /** Said once under the list, not on every card. */
  runNote?: string;
}

const LAST_RUN = "last run: ";

/** The first line of a prompt: the card's title. The card clamps it to two lines. */
export function titleOf(prompt: string): string {
  return prompt.trim().split("\n")[0]?.trim() ?? "";
}

function task(field: FeatureField, view: FeatureView): ScheduledTask {
  const id = field.key.slice(PROMPT.length);
  const parts = (field.note ?? "").split(" · ").filter((part) => part !== "");
  const lastRun = parts
    .find((part) => part.startsWith(LAST_RUN))
    ?.slice(LAST_RUN.length);
  const remove = view.actions.find(
    (action) => action.id === "delete-task" && action.argument === id,
  );
  const prompt = field.value ?? "";
  return {
    id,
    title: remove ? titleOf(prompt) || field.label : field.label,
    prompt,
    promptKey: field.key,
    switchKey: `${SWITCH}${id}`,
    on:
      view.fields.find((other) => other.key === `${SWITCH}${id}`)?.value ===
      "true",
    meta: parts.filter(
      (part) =>
        part !== "off" && part !== "reads Gmail" && !part.startsWith(LAST_RUN),
    ),
    trigger: parts[0]?.startsWith("On a new mail") ? "mail" : "time",
    lastRun,
    failed: lastRun === "failed" || lastRun === "expired",
    readsGmail: parts.includes("reads Gmail"),
    builtIn: remove === undefined,
    run: view.actions.find(
      (action) => action.id === "run-task" && action.argument === id,
    ),
    remove,
  };
}

/** Splits the Feature's generic fields and actions into the parts the Scheduled tasks page draws. */
export function scheduledTasks(view: FeatureView): ScheduledTasksModel {
  const value = (key: string) =>
    view.fields.find((field) => field.key === key)?.value;
  const own = (field: FeatureField) =>
    !field.key.startsWith(PROMPT) &&
    !field.key.startsWith(SWITCH) &&
    !field.key.startsWith(FORM) &&
    !QUIET.includes(field.key) &&
    field.key !== "brief";
  const tasks = view.fields
    .filter((field) => field.key.startsWith(PROMPT))
    .map((field) => task(field, view));
  return {
    tasks,
    round: {
      fields: view.fields.filter(own),
      brief: view.fields.find((field) => field.key === "brief"),
      run: view.actions.find((action) => action.id === "run"),
      every: value("rounds.interval_minutes"),
      idle: value("rounds.idle_minutes"),
    },
    quiet: view.fields.filter((field) => QUIET.includes(field.key)),
    form: view.fields.filter((field) => field.key.startsWith(FORM)),
    runNote: view.actions.find((action) => action.id === "run-task")?.note,
  };
}

export type Trigger = "once" | "hourly" | "daily" | "weekly" | "mail" | "developments";

/** Whether the trigger runs at a time the user sets: then the form asks for it. */
export function timed(trigger: string): boolean {
  return ["once", "hourly", "daily", "weekly"].includes(trigger);
}

/** A datetime-local value (2026-12-17T09:00) as the backend reads a time: 2026-12-17 09:00. */
export function backendTime(local: string): string {
  return local.replace("T", " ");
}

export interface NewTask {
  prompt: string;
  trigger: string;
  at: string;
  query: string;
  waitForIdle: boolean;
  /** The connectors it may read: Gmail, or none. */
  scope: string[];
}

/** The values a new task is saved with: only those its trigger uses. */
export function newTaskInputs(task: NewTask): FeatureFieldInput[] {
  return [
    { key: "task.prompt", value: task.prompt },
    { key: "task.trigger", value: task.trigger },
    ...(timed(task.trigger) && task.at !== ""
      ? [{ key: "task.at", value: backendTime(task.at) }]
      : []),
    ...(task.trigger === "mail" ? [{ key: "task.query", value: task.query }] : []),
    { key: "task.wait_for_idle", value: String(task.waitForIdle) },
    { key: "task.scope", values: task.scope },
  ];
}

/** The ids of the tasks in `after` that `before` did not have: the one just created. */
export function added(before: FeatureView, after: FeatureView): string[] {
  const ids = (view: FeatureView) =>
    view.fields
      .filter((field) => field.key.startsWith(PROMPT))
      .map((field) => field.key.slice(PROMPT.length));
  const known = new Set(ids(before));
  return ids(after).filter((id) => !known.has(id));
}
