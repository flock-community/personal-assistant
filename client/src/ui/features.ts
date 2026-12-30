import type {
  FeatureField,
  FeatureFieldInput,
  FeatureView,
} from "../capture/port";

/** A Feature is listed under Installed once it is installed and set up, so it can be switched on (ADR 0069). */
export function installed(view: FeatureView): boolean {
  return view.stage === "READY";
}

/** Its state in a few words, for the list and the header. */
export function stateWord(view: FeatureView): string {
  if (view.stage === "INSTALLING") return "Installing";
  if (view.stage === "NOT_INSTALLED") return "Not installed";
  if (view.stage === "NOT_SET_UP") return "Not set up";
  if (view.waitsForRestart)
    return view.on ? "On at next start" : "Off at next start";
  if (view.on && view.waitingFor.length > 0)
    return `On · waits for ${view.waitingFor.join(", ")}`;
  if (view.on && view.crosses && !view.confirmed)
    return "Waits for your confirmation";
  return view.on ? "On" : "Off";
}

/** The chip's look for the state: on, a state that asks for something, or quiet. */
export function stateTone(view: FeatureView): "on" | "warn" | "quiet" {
  if (view.waitsForRestart || (view.on && view.crosses && !view.confirmed))
    return "warn";
  if (view.on && view.waitingFor.length === 0 && view.stage === "READY")
    return "on";
  return "quiet";
}

/** Why the switch cannot go on now; undefined when it can, or when it is on. */
export function cannotSwitchOn(view: FeatureView): string | undefined {
  if (view.on) return undefined;
  if (view.stage !== "READY") return stateWord(view);
  if (view.waitingFor.length > 0)
    return `Needs ${view.waitingFor.join(", ")} on`;
  return undefined;
}

/** Switching it on first asks the user to confirm what it reaches. */
export function needsConfirmation(view: FeatureView): boolean {
  return view.crosses && !view.confirmed;
}

/** The status line, with the time it speaks of in the user's own time. */
export function statusLine(view: FeatureView): string | undefined {
  if (!view.status) return undefined;
  return view.statusAt
    ? `${view.status}: ${new Date(view.statusAt).toLocaleString()}`
    : view.status;
}

/** A field the settings form edits and saves; a secret has its own buttons and a fixed value, prose or a link none. */
export function editable(field: FeatureField): boolean {
  return (
    field.kind !== "SECRET" &&
    field.kind !== "FIXED" &&
    field.kind !== "PROSE" &&
    field.kind !== "LINK" &&
    field.locked === undefined
  );
}

/** What the form holds for a field: a changed value, or the Feature's. */
export type Draft = Record<string, string | string[]>;

export function shownValue(field: FeatureField, draft: Draft): string {
  const changed = draft[field.key];
  return typeof changed === "string" ? changed : (field.value ?? "");
}

export function shownValues(field: FeatureField, draft: Draft): string[] {
  const changed = draft[field.key];
  return Array.isArray(changed) ? changed : field.values;
}

/** The headings of the parts of a Feature's settings, in order; undefined is the part without one. */
export function sections(view: FeatureView): (string | undefined)[] {
  const headings = [
    ...view.fields.map((field) => field.section),
    ...view.actions.filter((action) => action.place === "SETTINGS").map((action) => action.section),
  ];
  return headings.length === 0 ? [undefined] : [...new Set(headings)];
}

/** Whether the field applies to the values the form holds now. */
export function applies(field: FeatureField, fields: FeatureField[], draft: Draft): boolean {
  const when = field.shownWhen;
  const other = when && fields.find((candidate) => candidate.key === when.key);
  return !when || (other !== undefined && when.values.includes(shownValue(other, draft)));
}

/** Why a value cannot be saved, or undefined when it can. */
export function invalid(field: FeatureField, draft: Draft): string | undefined {
  if (field.kind !== "NUMBER" || !(field.key in draft)) return undefined;
  const text = shownValue(field, draft).trim();
  const number = Number(text);
  if (text === "" || !Number.isInteger(number)) return "A whole number.";
  if (field.min !== undefined && number < field.min)
    return `At least ${field.min}.`;
  if (field.max !== undefined && number > field.max)
    return `At most ${field.max}.`;
  return undefined;
}

/** The changed values to save: only what the user changed, so a value the view no longer lists stays as it is. */
export function inputs(
  fields: FeatureField[],
  draft: Draft,
): FeatureFieldInput[] {
  return fields
    .filter((field) => field.key in draft && editable(field))
    .map((field) =>
      field.kind === "MULTI"
        ? { key: field.key, values: shownValues(field, draft) }
        : { key: field.key, value: shownValue(field, draft) },
    );
}

/** The text of a 400 invalid-fields: the key, then ": ", then why. */
export function refusedKey(
  problem: string,
  view: FeatureView,
): string | undefined {
  const at = problem.indexOf(": ");
  const key = at > 0 ? problem.slice(0, at) : undefined;
  // Only a field of this Feature: a sentence such as "No Round ran: ..." is about the Feature, not a field.
  return view.fields.some((field) => field.key === key) ? key : undefined;
}

export const GROUPS: { group: FeatureView["group"]; label: string }[] = [
  { group: "CONNECTORS", label: "Connectors" },
  { group: "VOICE", label: "Voice" },
  { group: "LOCAL", label: "Local" },
];

/** The Features of a tab that match the search, by name or summary, in the order the page lists them: by group. */
export function shown(
  views: FeatureView[],
  tab: "installed" | "available",
  query: string,
): FeatureView[] {
  const words = query.trim().toLowerCase();
  const order = (view: FeatureView) =>
    GROUPS.findIndex(({ group }) => group === view.group);
  return views
    .filter(
      (view) =>
        installed(view) === (tab === "installed") &&
        (words === "" ||
          `${view.name} ${view.summary}`.toLowerCase().includes(words)),
    )
    .sort((a, b) => order(a) - order(b));
}
