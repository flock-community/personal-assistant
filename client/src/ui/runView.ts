import type { MailRunReport, MailRunRow } from "../capture/port";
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

/** The line after Run now answered with no run going: nothing new was taken, or a quick run ended. */
export function finishedLine(before: number | undefined, answered: Pick<MailRunReport, "id" | "open">): string {
  return answered.id === before ? "No new mail to take." : `Run finished. ${answered.open} open.`;
}

/** The open rows after `id` in `rows`, else the ones before it, nearest first: where the focus goes after a close. */
export function nextOpenRow(rows: MailRunRow[], id: string): string | undefined {
  const at = rows.findIndex((row) => row.mailId === id);
  const open = (row: MailRunRow) => row.closed === undefined && row.mailId !== id;
  return rows.slice(at + 1).find(open)?.mailId ?? rows.slice(0, Math.max(at, 0)).reverse().find(open)?.mailId;
}

export type RunKey = { focus: string } | { act: "archive" | "keep" | "skip" };

/** What a key does in the Run view, given the open rows in order and the focused one; undefined for any other key. */
export function runKey(key: string, open: string[], focused: string | undefined): RunKey | undefined {
  const at = focused === undefined ? -1 : open.indexOf(focused);
  const step = (by: number): RunKey | undefined => {
    const target = open[Math.min(open.length - 1, Math.max(0, at + by))];
    return target === undefined ? undefined : { focus: target };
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
    default:
      return undefined;
  }
}
