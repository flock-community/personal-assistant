import type { MailProposal, MailRunReport, MailRunRow } from "../capture/port";
import { RUN_KEYS } from "./shortcuts";

/** How long the report waits before it is read again while a run goes. */
export const POLL_MS = 3000;

/**
 * Reads the report again every `ms` while `read` says a run goes. A read that rejects counts as "goes on", so one
 * failed poll does not end the polling. Returns the function that stops it.
 */
export function pollWhile(read: () => Promise<boolean>, ms = POLL_MS): () => void {
  let timer: ReturnType<typeof setTimeout> | undefined;
  let stopped = false;
  const next = () => {
    timer = setTimeout(() => {
      read()
        .catch(() => true)
        .then((again) => {
          if (!stopped && again) next();
        });
    }, ms);
  };
  next();
  return () => {
    stopped = true;
    clearTimeout(timer);
  };
}

export type Finished = "" | "none" | "finished";

/** What a run that ended did: nothing new when the report is the one it started from. */
export function finishedKind(before: number | undefined, answered: Pick<MailRunReport, "id">): Finished {
  return answered.id === before ? "none" : "finished";
}

/** The status line of an ended run; the count is the open mails now, so a later Keep or Skip changes it. */
export function finishedText(kind: Finished, open: number): string {
  return kind === "none" ? "No new mail to take." : kind === "finished" ? `Run finished. ${open} open.` : "";
}

/** The headline of the report: how many mails wait for the user. */
export function runHeadline(open: number): string {
  return open === 0 ? "Nothing waits for you" : open === 1 ? "1 mail waits for you" : `${open} mails wait for you`;
}

/** The host of an https link, from the parsed URL. Undefined for anything else: the row then offers no link. */
export function httpsHost(link: string | undefined): string | undefined {
  try {
    const url = new URL(link ?? "");
    return url.protocol === "https:" ? url.host : undefined;
  } catch {
    return undefined;
  }
}

const SENTENCE_PART: Record<Exclude<MailProposal["act"], "ARCHIVE" | "INFORM" | "UNSUBSCRIBE">, string> = {
  WAITING_FOR: "add a Waiting for",
  TASK: "add a Task",
  REPLY: "save a reply draft",
  KEEP: "keep",
};

/**
 * The Proposals of a mail as one sentence, the headline of its card: "Add a Task, then archive". An Unsubscribe is
 * named only when the card offers it (an https link); a flagged mail's lone Archive is "Archive or report spam".
 */
export function proposalSentence(proposals: MailProposal[], spam = false): string {
  const parts = proposals.flatMap((p) => {
    if (p.act === "ARCHIVE") return [];
    if (p.act === "INFORM") return [`add to ${p.note || "a note"}`];
    if (p.act === "UNSUBSCRIBE") return httpsHost(p.link) ? ["unsubscribe"] : [];
    return [SENTENCE_PART[p.act]];
  });
  if (proposals.some((p) => p.act === "ARCHIVE")) parts.push(parts.length > 0 ? "then archive" : spam ? "archive or report spam" : "archive");
  const text = parts.join(", ");
  return text.charAt(0).toUpperCase() + text.slice(1);
}

/** The counts of the summary: open mails, mails something was made for, archived, reported as spam, and mails of this run. */
export function runCounts(report: Pick<MailRunReport, "id" | "open" | "rows">) {
  const count = (test: (row: MailRunRow) => boolean) => report.rows.filter(test).length;
  return {
    open: report.open,
    applied: count((row) => row.applied.length > 0),
    archived: count((row) => row.closed === "ARCHIVED"),
    spam: count((row) => row.closed === "SPAM"),
    read: count((row) => row.runId === report.id),
  };
}

/** The open rows after `id` in `rows`, else the ones before it, nearest first: where the focus goes after a close. */
export function nextOpenRow(rows: MailRunRow[], id: string): string | undefined {
  const at = rows.findIndex((row) => row.mailId === id);
  const open = (row: MailRunRow) => row.closed === undefined && row.mailId !== id;
  return rows.slice(at + 1).find(open)?.mailId ?? rows.slice(0, Math.max(at, 0)).reverse().find(open)?.mailId;
}

export type RunKey = { focus: string } | { act: "archive" | "keep" | "skip" | "undo" };

/**
 * What a key does in the Run view, given the rows in order and the focused one; undefined for any other key. j and k
 * go to the open row after or before the focused row, a done one too, and stay on the focused open row at an end.
 */
export function runKey(key: string, rows: Pick<MailRunRow, "mailId" | "closed">[], focused: string | undefined): RunKey | undefined {
  const at = focused === undefined ? -1 : rows.findIndex((row) => row.mailId === focused);
  const isOpen = (row: Pick<MailRunRow, "closed">) => row.closed === undefined;
  const step = (by: 1 | -1): RunKey | undefined => {
    const open = rows.filter(isOpen);
    if (at < 0) return open[0] && { focus: open[0].mailId };
    const ahead = by > 0 ? rows.slice(at + 1) : rows.slice(0, at).reverse();
    const target = ahead.find(isOpen) ?? (isOpen(rows[at]!) ? rows[at] : undefined) ?? (by > 0 ? rows.slice(0, at).reverse() : rows.slice(at + 1)).find(isOpen);
    return target && { focus: target.mailId };
  };
  switch (key) {
    case RUN_KEYS.next:
      return step(1);
    case RUN_KEYS.previous:
      return step(-1);
    case RUN_KEYS.archive:
      return { act: "archive" };
    case RUN_KEYS.keep:
      return { act: "keep" };
    case RUN_KEYS.skip:
      return { act: "skip" };
    case RUN_KEYS.undo:
      return { act: "undo" };
    default:
      return undefined;
  }
}
