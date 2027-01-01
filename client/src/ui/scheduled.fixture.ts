import type { FeatureAction, FeatureField, FeatureView } from "../capture/port";

/** The Scheduled tasks Feature as the backend sends it: quiet hours, the built-in tasks and two of the user's own. */
export const field = (key: string, label: string, kind: FeatureField["kind"], patch: Partial<FeatureField> = {}): FeatureField => ({
  key,
  label,
  kind,
  values: [],
  options: [],
  ...patch,
});

export const action = (id: string, label: string, patch: Partial<FeatureAction> = {}): FeatureAction => ({
  id,
  label,
  place: "SETTINGS",
  primary: false,
  enabled: true,
  ...patch,
});

export const DAILY = "Every morning, list the three things on my calendar today.\nSkip weekends.";

export function rounds(patch: Partial<FeatureView> = {}): FeatureView {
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
      field("rounds.developments", "On", "SWITCH", { value: "true" }),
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
      field("task.acts", "May change", "CHOICE", { value: "nothing", options: [{ value: "nothing", label: "Only write me a message" }, { value: "merge", label: "Merge safe sync conflicts itself, ask for the rest" }] }),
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
      field("task-acts:7", "May change", "CHOICE", { value: "merge", options: [{ value: "nothing", label: "Only write me a message" }, { value: "merge", label: "Merge safe sync conflicts itself, ask for the rest" }] }),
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
