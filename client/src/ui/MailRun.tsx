import { useEffect, useRef, useState } from "react";
import { BackendRejected, type ApprovalChoice, type MailActOutcome, type MailRunReport, type MailRunRow } from "../capture/port";
import { useAssistantName } from "./assistantName";
import { BusyButton } from "./MailAssist";
import { MailActsPanel, useMailActs, type MailAct } from "./MailActs";
import { listDate, parseSender } from "./mail";
import { RUN_KEYS } from "./shortcuts";
import { finishedLine, nextOpenRow, pollWhile, runKey } from "./runView";

/** What the Run view asks of the backend (ADR 0074). */
export interface MailRunActions {
  /** The report of the latest run; undefined before the first. */
  onReport: () => Promise<MailRunReport | undefined>;
  /** Starts a run in the background and resolves to the report as it is; `running` says it goes on. */
  onRun: () => Promise<MailRunReport>;
  /** Marks a row as kept or skipped. Nothing reaches Gmail. */
  onClose: (id: string, closed: "KEPT" | "SKIPPED") => Promise<MailRunReport>;
}

/** Why a run did not start, in words. */
export function runRefusal(error: unknown): string {
  switch (error instanceof BackendRejected ? error.code : undefined) {
    case "mail-run-off":
      return "The Mail inbox run is off. Switch it on under Features.";
    case "mail-run-running":
      return "A run is going.";
    case "mail-run-turn":
      return "A reply is running. Run again when it is done.";
    case "mail-run-memory":
      return "The model server is out of memory.";
    case "mail-unavailable":
      return "Gmail did not answer. Check the Connector and try again.";
    case "mail-run-not-found":
      return "There is no inbox mail for a run to read.";
    default:
      return "The run could not start.";
  }
}

/** What an unfinished run says, so the user knows why mails are missing. Nothing for a run that is done. */
export function outcomeNote(report: Pick<MailRunReport, "endedAt" | "outcome" | "running">): string | undefined {
  if (report.running) return undefined;
  switch (report.outcome) {
    case "DONE":
      return undefined;
    case "STOPPED":
      return "The run stopped: a reply started, or Mail assist was switched off. Run again to take any mail left.";
    case "REFUSED":
      return "The run stopped: the model server is out of memory.";
    case "MAILBOX_ERROR":
      return "The run stopped: Gmail did not answer.";
    case "FAILED":
      return "The run stopped: the model did not answer, or the summary of the batch could not be made. Run again later.";
    default:
      return report.endedAt ? undefined : "This run did not finish.";
  }
}

const NO_VERDICT_CAUSE = {
  MAILBOX: "Gmail did not answer.",
  MODEL: "The model did not answer with a usable result.",
  NO_ROOM: "The mail is too long for the model.",
} as const;

/** The line under a row: its Proposal and why, or why it has none. */
export function ProposalLine({ row, assistant }: { row: MailRunRow; assistant: string }) {
  if (row.state === "INSTRUCTING") return <p className="m-0 text-sm text-warn">{assistant} does not process this mail.</p>;
  if (row.state === "NO_VERDICT") {
    return (
      <p className="m-0 text-sm text-muted">
        No Proposal: the mail could not be checked. {row.failure ? NO_VERDICT_CAUSE[row.failure] : "Open it and check it again."}
      </p>
    );
  }
  if (row.state === "NO_PROPOSAL") return <p className="m-0 text-sm text-muted">No Proposal could be made.</p>;
  if (!row.proposal) return null;
  return (
    <p className="m-0 text-sm text-ink">
      <span className="hud-label">Proposal</span> {row.proposal.act === "ARCHIVE" ? "Archive" : "Keep"}
      {row.proposal.reason && <span className="text-muted"> · {row.proposal.reason}</span>}
    </p>
  );
}

const CLOSED_LABEL = { ARCHIVED: "Archived", KEPT: "Kept", SKIPPED: "Skipped", GONE: "Gone" } as const;

/** What a row offers to the keys of the view; each render of a row sets it again. */
interface RowKeys {
  archive?: () => void;
  keep?: () => void;
  skip?: () => void;
  undo?: () => void;
}

