import { useCallback, useEffect, useState } from "react";
import {
  BackendRejected,
  Unreachable,
  type Matter,
  type MatterAnswer,
  type MatterEvent,
  type MatterList,
  type MatterOption,
  type MatterSource,
  type MatterSweep,
  type MatterSweepResult,
  type Transport,
} from "../capture/port";
import { addDays } from "./calendar";
import { mailHref, taskHref, viewHref } from "./route";

/** The Feature that keeps the decisions (ADR 0102). */
export const CHIEF_OF_STAFF = "chief-of-staff";

/** How often the list is read: while its view is open, and for the count in the menu. */
const OPEN_READ_MS = 10_000;
const MENU_READ_MS = 60_000;

export interface MatterGroups {
  decide: Matter[];
  waiting: Matter[];
  closed: Matter[];
}

/** The list in the groups of the view, each in the order the backend gave. */
export function grouped(matters: Matter[]): MatterGroups {
  const open = matters.filter((matter) => matter.state === "OPEN");
  return {
    decide: open.filter((matter) => !matter.waitingFor),
    waiting: open.filter((matter) => matter.waitingFor),
    closed: matters.filter((matter) => matter.state !== "OPEN"),
  };
}

/** How many decisions wait for the user, for the menu. */
export function toDecide(list: MatterList | undefined): number {
  return list ? grouped(list.matters).decide.length : 0;
}

/** Where a source opens, or undefined when the client has no place for it. */
export function sourceHref(source: MatterSource): string | undefined {
  if (source.kind === "EVENT") return viewHref("calendar");
  if (!source.target) return undefined;
  if (source.kind === "TASK") return taskHref(source.target);
  if (source.kind === "MAIL") return mailHref(source.target);
  // Only an address of this client: a source cannot send the user somewhere else.
  if (source.kind === "SOURCE" && source.target.startsWith("#/")) return source.target;
  return undefined;
}

/** What the program does with an answer, in its own words: the consequence beside it is the model's. */
export function actText(matter: Matter, option?: MatterOption): string {
  const source = matter.sources.find((each) => each.kind === "SOURCE");
  if (source) return `Passes your answer on to ${source.label}.`;
  switch (option?.act) {
    case "CREATE_TASK":
      return `Adds the task "${option.label}".`;
    case "COMPLETE_TASK":
      return "Marks the task as done.";
    case "POSTPONE_TASK":
      return `Moves the task's due day to ${option.days === 1 ? "tomorrow" : `${option.days} days from today`}.`;
    case "WRITE_MESSAGE":
      return `${mailOf(matter) ? "Saves it as a draft reply with the mail." : "Keeps it in a task."} You send it yourself.`;
    case "PLAN_EVENT":
      return `Puts "${option.label}" in your calendar.`;
    default:
      return "Records your answer.";
  }
}

/** The mail a message about it replies to: the only one it comes from. */
export function mailOf(matter: Matter): MatterSource | undefined {
  const mails = matter.sources.filter((source) => source.kind === "MAIL");
  return mails.length === 1 ? mails[0] : undefined;
}

/**
 * When the event is, or nothing while the fields do not fit together. Without a start time it takes the whole day, and
 * without an end time an hour.
 */
export function eventAt(day: string, from: string, until: string): MatterEvent | undefined {
  if (!day) return undefined;
  if (!from) return until ? undefined : { start: day, end: addDays(day, 1), allDay: true };
  const start = `${day}T${from}`;
  if (until) return until > from ? { start, end: `${day}T${until}`, allDay: false } : undefined;
  const hour = Number(from.slice(0, 2)) + 1;
  const end = hour === 24 ? `${addDays(day, 1)}T00${from.slice(2)}` : `${day}T${String(hour).padStart(2, "0")}${from.slice(2)}`;
  return { start, end, allDay: false };
}

/** What the user answered, for a closed decision. */
export function answerText(matter: Matter): string | undefined {
  const label = matter.answerOption == null ? undefined : matter.options[matter.answerOption]?.label;
  return [label, matter.answerText].filter(Boolean).join(". ") || undefined;
}

/** "Due today", "2 days late": the day a decision is due, and whether that is today or past. */
export function dueText(due: string, now: Date): { text: string; pressing: boolean } {
  const day = Math.round((Date.parse(`${due}T00:00`) - new Date(now).setHours(0, 0, 0, 0)) / 86_400_000);
  if (day < 0) return { text: day === -1 ? "1 day late" : `${-day} days late`, pressing: true };
  if (day === 0) return { text: "Due today", pressing: true };
  return { text: day === 1 ? "Due tomorrow" : `Due in ${day} days`, pressing: false };
}

