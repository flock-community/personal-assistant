import type { HarnessValue, HarnessValues, HarnessView } from "../capture/port";

/**
 * The settings page (ADR 0036): each Harness Setting the client shows, by its key in config.toml. The backend checks
 * every value again; the ranges here only keep the inputs honest.
 */
export type FieldKind = "switch" | "count" | "number" | "text";

export interface Field {
  key: string;
  label: string;
  kind: FieldKind;
  hint?: string;
  /** The key of a switch: the field is shown only while that switch is on in the draft. */
  shownWhen?: string;
  /** A tuning knob most users leave alone: the page keeps it under Advanced settings. */
  advanced?: boolean;
  min?: number;
  max?: number;
  step?: number;
  unit?: string;
}

export interface Section {
  id: string;
  title: string;
  hint?: string;
  fields: Field[];
}

const tokens = (key: string, label: string, hint?: string, min = 0): Field => ({
  key,
  label,
  kind: "count",
  min,
  max: 1_048_576,
  unit: "tokens",
  hint,
  advanced: true,
});

export const SECTIONS: Section[] = [
  {
    id: "inference",
    title: "Inference",
    fields: [
      {
        key: "inference.enable_thinking",
        label: "Think before replying",
        kind: "switch",
        hint: "Qwen writes about 4 times the tokens and takes about 10 times as long on a short reply.",
      },
    ],
  },
  {
    id: "place",
    title: "Place",
    fields: [
      { key: "place.location", label: "Location", kind: "text", hint: "The place name System Framing gives." },
      { key: "place.zone", label: "Time zone", kind: "text", hint: "An IANA name, such as Europe/Athens." },
    ],
  },
  {
    id: "onboarding",
    title: "Onboarding",
    fields: [
      { key: "onboarding.user_messages", label: "User messages", kind: "count", min: 1, max: 100, advanced: true },
      { key: "onboarding.minutes", label: "Minutes", kind: "count", min: 1, max: 1440, unit: "min", advanced: true },
    ],
  },
  {
    id: "context",
    title: "Context budgets",
    hint: "Context Assembly's budgets in tokens. Part 5 gets what the window has left after the others.",
    fields: [
      tokens("context.window", "Window", "The model's context window.", 1024),
      tokens("context.reply", "Reply", undefined, 1),
      tokens("context.framing", "Framing"),
      tokens("context.preferences", "Preferences"),
      tokens("context.backstory", "Backstory"),
      tokens("context.thread", "Thread"),
      tokens("context.recalled", "Recalled Facts"),
      tokens("context.session_state", "Session state"),
      { key: "context.min_turns", label: "Minimum turns", kind: "count", min: 0, max: 1000, advanced: true },
      { key: "context.drop_block", label: "Drop block", kind: "count", min: 1, max: 1000, unit: "turns", advanced: true },
      tokens("context.part5_floor", "Part 5 floor"),
      tokens("context.chunk", "Chunk", "Long input is split into chunks of this size.", 1),
      tokens("context.calendar", "Calendar block"),
      tokens("context.vault", "Vault block", "The notes you changed last. Part 5 keeps it while no Vault is in use."),
      tokens("context.connector_result", "Connector result", "A longer Connector result is cut to this.", 1),
    ],
  },
  {
    id: "recall",
    title: "Recall",
    fields: [
      { key: "context.recall.limit", label: "Facts per turn", kind: "count", min: 1, max: 1000, advanced: true },
      { key: "context.recall.min_score", label: "Minimum keyword score", kind: "number", min: 0, max: 1000, step: 0.01, advanced: true },
      { key: "context.recall.max_distance", label: "Maximum vector distance", kind: "number", min: 0, max: 2, step: 0.01, advanced: true },
      { key: "context.recall.window_turns", label: "Window turns", kind: "count", min: 0, max: 100, advanced: true },
    ],
  },
  {
    id: "parts",
    title: "Context parts",
    hint: "Switch a part off to compare replies without it.",
    fields: [
      { key: "context.parts.backstory", label: "Backstory", kind: "switch", advanced: true },
      { key: "context.parts.recalled", label: "Recalled Facts", kind: "switch", advanced: true },
      { key: "context.parts.session_state", label: "Session state", kind: "switch", advanced: true },
      { key: "context.parts.thread_summaries", label: "Thread summaries", kind: "switch", advanced: true },
    ],
  },
  {
    id: "calendar",
    title: "Calendar",
    fields: [{ key: "calendar.days", label: "Days ahead", kind: "count", min: 1, max: 60, unit: "days" }],
  },
  {
    id: "mail-assist",
    title: "Mail assist",
    hint: "What the assistant stores about your mail, and when its background task runs. It runs only while Gmail is on. The prefetch sends your mail to the local model in the background and is off until you switch it on.",
    fields: [
      { key: "mail_assist.summary.cap", label: "Summaries kept", kind: "count", min: 1, max: 10000, unit: "mails", advanced: true },
      { key: "mail_assist.summary.ttl_days", label: "Summary lifetime", kind: "count", min: 1, max: 365, unit: "days", advanced: true },
      { key: "mail_assist.verdict.cap", label: "Verdicts kept", kind: "count", min: 1, max: 10000, unit: "mails", advanced: true },
      { key: "mail_assist.verdict.ttl_days", label: "Verdict lifetime", kind: "count", min: 1, max: 365, unit: "days", advanced: true },
      { key: "mail_assist.draft.cap", label: "Drafts kept", kind: "count", min: 1, max: 10000, unit: "mails", hint: "A new draft over this is refused. No draft is deleted to make room.", advanced: true },
      { key: "mail_assist.draft.ttl_days", label: "Draft lifetime", kind: "count", min: 1, max: 365, unit: "days", advanced: true },
      { key: "mail_assist.wake_minutes", label: "Wake every", kind: "count", min: 1, max: 1440, unit: "min", advanced: true },
      { key: "mail_assist.sweep_every_hours", label: "Delete old rows every", kind: "count", min: 1, max: 168, unit: "h", advanced: true },
      { key: "mail_assist.summarize_on_open", label: "Summarise and check on open", kind: "switch", hint: "Summarise and check a mail when you open it. Off: press the button in the mail." },
      { key: "mail_assist.prefetch", label: "Prefetch", kind: "switch", hint: "Summarise and check new mail in the background, before you open it." },
      { key: "mail_assist.prefetch_every_hours", label: "Prefetch every", kind: "count", min: 1, max: 168, unit: "h", shownWhen: "mail_assist.prefetch", advanced: true },
      { key: "mail_assist.prefetch_max_mails", label: "Mails per prefetch", kind: "count", min: 1, max: 200, unit: "mails", shownWhen: "mail_assist.prefetch", advanced: true },
    ],
  },
  {
    id: "rounds",
    title: "Rounds",
    hint: "While you are idle, the assistant reads your changed Vault notes, their open checkboxes and the next day's calendar, and writes itself a short brief of the latest developments that it reads in your next conversation. A Round never acts. It sends that data to the local model in the background and is off until you switch it on.",
    fields: [
      { key: "rounds.enabled", label: "Rounds", kind: "switch" },
      { key: "rounds.interval_minutes", label: "Every", kind: "count", min: 15, max: 1440, unit: "min", shownWhen: "rounds.enabled", advanced: true },
      { key: "rounds.idle_minutes", label: "After you are idle for", kind: "count", min: 0, max: 1440, unit: "min", shownWhen: "rounds.enabled", advanced: true },
      { key: "rounds.quiet_start", label: "Quiet from", kind: "count", min: 0, max: 23, unit: "h", shownWhen: "rounds.enabled" },
      { key: "rounds.quiet_end", label: "Quiet until", kind: "count", min: 0, max: 23, unit: "h", shownWhen: "rounds.enabled" },
      { key: "rounds.lookback_hours", label: "Read notes changed in the last", kind: "count", min: 1, max: 720, unit: "h", advanced: true },
      { key: "rounds.max_round_seconds", label: "Stop a Round after", kind: "count", min: 10, max: 1800, unit: "s", advanced: true },
      { key: "rounds.sources.vault", label: "Read changed notes", kind: "switch" },
      { key: "rounds.sources.note_tasks", label: "Read open checkboxes in notes", kind: "switch" },
      { key: "rounds.sources.calendar", label: "Read the calendar", kind: "switch" },
      { key: "rounds.sources.mail", label: "Read the newest inbox mails", kind: "switch", hint: "Asks Gmail for the inbox in the background. Only the sender, subject, snippet or stored summary reach the model." },
    ],
  },
  {
    id: "attachments",
    title: "Attachments",
    hint: "Images, videos and files you send with a message. The model server does not say what the model takes: switch these to match the model you serve. A model that cannot take one is told the file's name, type and size instead.",
    fields: [
      { key: "attachments.vision", label: "The model sees images", kind: "switch" },
      { key: "attachments.video", label: "The model watches videos", kind: "switch", hint: "Few local servers take video. Sent as a video_url part, as vLLM and the Qwen-VL servers read it." },
      { key: "attachments.max_per_message", label: "Files per message", kind: "count", min: 1, max: 50, advanced: true },
      { key: "attachments.max_file_mb", label: "Largest file", kind: "count", min: 1, max: 512, unit: "MiB", advanced: true },
      { key: "attachments.max_video_mb", label: "Largest video", kind: "count", min: 1, max: 512, unit: "MiB", advanced: true },
      tokens("attachments.document_tokens", "Document text", "The most of one document's text the model reads."),
    ],
  },
  {
    id: "transcription",
    title: "Transcription",
    hint: "Whisper on the laptop. The switch and the model are in the Transcription section.",
    fields: [
      {
        key: "transcription.idle_minutes",
        label: "Stop Whisper after",
        kind: "count",
        min: 0,
        max: 1440,
        unit: "min",
        hint: "With nothing to transcribe for this long, the backend stops the Whisper server and its memory is free. 0 stops it as soon as each transcription is done; the next one loads the model again, in about a second.",
        advanced: true,
      },
    ],
  },
  {
    id: "connectors",
    title: "Connectors",
    hint: "A Connector also needs its credentials. Every call still asks for an Approval.",
    fields: [
      { key: "connectors.gmail.enabled", label: "Gmail", kind: "switch" },
      { key: "connectors.web_search.enabled", label: "Web search", kind: "switch" },
    ],
  },
];