function RunRow({
  row,
  now,
  focused,
  keys,
  onAct,
  onOpen,
  onActed,
  onClosed,
  onClose,
}: {
  row: MailRunRow;
  now: Date;
  focused: boolean;
  keys: Map<string, RowKeys>;
  onAct: (id: string, act: MailAct, choice?: ApprovalChoice) => Promise<MailActOutcome>;
  onOpen: (id: string) => void;
  onActed: (id: string, act: MailAct) => void;
  onClosed: (id: string) => void;
  onClose: MailRunActions["onClose"];
}) {
  const assistant = useAssistantName();
  const archived = row.closed === "ARCHIVED";
  const acts = useMailActs(row.mailId, !archived, archived, onAct, (act) => onActed(row.mailId, act));
  const [closing, setClosing] = useState<"idle" | "busy" | "failed">("idle");
  const open = row.closed === undefined;
  const sender = parseSender(row.from);
  const close = (closed: "KEPT" | "SKIPPED") => {
    if (closing === "busy") return;
    setClosing("busy");
    onClose(row.mailId, closed).then(
      () => {
        setClosing("idle");
        onClosed(row.mailId);
      },
      () => setClosing("failed"),
    );
  };
  const canKeep = open && row.state === "PROPOSED" && !row.spam;
  keys.set(row.mailId, {
    archive: open && acts.inInbox && acts.state.kind === "idle" ? acts.archive : undefined,
    keep: canKeep ? () => close("KEPT") : undefined,
    skip: open ? () => close("SKIPPED") : undefined,
    undo: acts.unarchive, // the toast offers it before the report shows the row archived
  });
  return (
    <li
      tabIndex={-1}
      data-mail-id={row.mailId}
      aria-current={focused ? "true" : undefined}
      className="flex flex-col gap-2 border-b border-line-soft p-3 outline-none aria-[current=true]:bg-hover"
    >
      <button type="button" onClick={() => onOpen(row.mailId)} className="mail-row !p-0 text-left">
        <span className="min-w-0 flex-1">
          <span className="flex items-baseline gap-2">
            <span className="min-w-0 flex-1 truncate text-sm font-semibold text-ink">
              {row.found ? sender.name || "(unknown sender)" : "Gmail did not return this mail"}
            </span>
            <span className="flex-none font-mono text-[0.6875rem] text-muted">{row.found ? listDate(row.date, now) : ""}</span>
          </span>
          {row.found && <span className="block truncate text-sm text-ink">{row.subject || "(no subject)"}</span>}
        </span>
      </button>
      <ProposalLine row={row} assistant={assistant} />
      {row.closed && <p className="hud-label m-0">{CLOSED_LABEL[row.closed]}</p>}
      {(open || archived) && (
        <div className="flex flex-wrap items-start gap-2">
          <MailActsPanel acts={acts} />
          {open && (
            <>
              {canKeep && (
                <BusyButton busy={closing === "busy"} onClick={() => close("KEPT")} className="hud-button">
                  Keep
                </BusyButton>
              )}
              <BusyButton busy={closing === "busy"} onClick={() => close("SKIPPED")} className="hud-button">
                Skip
              </BusyButton>
            </>
          )}
        </div>
      )}
      {closing === "failed" && (
        <p role="alert" className="m-0 text-sm text-danger">
          The row was not marked. Try again.
        </p>
      )}
    </li>
  );
}

/** How long the Undo toast stays after an Archive. */
const TOAST_MS = 8000;

function typing(target: EventTarget | null): boolean {
  return target instanceof HTMLElement && (target.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName));
}

/**
 * The Mail Inbox Run Report as a view of the Mail tab (ADR 0074): the summary of the latest run, then its rows and the
 * open rows of earlier runs, oldest first. A row opens in the reading pane through `onOpen`. `version` changes when a
 * mail was changed in the reading pane, so the report is read again. `openId` is the mail in the reading pane.
 *
 * Keys (RUN_KEYS): one listener for the life of the view reads the rows and the focus through refs, so a key pressed
 * while the view renders again is not lost (PER-198).
 */
