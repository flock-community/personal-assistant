import { useEffect, useRef, useState } from "react";
import {
  BackendRejected,
  type ApprovalChoice,
  type MailActOutcome,
  type MailProposal,
  type MailRunReport,
  type MailRunRow,
  type MailRunTask,
} from "../capture/port";
import { useAssistantName } from "./assistantName";
import { usePresence } from "./motion";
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
  /** Makes a local Task for each of `tasks`: no Approval. Archive is sent apart by the row (ADR 0076). */
  onApply: (id: string, tasks: MailRunTask[]) => Promise<MailRunReport>;
  /** Removes the Tasks Apply made for the mail. */
  onUndo: (id: string) => Promise<MailRunReport>;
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

const DRAFTS_FULL = "Nothing was made: the drafts are at their cap, and no draft was deleted. Discard one under Draft replies, then Apply again.";

/** Why Apply made no Task, in words. The backend removes the Tasks it made before the failure. */
export function applyRefusal(error: unknown): string {
  switch (error instanceof BackendRejected ? error.code : undefined) {
    case "invalid-fields":
      return "The Tasks were not made. Check the titles and the due days.";
    case "mail-run-drafts-full":
      return DRAFTS_FULL;
    case "mail-run-apply-refused":
      return "This mail was applied or closed already. The list shows its state now.";
    case "mail-run-not-found":
      return "This mail is no longer in the report.";
    default:
      return "The Tasks were not made, and none was kept. Try again.";
  }
}

/** Why Undo all removed no more Tasks, in words. */
export function undoRefusal(error: unknown): string {
  return error instanceof BackendRejected && error.code === "mail-run-undo-archived"
    ? "A Task is in an archived Project. Bring the Project back, then Undo all."
    : "The Tasks were not removed. Try again.";
}

const NO_VERDICT_CAUSE = {
  MAILBOX: "Gmail did not answer.",
  MODEL: "The model did not answer with a usable result.",
  NO_ROOM: "The mail is too long for the model.",
} as const;

const HOST_SHOWN = 40;

/** A long host cut at its start, so the end that names the site stays on screen. */
export function shownHost(host: string): string {
  return host.length > HOST_SHOWN ? `…${host.slice(-(HOST_SHOWN - 1))}` : host;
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

/** The link of the row's Proposal Unsubscribe, when it has a usable one. */
export function unsubscribeOf(row: MailRunRow): string | undefined {
  const link = row.proposals.find((p) => p.act === "UNSUBSCRIBE")?.link;
  return httpsHost(link) ? link : undefined;
}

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
  // A Task and a Waiting-for are the form of their own (TaskProposals): ticked, edited and applied there.
  // A row with Tasks offers its Archive as the checkbox of that form.
  const withTasks = row.proposals.some((p) => inForm(p.act));
  const shown = row.proposals.filter(
    (p) => !inForm(p.act) && !(withTasks && p.act === "ARCHIVE") && (p.act !== "UNSUBSCRIBE" || unsubscribeOf(row)),
  );
  return (
    <>
      {shown.map((p) => (
        <p key={p.act} className="m-0 text-sm text-ink">
          <span className="hud-label">Proposal</span>{" "}
          {p.act === "ARCHIVE" ? (row.spam ? "Archive or Report spam" : "Archive") : p.act === "UNSUBSCRIBE" ? "Unsubscribe" : "Keep"}
          {p.act === "UNSUBSCRIBE" && (
            <span className="text-muted" title={httpsHost(p.link)}>
              {" "}
              · opens {shownHost(httpsHost(p.link) ?? "")} in your browser
            </span>
          )}
          {p.reason && <span className="text-muted"> · {p.reason}</span>}
        </p>
      ))}
    </>
  );
}

const CLOSED_LABEL = { ARCHIVED: "Archived", KEPT: "Kept", SKIPPED: "Skipped", APPLIED: "Applied", SPAM: "Reported as spam", GONE: "Gone" } as const;

const TASK_LABEL = { TASK: "Task", WAITING_FOR: "Waiting for", REPLY: "Reply draft" } as const;

/** The Proposals of the Apply form: ticked there, with the Archive of the row as the form's checkbox. */
const inForm = (act: string): act is keyof typeof TASK_LABEL => act in TASK_LABEL;

/** One Task of a Proposal, as the user edits it before Apply. */
interface TaskEdit {
  act: "TASK" | "WAITING_FOR" | "REPLY";
  on: boolean;
  title: string;
  due: string;
  reason: string;
  /** The reply the run wrote, shown read-only under the Reply line (ADR 0083). */
  draft?: string;
}

