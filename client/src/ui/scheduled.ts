import type {
  FeatureAction,
  FeatureField,
  FeatureFieldInput,
  FeatureView,
} from "../capture/port";
import { applies } from "./features";

/** The Feature whose Settings the client draws as a list of tasks (ADR 0080). */
export const SCHEDULED_TASKS = "rounds";

const SWITCH = "task-on:";
/** Every key of a task, of the form for a new one or of one that exists, starts so. */
const TASK = "task";
const QUIET = ["rounds.quiet_start", "rounds.quiet_end"];
/** The switch of Latest developments alone; the Feature's switch starts and stops every task. */
const DEVELOPMENTS = "rounds.developments";

/** One task as its card shows it, read from the fields and actions the backend gives for it. */
export interface ScheduledTask {
  id: string;
  /** The name the user gave it, or else the start of its prompt. */
  title: string;
  /** The prompt's first line, said under a name; absent when the title is the prompt. */
  subtitle?: string;
  prompt: string;
  /** Its fields, by part: what its editor edits. A built-in task has only its prompt. */
  fields: FeatureField[];
  switchKey: string;
  on: boolean;
  /** The parts of its line that say when it runs, without "off" (its switch says that) and its last run. */
  meta: string[];
  trigger: TriggerKind;
  lastRun?: string;
  /** Why its last run failed, as the backend words it. */
  failure?: string;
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
    switchKey: string;
    on: boolean;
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
  const [lastRun, ...why] =
    parts
      .find((part) => part.startsWith(LAST_RUN))
      ?.slice(LAST_RUN.length)
      .split(": ") ?? [];
  const of = (kind: string) =>
    view.actions.find((action) => action.id === kind && action.argument === id);
  const remove = of("delete-task");
  const keys = keysOf(id);
  const fields = view.fields.filter((field) => Object.values(keys).includes(field.key));
  const value = (part: Part) => fields.find((field) => field.key === keys[part])?.value ?? "";
  const prompt = value("prompt");
  const name = value("name");
  const heading = headingOf(toggle.section) ?? id;
  return {
    id,
    title: name || (remove ? titleOf(prompt) || heading : heading),
    subtitle: name ? titleOf(prompt) : undefined,
    prompt,
    fields,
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
    failure: why.length > 0 ? why.join(": ") : undefined,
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
    !field.key.startsWith(TASK) &&
    !QUIET.includes(field.key) &&
    field.key !== DEVELOPMENTS &&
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
      switchKey: DEVELOPMENTS,
      on: value(DEVELOPMENTS) === "true",
      brief: view.fields.find((field) => field.key === "brief"),
      run,
      every: value("rounds.interval_minutes"),
      idle: value("rounds.idle_minutes"),
    },
    quiet: { title: quiet[0]?.section ?? "Quiet hours", fields: quiet },
    form: view.fields.filter((field) => Object.values(keysOf()).includes(field.key)),
  };
}

/** A datetime-local value (2026-12-17T09:00) as the backend reads a time: 2026-12-17 09:00. */
export function backendTime(local: string): string {
  return local.replace("T", " ");
}

/** The parts of a task its form edits. */
export type Part = "name" | "prompt" | "trigger" | "at" | "query" | "wait" | "scope" | "acts";

/** The keys of a task's parts: of the form for a new task, or, with its id, of a task that exists. */
export function keysOf(id?: string): Record<Part, string> {
  return id === undefined
    ? {
        name: "task.name",
        prompt: "task.prompt",
        trigger: "task.trigger",
        at: "task.at",
        query: "task.query",
        wait: "task.wait_for_idle",
        scope: "task.scope",
        acts: "task.acts",
      }
    : {
        name: `task-name:${id}`,
        prompt: `task:${id}`,
        trigger: `task-trigger:${id}`,
        at: `task-at:${id}`,
        query: `task-query:${id}`,
        wait: `task-wait:${id}`,
        scope: `task-scope:${id}`,
        acts: `task-acts:${id}`,
      };
}

/** The values of a task's form: a time as datetime-local gives it. */
export interface TaskValues {
  name: string;
  prompt: string;
  trigger: string;
  at: string;
  query: string;
  waitForIdle: boolean;
  scope: string[];
  /** What it may change: one of the options of the backend. */
  acts: string;
}

/** The values a task's fields hold: empty for the form for a new task. */
export function valuesOf(fields: FeatureField[], keys: Record<Part, string>): TaskValues {
  const field = (part: Part) => fields.find((each) => each.key === keys[part]);
  return {
    name: field("name")?.value ?? "",
    prompt: field("prompt")?.value ?? "",
    trigger: field("trigger")?.value || "once",
    at: (field("at")?.value ?? "").replace(" ", "T"),
    query: field("query")?.value ?? "",
    waitForIdle: field("wait")?.value !== "false",
    scope: field("scope")?.values ?? [],
    acts: field("acts")?.value ?? "",
  };
}

/** Whether a part of a task's form applies to the trigger chosen, as the backend's condition says. */
export function shownFor(
  fields: FeatureField[],
  keys: Record<Part, string>,
  part: Part,
  trigger: string,
): boolean {
  const field = fields.find((each) => each.key === keys[part]);
  return field !== undefined && applies(field, fields, { [keys.trigger]: trigger });
}

/** The values a task is saved with: those of the parts it has, and of those only what its trigger uses. */
export function taskInputs(
  fields: FeatureField[],
  keys: Record<Part, string>,
  task: TaskValues,
): FeatureFieldInput[] {
  const has = (part: Part) => fields.some((field) => field.key === keys[part]);
  const shown = (part: Part) => shownFor(fields, keys, part, task.trigger);
  return [
    ...(has("name") ? [{ key: keys.name, value: task.name }] : []),
    { key: keys.prompt, value: task.prompt },
    ...(has("trigger") ? [{ key: keys.trigger, value: task.trigger }] : []),
    ...(shown("at") ? [{ key: keys.at, value: backendTime(task.at) }] : []),
    ...(shown("query") ? [{ key: keys.query, value: task.query }] : []),
    ...(has("wait") ? [{ key: keys.wait, value: String(task.waitForIdle) }] : []),
    ...(has("scope") ? [{ key: keys.scope, values: task.scope }] : []),
    ...(has("acts") ? [{ key: keys.acts, value: task.acts }] : []),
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