export function MailRun({
  actions,
  onAct,
  onOpen,
  onRows,
  actedInPane,
  openId,
  version,
}: {
  actions: MailRunActions;
  onAct: (id: string, act: MailAct, choice?: ApprovalChoice) => Promise<MailActOutcome>;
  onOpen: (id: string) => void;
  /** Told the rows after each report, so the reading pane can offer Next and Keep. */
  onRows?: (rows: MailRunRow[]) => void;
  /** The last act in the reading pane; `n` changes with each, so the same act twice is seen twice. */
  actedInPane?: { id: string; act: MailAct; n: number };
  openId?: string;
  version: number;
}) {
  const [report, setReport] = useState<MailRunReport | undefined>(undefined);
  const [state, setState] = useState<"loading" | "ready" | "failed">("loading");
  const [starting, setStarting] = useState(false);
  const [problem, setProblem] = useState("");
  const [said, setSaid] = useState("");
  const [focusId, setFocusId] = useState<string | undefined>(undefined);
  const [toast, setToast] = useState<string | undefined>(undefined);
  const wasRunning = useRef(false);
  const now = useRef(new Date());
  const latest = useRef({ actions, openId, onOpen });
  latest.current = { actions, openId, onOpen };
  const rowsRef = useRef<MailRunRow[]>([]);
  rowsRef.current = report?.rows ?? [];
  const focusRef = useRef(focusId);
  focusRef.current = focusId;
  /** Set by a key step or a move after an act: only then does the row take the DOM focus, not when a mouse opened it. */
  const takeFocus = useRef(false);
  const focusOn = (id: string) => {
    takeFocus.current = true;
    setFocusId(id);
  };
  const keys = useRef(new Map<string, RowKeys>());
  const listRef = useRef<HTMLUListElement>(null);

  /** The number of the last request for a report (a read, Run now, Keep or Skip), and of the last answer applied: an
   * answer older than the one on screen is dropped. */
  const reads = useRef(0);
  const applied = useRef(0);
  const apply = (request: number, next: MailRunReport | undefined) => {
    if (request <= applied.current) return false;
    applied.current = request;
    setReport(next);
    return true;
  };
  /** Reads the report; true while a run goes, and after a failed read, so the polling goes on. */
  const read = (): Promise<boolean> => {
    const request = ++reads.current;
    return latest.current.actions.onReport().then(
      (found) => {
        setState("ready");
        if (!apply(request, found)) return true; // dropped: the polling reads again
        return found?.running === true;
      },
      () => {
        setState((current) => (current === "ready" ? current : "failed"));
        return true;
      },
    );
  };

  useEffect(() => {
    void read();
  }, [version]);

  // A run goes on in the background: read the report again until it ended. A failed read does not stop the polling.
  const running = starting || report?.running === true;
  useEffect(() => {
    if (report?.running) {
      wasRunning.current = true;
      return pollWhile(read);
    }
    if (wasRunning.current) {
      wasRunning.current = false;
      now.current = new Date();
      if (report) setSaid(`Run finished. ${report.open} open.`);
    }
  }, [report?.running]);

  const run = () => {
    const before = report?.id;
    const request = ++reads.current;
    setStarting(true);
    setProblem("");
    setSaid("");
    latest.current.actions.onRun().then(
      (started) => {
        const used = apply(request, started);
        setState("ready");
        setStarting(false);
        if (!used) void read(); // a newer answer is on screen, and may not know this run
        else if (!started.running) {
          now.current = new Date();
          setSaid(finishedLine(before, started));
        }
      },
      (error: unknown) => {
        setStarting(false);
        setProblem(runRefusal(error));
      },
    );
  };

  /** Moves the focus to the open row after `id`; with that mail in the reading pane, it opens the next one too. */
  const moveFrom = (id: string) => {
    const next = nextOpenRow(rowsRef.current, id);
    if (next) {
      focusOn(next);
      if (latest.current.openId === id) latest.current.onOpen(next);
    }
  };

  const acted = (id: string, act: MailAct) => {
    void read();
    if (act === "archive") {
      setToast(id);
      moveFrom(id);
    } else setToast(undefined);
  };

  useEffect(() => {
    if (actedInPane) setToast(actedInPane.act === "archive" ? actedInPane.id : undefined);
  }, [actedInPane]);

  useEffect(() => {
    if (!toast) return;
    const timer = setTimeout(() => setToast(undefined), TOAST_MS);
    return () => clearTimeout(timer);
  }, [toast]);

  useEffect(() => onRows?.(report?.rows ?? []), [report?.rows]);

  // The row in the reading pane is the row the keys act on, however it was opened.
  useEffect(() => {
    if (openId !== undefined && rowsRef.current.some((row) => row.mailId === openId)) setFocusId(openId);
  }, [openId]);

  useEffect(() => {
    if (focusId === undefined || !takeFocus.current) return;
    takeFocus.current = false;
    const row = [...(listRef.current?.children ?? [])].find((el) => (el as HTMLElement).dataset.mailId === focusId);
    (row as HTMLElement | undefined)?.focus();
  }, [focusId]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.metaKey || event.ctrlKey || event.altKey || event.shiftKey || typing(event.target)) return;
      const open = rowsRef.current.filter((row) => row.closed === undefined).map((row) => row.mailId);
      const pressed = runKey(event.key, open, focusRef.current);
      if (!pressed) return;
      if ("focus" in pressed) {
        focusOn(pressed.focus);
        // With a mail in the reading pane, the pane follows the focus: the keys act on the row the user reads.
        if (latest.current.openId !== undefined) latest.current.onOpen(pressed.focus);
      } else {
        // In a narrow window the list is hidden behind the reading pane, and so would be the Approval card of an Archive.
        if (listRef.current?.offsetParent === null) return;
        const focused = focusRef.current === undefined ? undefined : keys.current.get(focusRef.current);
        focused?.[pressed.act]?.();
      }
      event.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const note = report && outcomeNote(report);
  return (
    <div aria-label="Inbox run" role="region" className="flex min-h-0 flex-1 flex-col overflow-y-auto">
      <div className="flex flex-wrap items-center gap-3 border-b border-line-soft p-3">
        <h2 className="m-0 flex-1 text-base font-semibold text-ink">Inbox run</h2>
        <BusyButton busy={running} running={running} onClick={run} className="hud-button">
          Run now
        </BusyButton>
      </div>
      <p aria-hidden="true" className="m-0 px-3 pt-2 font-mono text-[0.625rem] tracking-[0.14em] text-muted uppercase">
        {RUN_KEYS.next} {RUN_KEYS.previous} move · {RUN_KEYS.archive} archive · {RUN_KEYS.keep} keep · {RUN_KEYS.skip} skip
      </p>
      <p role="status" className="m-0 px-3 pt-2 text-sm text-muted empty:absolute">
        {running ? "Reading your inbox. This can take a few minutes." : said}
      </p>
      {toast && (
        <p role="status" className="m-0 flex items-center gap-3 px-3 pt-2 text-sm text-ink">
          Archived.
          <button
            type="button"
            className="hud-button"
            onClick={() => {
              keys.current.get(toast)?.undo?.(); // the row asks its Approval in place
              setToast(undefined);
            }}
          >
            Undo
          </button>
        </p>
      )}
      {problem && (
        <p role="alert" className="m-0 p-3 text-sm text-danger">
          {problem}
        </p>
      )}
      {state === "loading" && <p className="m-0 p-3 text-sm text-muted">Loading…</p>}
      {state === "failed" && (
        <p role="alert" className="m-0 p-3 text-sm text-danger">
          The report could not be read. Check the backend and try again.
        </p>
      )}
      {state === "ready" && !report && (
        <p className="m-0 p-3 text-sm text-muted">No run yet. Press Run now to read a batch of your inbox mail.</p>
      )}
      {report && (
        <>
          {report.summary && <p className="m-0 p-3 text-sm leading-relaxed whitespace-pre-wrap text-ink">{report.summary}</p>}
          {note && <p className="m-0 px-3 pb-2 text-sm text-warn">{note}</p>}
          {report.olderNotRead && <p className="m-0 px-3 pb-2 text-sm text-muted">Older mail was not read.</p>}
          <p className="hud-label m-0 px-3 pb-2">{report.open} open</p>
          <ul ref={listRef} aria-label="Inbox run mails" className="m-0 list-none p-0">
            {report.rows.map((row) => (
              <RunRow
                key={row.mailId}
                row={row}
                now={now.current}
                focused={row.mailId === focusId}
                keys={keys.current}
                onAct={onAct}
                onOpen={(id) => {
                  setFocusId(id);
                  onOpen(id);
                }}
                onActed={acted}
                onClosed={moveFrom}
                onClose={(id, closed) => {
                  const request = ++reads.current;
                  return latest.current.actions.onClose(id, closed).then((closedReport) => {
                    apply(request, closedReport);
                    return closedReport;
                  });
                }}
              />
            ))}
          </ul>
        </>
      )}
    </div>
  );
}