function taskEdits(row: MailRunRow): TaskEdit[] {
  return row.proposals
    .filter((p): p is MailProposal & { act: TaskEdit["act"] } => inForm(p.act))
    // A Reply has no title of its own: the text is the draft the run wrote, saved as the local draft by Apply.
    .map((p) => ({
      act: p.act,
      on: true,
      title: p.act === "REPLY" ? "Reply" : (p.title ?? row.subject),
      due: p.due ?? "",
      reason: p.reason,
      draft: p.draft,
    }));
}

/**
 * Report spam is offered on an open, Kept, Skipped or reported row. An archived row does not offer it, as its Undo would
 * put the mail in the inbox, and an applied one does not, as its Tasks stay (ADR 0078).
 */
export function offersReportSpam(closed: MailRunRow["closed"]): boolean {
  return closed !== "ARCHIVED" && closed !== "APPLIED";
}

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
  onApply,
  onUndo,
  onFocus,
  onDraftSaved,
  onOpenDrafts,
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
  onApply: MailRunActions["onApply"];
  onUndo: MailRunActions["onUndo"];
  onFocus: (id: string) => void;
  onDraftSaved: (id: string) => void;
  onOpenDrafts: () => void;
}) {
  const assistant = useAssistantName();
  const archived = row.closed === "ARCHIVED";
  const applied = row.closed === "APPLIED";
  const reported = row.closed === "SPAM";
  const settled = row.closed === "KEPT" || row.closed === "SKIPPED";
  const [undoing, setUndoing] = useState<"idle" | "busy" | "failed">("idle");
  const [undoProblem, setUndoProblem] = useState("");
  /** Undo all of an archived mail: the Task comes off once the unarchive, which asks its own Approval, went through. */
  const undoAfterUnarchive = useRef(false);
  const undoTasks = () => {
    setUndoing("busy");
    onUndo(row.mailId).then(
      () => {
        setUndoing("idle");
        onFocus(row.mailId); // the row is open again: the keys act on it
        rowRef.current?.focus(); // the Undo all button is gone, and the focus must not fall to the page
      },
      (error: unknown) => {
        setUndoProblem(undoRefusal(error));
        setUndoing("failed");
      },
    );
  };
  const acts = useMailActs(row.mailId, !archived && !reported, archived, onAct, (act) => {
    onActed(row.mailId, act);
    if (act === "unarchive" && undoAfterUnarchive.current) {
      undoAfterUnarchive.current = false;
      undoTasks();
    }
  }, reported, reported);
  // A denied or failed unarchive ends the wait: the Tasks stay.
  useEffect(() => {
    if (acts.state.kind === "done" || acts.state.kind === "failed") undoAfterUnarchive.current = false;
  }, [acts.state.kind]);
  const undoAll = () => {
    if (undoing === "busy") return;
    setArchivedWithApply(false);
    if (!acts.inInbox && (archived || acts.archivedHere)) {
      undoAfterUnarchive.current = true;
      acts.unarchive();
    } else undoTasks();
  };
  const rowRef = useRef<HTMLLIElement>(null);
  const [edits, setEdits] = useState<TaskEdit[]>(() => taskEdits(row));
  // Archive is ticked by default, except beside a Reply: the user answers first and archives when they choose.
  const [archiveOn, setArchiveOn] = useState(() => !row.proposals.some((p) => p.act === "REPLY"));
  const [applying, setApplying] = useState<"idle" | "busy" | "failed">("idle");
  const [applyProblem, setApplyProblem] = useState("");
  /** The archive was sent with the Tasks: if it is denied, the Tasks stay and the mail too. */
  const [archivedWithApply, setArchivedWithApply] = useState(false);
  const [closing, setClosing] = useState<"idle" | "busy" | "failed">("idle");
  const open = row.closed === undefined;
  const hasArchive = row.proposals.some((p) => p.act === "ARCHIVE");
  const canApply = open && row.state === "PROPOSED" && edits.length > 0 && row.applied.length === 0;
  const ticked = edits.filter((edit) => edit.on);
  const archiveNow = hasArchive && archiveOn && acts.inInbox;
  const blank = ticked.some((edit) => !edit.title.trim());
  const apply = usePresence(canApply);
  /** The Tasks first, then the archive, which asks its own Approval; a denied archive leaves the Tasks (ADR 0076). */
  const applySet = async () => {
    if (applying === "busy" || blank || (ticked.length === 0 && !archiveNow)) return;
    setApplying("busy");
    let replied = false;
    if (ticked.length > 0) {
      try {
        await onApply(
          row.mailId,
          ticked.map((edit) => ({ act: edit.act, title: edit.title.trim(), due: edit.due || undefined })),
        );
        replied = ticked.some((edit) => edit.act === "REPLY");
      } catch (error) {
        setApplyProblem(applyRefusal(error));
        setApplying("failed");
        return;
      }
    }
    setApplying("idle");
    setApplyProblem("");
    if (archiveNow) {
      setArchivedWithApply(ticked.length > 0);
      acts.archive();
    }
    // The draft shows in the reading pane and the pane stays on the mail; else the focus goes on to the next open row.
    if (replied) onDraftSaved(row.mailId);
    else if (!archiveNow) onClosed(row.mailId);
  };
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
  // On a row with a ticked Task, e is Apply: the Archive of the row follows the Tasks, and never goes ahead of them.
  const applyKey = canApply && ticked.length > 0; // applySet ignores a press while it is busy
  keys.set(row.mailId, {
    archive: applyKey
      ? () => void applySet()
      : (open || applied) && acts.inInbox && acts.state.kind === "idle"
        ? acts.archive
        : undefined,
    keep: canKeep ? () => close("KEPT") : undefined,
    skip: open ? () => close("SKIPPED") : undefined,
    undo: acts.inSpam ? acts.unspam : acts.unarchive, // the toast offers it before the report shows the row closed
  });
  return (
    <li
      ref={rowRef}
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
      {/* A closed row's Apply form slides out, then leaves the row at its animationend (app.css .run-exit). */}
      {apply.mounted && (
        <form
          aria-label="Apply Proposals"
          data-leaving={apply.closing || undefined}
          inert={apply.closing}
          onAnimationEnd={(event) => {
            if (event.target === event.currentTarget) apply.done();
          }}
          className="run-exit flex flex-col gap-2"
          onSubmit={(event) => {
            event.preventDefault();
            void applySet();
          }}
        >
          {edits.map((edit, i) => {
            const set = (change: Partial<TaskEdit>) =>
              setEdits((all) => all.map((each, at) => (at === i ? { ...each, ...change } : each)));
            return (
              <div key={edit.act} className="flex flex-wrap items-center gap-2">
                <label className="flex items-center gap-2 text-sm text-ink">
                  <input type="checkbox" checked={edit.on} onChange={(event) => set({ on: event.target.checked })} />
                  {TASK_LABEL[edit.act]}
                </label>
                {edit.act !== "REPLY" && (<>
                <input
                  aria-label={`${TASK_LABEL[edit.act]} title`}
                  value={edit.title}
                  onChange={(event) => set({ title: event.target.value })}
                  aria-invalid={edit.on && !edit.title.trim() ? true : undefined}
                  aria-describedby={edit.on && !edit.title.trim() ? `${row.mailId}-blank` : undefined}
                  className="hud-input min-w-0 flex-1"
                  autoComplete="off"
                />
                <input
                  type="date"
                  aria-label={`${TASK_LABEL[edit.act]} due day`}
                  value={edit.due}
                  onChange={(event) => set({ due: event.target.value })}
                  className="hud-input"
                />
                </>)}
                {edit.reason && <span className="basis-full text-sm text-muted">{edit.reason}</span>}
                {edit.draft && (
                  <p aria-label="Draft text" className="m-0 basis-full whitespace-pre-wrap border-l-2 border-line pl-3 text-sm text-ink">
                    {edit.draft}
                  </p>
                )}
              </div>
            );
          })}
          {blank && (
            <p id={`${row.mailId}-blank`} className="m-0 text-sm text-danger">
              Give each ticked Task a title.
            </p>
          )}
          {hasArchive && acts.inInbox && (
            <label className="flex items-center gap-2 text-sm text-ink">
              <input type="checkbox" checked={archiveOn} onChange={(event) => setArchiveOn(event.target.checked)} />
              Archive
            </label>
          )}
          <div className="flex flex-wrap items-center gap-2">
            <button
              type="submit"
              aria-disabled={applying === "busy" || blank || (ticked.length === 0 && !archiveNow) || undefined}
              className="hud-button aria-disabled:cursor-default aria-disabled:opacity-40"
            >
              Apply
            </button>
            {archiveNow && <span className="text-sm text-muted">Archive asks its own Approval.</span>}
          </div>
          {applying === "failed" && (
            <p role="alert" className="m-0 text-sm text-danger">
              {applyProblem}
              {applyProblem === DRAFTS_FULL && (
                <>
                  {" "}
                  <button type="button" onClick={onOpenDrafts} className="hud-link">
                    Open Draft replies
                  </button>
                </>
              )}
            </p>
          )}
        </form>
      )}
      {row.closed && <p className="hud-label m-0">{CLOSED_LABEL[row.closed]}</p>}
      {row.applied.length > 0 && (
        <div className="flex flex-wrap items-center gap-2">
          <p className="m-0 text-sm text-ink">
            <span className="hud-label">Made</span> {row.applied.map((act) => (inForm(act) ? TASK_LABEL[act] : "Task")).join(", ")}
          </p>
          {/* Not while the Archive of the same Apply asks its Approval: the Tasks would go and the mail be archived. */}
          {acts.state.kind !== "busy" && acts.state.kind !== "asking" && (
            <BusyButton busy={undoing === "busy"} onClick={undoAll} className="hud-button">
              Undo all
            </BusyButton>
          )}
        </div>
      )}
      {archivedWithApply && acts.state.kind === "done" && !acts.archivedHere && (
        <p role="status" className="m-0 text-sm text-ink">The Tasks were made. The mail stays in the inbox.</p>
      )}
      {undoing === "failed" && (
        <p role="alert" className="m-0 text-sm text-danger">
          {undoProblem}
        </p>
      )}
      {(open || archived || applied || reported || settled) && (
        <div className="flex flex-wrap items-start gap-2">
          <MailActsPanel
            acts={acts}
            hideArchive={settled || (canApply && hasArchive && acts.inInbox)}
            reportSpam={offersReportSpam(row.closed)}
            unsubscribe={unsubscribeOf(row)}
          />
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
  onDraftSaved,
  onDraftChanged,
  onOpenDrafts,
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
  /** Apply saved the draft of a Reply: the reading pane opens the mail on its draft (ADR 0083). */
  onDraftSaved: (id: string) => void;
  /** Undo all deleted the draft the pane may still show: the pane reads the mail again. */
  onDraftChanged: (id: string) => void;
  /** Opens the Draft replies folder. */
  onOpenDrafts: () => void;
}) {
  const [report, setReport] = useState<MailRunReport | undefined>(undefined);
  const [state, setState] = useState<"loading" | "ready" | "failed">("loading");
  const [starting, setStarting] = useState(false);
  const [problem, setProblem] = useState("");
  const [said, setSaid] = useState("");
  const [focusId, setFocusId] = useState<string | undefined>(undefined);
  const [toast, setToast] = useState<{ id: string; act: MailAct } | undefined>(undefined);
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
    if (act === "archive" || act === "spam") {
      setToast({ id, act });
      moveFrom(id);
    } else setToast(undefined);
  };

  useEffect(() => {
    if (actedInPane) setToast(actedInPane.act === "archive" ? { id: actedInPane.id, act: "archive" } : undefined);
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
      // A key App took, such as the letter of a G sequence, is not a run key.
      if (event.defaultPrevented || event.metaKey || event.ctrlKey || event.altKey || event.shiftKey || typing(event.target)) return;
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
      <div className="flex flex-wrap items-center gap-3 border-b border-line p-3">
        <h2 className="m-0 flex-1 text-base font-semibold text-ink">Inbox run</h2>
        <BusyButton busy={running} running={running} onClick={run} className="hud-button">
          Run now
        </BusyButton>
      </div>
      <p aria-hidden="true" className="m-0 px-3 pt-2 font-mono text-label tracking-label text-muted uppercase">
        {RUN_KEYS.next} {RUN_KEYS.previous} move · {RUN_KEYS.archive} archive (apply, on a row with Tasks) · {RUN_KEYS.keep} keep · {RUN_KEYS.skip} skip
      </p>
      <p role="status" className="m-0 px-3 pt-2 text-sm text-muted empty:absolute">
        {running ? "Reading your inbox. This can take a few minutes." : said}
      </p>
      {toast && (
        <p role="status" className="m-0 flex items-center gap-3 px-3 pt-2 text-sm text-ink">
          {toast.act === "spam" ? "Reported as spam." : "Archived."}
          <button
            type="button"
            className="hud-button"
            onClick={() => {
              keys.current.get(toast.id)?.undo?.(); // the row asks its Approval in place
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
                onDraftSaved={(id) => {
                  setFocusId(id);
                  onDraftSaved(id);
                }}
                onOpenDrafts={onOpenDrafts}
                onClose={(id, closed) => {
                  const request = ++reads.current;
                  return latest.current.actions.onClose(id, closed).then((closedReport) => {
                    apply(request, closedReport);
                    return closedReport;
                  });
                }}
                onApply={(id, tasks) => {
                  const request = ++reads.current;
                  return latest.current.actions.onApply(id, tasks).then(
                    (next) => {
                      apply(request, next);
                      return next;
                    },
                    (error: unknown) => {
                      void read(); // the row may have changed under the user: show it as it is
                      throw error;
                    },
                  );
                }}
                onUndo={(id) => {
                  const request = ++reads.current;
                  return latest.current.actions.onUndo(id).then(
                    (next) => {
                      apply(request, next);
                      onDraftChanged(id);
                      return next;
                    },
                    (error: unknown) => {
                      void read(); // the backend may have removed some Tasks: show what is left
                      throw error;
                    },
                  );
                }}
                onFocus={setFocusId}
              />
            ))}
          </ul>
        </>
      )}
    </div>
  );
}