export const FIELDS: Field[] = SECTIONS.flatMap((section) => section.fields);

/** What the user typed: text for the number and text fields, so a half-typed value is kept as typed. */
export type Draft = Record<string, boolean | string>;

export function draftOf(values: HarnessValues): Draft {
  const draft: Draft = {};
  for (const field of FIELDS) {
    const value = values[field.key];
    if (value === undefined) continue;
    draft[field.key] = field.kind === "switch" ? value === true : String(value);
  }
  return draft;
}

/** The value the draft holds for `field`, or a problem in words. */
export function parseField(field: Field, raw: boolean | string | undefined): { value: HarnessValue } | { problem: string } {
  if (field.kind === "switch") return { value: raw === true };
  const text = typeof raw === "string" ? raw.trim() : "";
  if (field.kind === "text") return text === "" ? { problem: "Required." } : { value: text };
  if (text === "") return { problem: "Required." };
  const number = Number(text);
  if (!Number.isFinite(number)) return { problem: "Not a number." };
  if (field.kind === "count" && !Number.isInteger(number)) return { problem: "A whole number." };
  if ((field.min !== undefined && number < field.min) || (field.max !== undefined && number > field.max)) {
    return { problem: `From ${field.min} to ${field.max}.` };
  }
  return { value: number };
}

/** The draft's values that differ from what is saved, or the problems by key when any field does not parse. */
export function changes(draft: Draft, saved: HarnessValues): { values: HarnessValues; problems: Record<string, string> } {
  const values: HarnessValues = {};
  const problems: Record<string, string> = {};
  for (const field of FIELDS) {
    if (!(field.key in draft)) continue;
    // A field of a switch that is off is not on the page: its stored value stays and is not checked or sent.
    if (field.shownWhen && draft[field.shownWhen] !== true) continue;
    const parsed = parseField(field, draft[field.key]);
    if ("problem" in parsed) problems[field.key] = parsed.problem;
    else if (parsed.value !== saved[field.key]) values[field.key] = parsed.value;
  }
  return { values, problems };
}

/** The key a Problem of code invalid-setting names: its description starts with the key and ": ". */
export function refusedKey(description: string): string | undefined {
  const key = description.split(": ")[0];
  return key && FIELDS.some((field) => field.key === key) ? key : undefined;
}

export function appliesAtRestart(view: HarnessView, key: string): boolean {
  return view.atRestart.includes(key);
}

export function formatValue(value: HarnessValue | undefined): string {
  if (value === undefined) return "";
  if (typeof value === "boolean") return value ? "On" : "Off";
  return String(value);
}