const OUTCOMES: Record<string, string> = {
  nothing: "Found nothing that needs a decision.",
  unchanged: "Nothing new or changed since the last look.",
  full: "The list is full. Answer one first.",
  yielded: "Stopped for your conversation. It tries again later.",
  expired: "The model took too long. It tries again later.",
  failed: "The model did not answer. It tries again later.",
  unusable: "The model found something, but its answer could not be used. Look again.",
};

/** What a look came to, with how many things the model read: none means that it was not asked. */
export function sweepText(sweep: MatterSweep): string {
  const found = `Found ${sweep.raised} ${sweep.raised === 1 ? "decision" : "decisions"}.`;
  const text = sweep.outcome === "raised" ? found : (OUTCOMES[sweep.outcome] ?? "Looked.");
  if (sweep.outcome !== "raised" && sweep.outcome !== "nothing") return text;
  return `Read ${sweep.read} ${sweep.read === 1 ? "thing" : "things"}. ${text}`;
}

export function skippedText(skipped: string): string {
  if (skipped === "turn") return "It did not look: the assistant is replying.";
  if (skipped === "memory") return "It did not look: the model server is short of memory.";
  if (skipped === "running") return "It did not look: another background task is running.";
  return "It did not look.";
}

/** What "Look now" says of itself; nothing when the last look on the list says it. It reads again what it read before. */
export function lookedText(result: MatterSweepResult): string | undefined {
  if (!result.ran) return skippedText(result.skipped);
  if (result.sweep?.outcome !== "unchanged") return undefined;
  return "Nothing left to read: all of it is on the list, answered or dismissed.";
}

/** The sentence for a call that failed; anything unexpected is thrown on. */
function problemOf(error: unknown): string {
  if (error instanceof Unreachable) return "The backend is unreachable. Nothing was changed.";
  if (error instanceof BackendRejected) {
    if (error.code === "matter-closed") return "This decision is closed already.";
    return error.message;
  }
  throw error;
}

export interface MattersState {
  list?: MatterList;
  /** Why the list could not be read. What was read before stays. */
  problem?: string;
  refresh: () => Promise<void>;
  /** Each says what went wrong, or nothing. */
  answer: (id: string, answer: MatterAnswer) => Promise<string | undefined>;
  /** The message for an option, or why there is none. */
  write: (id: string, option: number, text?: string) => Promise<{ text: string } | { problem: string }>;
  dismiss: (id: string) => Promise<string | undefined>;
  reopen: (id: string) => Promise<string | undefined>;
  /** Why it did not look, or nothing when it did: the list then holds what it came to. */
  look: () => Promise<string | undefined>;
}

type MattersTransport = Pick<Transport, "listMatters" | "answerMatter" | "writeMatterMessage" | "dismissMatter" | "reopenMatter" | "sweepMatters">;

/** The decisions, read while the Feature is on: often while the view is open, else for the count in the menu. */
export function useMatters(transport: MattersTransport, on: boolean, viewOpen: boolean): MattersState {
  const [list, setList] = useState<MatterList>();
  const [problem, setProblem] = useState<string>();

  const refresh = useCallback(async () => {
    try {
      setList(await transport.listMatters());
      setProblem(undefined);
    } catch (error) {
      if (!(error instanceof Unreachable || error instanceof BackendRejected)) throw error;
      setProblem(
        error instanceof Unreachable
          ? "Couldn't read the decisions. The backend is unreachable."
          : `The backend did not return the decisions: ${error.message}`,
      );
    }
  }, [transport]);

  useEffect(() => {
    if (!on) {
      setList(undefined);
      return;
    }
    void refresh();
    const handle = setInterval(
      () => {
        if (document.visibilityState === "visible") void refresh();
      },
      viewOpen ? OPEN_READ_MS : MENU_READ_MS,
    );
    return () => clearInterval(handle);
  }, [on, viewOpen, refresh]);

  const change = async (work: () => Promise<Matter>): Promise<string | undefined> => {
    try {
      await work();
      return undefined;
    } catch (error) {
      return problemOf(error);
    } finally {
      await refresh();
    }
  };

  return {
    list,
    problem,
    refresh,
    answer: (id, answer) => change(() => transport.answerMatter(id, answer)),
    write: async (id, option, text) => {
      try {
        return { text: await transport.writeMatterMessage(id, option, text) };
      } catch (error) {
        return { problem: problemOf(error) };
      }
    },
    dismiss: (id) => change(() => transport.dismissMatter(id)),
    reopen: (id) => change(() => transport.reopenMatter(id)),
    look: async () => {
      let result: MatterSweepResult;
      try {
        result = await transport.sweepMatters();
      } catch (error) {
        return problemOf(error);
      }
      await refresh();
      return lookedText(result);
    },
  };
}
