import type {
  FeatureAction,
  FeatureField,
  FeatureFieldInput,
  FeatureView,
} from "../capture/port";
import { applies } from "./features";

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
  promptField?: FeatureField;
  switchKey: string;
  on: boolean;
  /** The parts of its line that say when it runs, without "off" (its switch says that) and its last run. */
  meta: string[];
  trigger: TriggerKind;
  lastRun?: string;
  failed: boolean;
  readsGmail: boolean;
  waitsForIdle: boolean;
  builtIn: boolean;
  run?: FeatureAction;
  remove?: FeatureAction;
}

export interface ScheduledTasksModel {
  tasks: ScheduledTask[];
  /** The built-in Round: its own settings, its brief and Run now. */
  round: {
    title: string;
    fields: FeatureField[];
    brief?: FeatureField;
    run?: FeatureAction;
    every?: string;
    idle?: string;
  };
  quiet: { title: string; fields: FeatureField[] };
  form: FeatureField[];
}

const LAST_RUN = "last run: ";
const WAITS = "waits until you are idle";

/** What starts a task, for its icon: read from the first part of its line, which names the trigger. */
export type TriggerKind = "time" | "interval" | "mail" | "developments";

export function triggerKind(line: string): TriggerKind {
  if (line.startsWith("On a new mail")) return "mail";
  if (line.startsWith("On new")) return "developments";
  if (line === "Every hour") return "interval";
  return "time";
}

/** The first line of a prompt: the card's title. The card clamps it to two lines. */
export function titleOf(prompt: string): string {
  return prompt.trim().split("\n")[0]?.trim() ?? "";
}

/** A section heading without what the card says otherwise, such as " · built-in task" (its chip). */
function headingOf(section: string | undefined): string | undefined {
  return section?.split(" · ")[0];
}

function task(toggle: FeatureField, view: FeatureView): ScheduledTask {
  const id = toggle.key.slice(SWITCH.length);
  const parts = (toggle.note ?? "").split(" · ").filter((part) => part !== "");
  const lastRun = parts
    .find((part) => part.startsWith(LAST_RUN))
    ?.slice(LAST_RUN.length);
  const of = (kind: string) =>
    view.actions.find((action) => action.id === kind && action.argument === id);
  const remove = of("delete-task");
  const promptField = view.fields.find((field) => field.key === `${PROMPT}${id}`);
  const prompt = promptField?.value ?? "";
  const heading = headingOf(toggle.section) ?? id;
  return {
    id,
    title: remove ? titleOf(prompt) || heading : heading,
    prompt,
    promptField,
    switchKey: toggle.key,
    on: toggle.value === "true",
    meta: parts.filter(
      (part) =>
        part !== "off" &&
        part !== "reads Gmail" &&
        part !== WAITS &&
        !part.startsWith(LAST_RUN),
    ),
    trigger: triggerKind(parts[0] ?? ""),
    lastRun,
    failed: lastRun === "failed" || lastRun === "expired",
    readsGmail: parts.includes("reads Gmail"),
    waitsForIdle: parts.includes(WAITS),
    builtIn: remove === undefined,
    run: of("run-task"),
    remove,
  };
}

/** Splits the Feature's fields and actions into the parts the Scheduled tasks page draws. */
export function scheduledTasks(view: FeatureView): ScheduledTasksModel {
  const value = (key: string) =>
    view.fields.find((field) => field.key === key)?.value;
  const own = (field: FeatureField) =>
    !field.key.startsWith(PROMPT) &&
    !field.key.startsWith(SWITCH) &&
    !field.key.startsWith(FORM) &&
    !QUIET.includes(field.key) &&
    field.key !== "brief";
  const run = view.actions.find((action) => action.id === "run");
  const quiet = view.fields.filter((field) => QUIET.includes(field.key));
  return {
    tasks: view.fields
      .filter((field) => field.key.startsWith(SWITCH))
      .map((field) => task(field, view)),
    round: {
      title: headingOf(run?.section) ?? "Latest developments",
      fields: view.fields.filter(own),
      brief: view.fields.find((field) => field.key === "brief"),
      run,
      every: value("rounds.interval_minutes"),
      idle: value("rounds.idle_minutes"),
    },
    quiet: { title: quiet[0]?.section ?? "Quiet hours", fields: quiet },
    form: view.fields.filter((field) => field.key.startsWith(FORM)),
  };
}

/** A datetime-local value (2026-12-17T09:00) as the backend reads a time: 2026-12-17 09:00. */
export function backendTime(local: string): string {
  return local.replace("T", " ");
}

/** The values of the new-task form, by key: a time as datetime-local gives it, Gmail as a switch. */
export interface NewTask {
  prompt: string;
  trigger: string;
  at: string;
  query: string;
  waitForIdle: boolean;
  scope: string[];
}

/** Whether a field of the new-task form applies to the trigger chosen, as the backend's condition says. */
export function shownFor(form: FeatureField[], key: string, trigger: string): boolean {
  const field = form.find((each) => each.key === key);
  return field !== undefined && applies(field, form, { "task.trigger": trigger });
}

/** The values a new task is saved with: only those its trigger uses. */
export function newTaskInputs(form: FeatureField[], task: NewTask): FeatureFieldInput[] {
  const shown = (key: string) => shownFor(form, key, task.trigger);
  return [
    { key: "task.prompt", value: task.prompt },
    { key: "task.trigger", value: task.trigger },
    ...(shown("task.at") && task.at !== ""
      ? [{ key: "task.at", value: backendTime(task.at) }]
      : []),
    ...(shown("task.query") ? [{ key: "task.query", value: task.query }] : []),
    { key: "task.wait_for_idle", value: String(task.waitForIdle) },
    { key: "task.scope", values: task.scope },
  ];
}

/** The ids of the tasks in `after` that `before` did not have: the one just created. */
export function added(before: FeatureView, after: FeatureView): string[] {
  const ids = (view: FeatureView) =>
    view.fields
      .filter((field) => field.key.startsWith(SWITCH))
      .map((field) => field.key.slice(SWITCH.length));
  const known = new Set(ids(before));
  return ids(after).filter((id) => !known.has(id));
}
