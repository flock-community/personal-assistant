import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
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
import { ActApproval, MailActsPanel, useMailActs, type MailAct } from "./MailActs";
import { initials, listDate, parseSender } from "./mail";
import { RUN_KEYS } from "./shortcuts";
import { finishedKind, finishedText, httpsHost, nextOpenRow, pollWhile, proposalSentence, runCounts, runHeadline, runKey, type Finished } from "./runView";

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
  /** Adds text to a Vault note: a button act of the Vault, asked Once (ADR 0081). Without `choice` it asks. */
  onInform: (id: string, note: string, text: string, choice?: ApprovalChoice) => Promise<MailActOutcome>;
  /** Takes the text Inform wrote out of the note again, under an Approval of its own. */
  onInformUndo: (id: string, choice?: ApprovalChoice) => Promise<MailActOutcome>;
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
  switch (error instanceof BackendRejected ? error.code : undefined) {
    case "mail-run-undo-archived":
      return "A Task is in an archived Project. Bring the Project back, then Undo all.";
    case "mail-run-undo-linked":
      return "A Task is also in your task manager, so it was not removed. Delete it in Tasks, then Undo all.";
    default:
      return "The Tasks were not removed. Try again.";
  }
}

/** Why Inform wrote nothing, or took nothing out, in words. */
export function informRefusal(error: unknown): string {
  switch (error instanceof BackendRejected ? error.code : undefined) {
    case "invalid-fields":
      return "Give a note and a text. A note name has no folder that starts with a dot.";
    case "mail-inform-refused":
      return "Inform was refused and nothing was changed. The note may already hold this text. Untick Inform, or change the note or the text.";
    case "mail-act-refused":
      return "The Vault refused the change: the note changed meanwhile, or a note or folder of that name is in the way. Nothing was changed.";
    case "mail-act-failed":
      return "The Vault did not confirm the change. The note may have been changed. Check it before you try again.";
    case "mail-unavailable":
      return "No Vault is in use, or a folder of it cannot be read. Check the Vault on the Features page.";
    case "mail-run-not-found":
      return "This mail is no longer in the report.";
    default:
      return "The note may have been changed. Check it before you try again.";
  }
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

/** The link of the row's Proposal Unsubscribe, when it has a usable one. */
export function unsubscribeOf(row: MailRunRow): string | undefined {
  const link = row.proposals.find((p) => p.act === "UNSUBSCRIBE")?.link;
  return httpsHost(link) ? link : undefined;
}

/**
 * What a card says under its headline: only what the headline leaves out. A bare Archive or Keep, an Unsubscribe (its
 * button says where it opens) and the Task, Waiting for, Reply and Inform of the form show nothing; a reason shows alone.
 * A mail that gets no Proposal says so at the headline's size.
 */
export function ProposalLine({ row, assistant }: { row: MailRunRow; assistant: string }) {
  const headline = "m-0 text-lg leading-snug font-semibold";
  if (row.state === "INSTRUCTING") {
    return (
      <>
        <p className={`${headline} text-warn`}>{assistant} does not process this mail.</p>
        <p className="m-0 text-sm text-muted">Read it yourself, then archive or skip it.</p>
      </>
    );
  }
  if (row.state === "NO_VERDICT") {
    return (
      <p className={`${headline} text-ink`}>
        No Proposal: the mail could not be checked. {row.failure ? NO_VERDICT_CAUSE[row.failure] : "Open it and check it again."}
      </p>
    );
  }
  if (row.state === "NO_PROPOSAL") return <p className={`${headline} text-ink`}>No Proposal could be made.</p>;
  return (
    <>
      {row.proposals
        .filter((p) => p.reason && (p.act === "ARCHIVE" || p.act === "KEEP") && !(p.act === "ARCHIVE" && row.proposals.some((each) => inForm(each.act) || each.act === "INFORM")))
        .map((p) => (
          <p key={p.act} className="m-0 text-sm text-muted">
            {p.reason}
          </p>
        ))}
    </>
  );
}

const CLOSED_LABEL = { ARCHIVED: "Archived", KEPT: "Kept", SKIPPED: "Skipped", APPLIED: "Applied", SPAM: "Reported as spam", GONE: "Gone" } as const;

const TASK_LABEL = { TASK: "Task", WAITING_FOR: "Waiting for", REPLY: "Reply draft" } as const;

/** The Proposals of the Apply form: ticked there, with the Archive of the row as the form's checkbox. */
const inForm = (act: string): act is keyof typeof TASK_LABEL => act in TASK_LABEL;

/** What the user is told when Undo all could not take the text out: from the arguments of the STAYS answer. */
export function staysLine(args: string): string {
  try {
    const { does, note } = JSON.parse(args) as { does?: string; note?: string };
    if (typeof note !== "string" || typeof does !== "string") return "The text stays in the note.";
    return does.startsWith("The text stays") ? `The text stays in ${note}.` : `${note}: ${does}.`;
  } catch {
    return "The text stays in the note.";
  }
}

/** Rows of the Inform text box that hold the whole text, counting wrapped lines. */
export function textRows(text: string): number {
  const lines = text.split("\n").reduce((n, line) => n + Math.max(1, Math.ceil(line.length / 60)), 0);
  return Math.min(16, Math.max(3, lines + 1));
}


/** The Inform of a Proposal, as the user edits it before Apply (ADR 0081). */
interface InformEdit {
  on: boolean;
  note: string;
  text: string;
  reason: string;
}

function informEdit(row: MailRunRow): InformEdit | undefined {
  const p = row.proposals.find((each) => each.act === "INFORM");
  return p && { on: true, note: p.note ?? "", text: p.text ?? "", reason: p.reason };
}

/** The Approval of a Vault act of the row, kept on screen while the user decides: `resolve` takes the answer. */
interface InformAsk {
  outcome: MailActOutcome;
  sending: boolean;
  resolve: (choice: ApprovalChoice) => void;
}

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
  reading,
  mail,
  onToggleMail,
  onNext,
  onActed,
  onClosed,
  onClose,
  onApply,
  onUndo,
  onUndoAll,
  onInform,
  onInformUndo,
  onFocus,
  onDraftSaved,
  onOpenDrafts,
}: {
  row: MailRunRow;
  now: Date;
  focused: boolean;
  keys: Map<string, RowKeys>;
  onAct: (id: string, act: MailAct, choice?: ApprovalChoice) => Promise<MailActOutcome>;
  /** The mail is open in the card. */
  reading: boolean;
  /** The opened mail: the reading pane's content, made by the Mail tab. */
  mail: ReactNode;
  onToggleMail: () => void;
  /** Closes the opened mail and opens the next open card's; absent when no open card follows. */
  onNext?: () => void;
  onActed: (id: string, act: MailAct) => void;
  onClosed: (id: string) => void;
  onClose: MailRunActions["onClose"];
  onApply: MailRunActions["onApply"];
  onUndo: MailRunActions["onUndo"];
  /** Undo all starts: the toast of this or another mail is not offered beside it. */
  onUndoAll: () => void;
  onInform: MailRunActions["onInform"];
  onInformUndo: MailRunActions["onInformUndo"];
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
  /** The Vault act of Inform or its undo: the backend asks, the card shows the exact request, the user answers Once or
   * Deny. "denied" ends the set. */
  /** What Undo all says about the text Inform added, when it could not take it out now. */
  const [undoNote, setUndoNote] = useState("");
  const [informAsk, setInformAsk] = useState<InformAsk | undefined>(undefined);
  const approvalRef = useRef<HTMLElement>(null);
  useEffect(() => approvalRef.current?.focus(), [informAsk?.outcome]);
  const askVault = async (
    call: (choice?: ApprovalChoice) => Promise<MailActOutcome>,
  ): Promise<"done" | "denied" | { stays: string }> => {
    try {
      let outcome = await call();
      while (outcome.status === "APPROVAL_NEEDED") {
        const asked = outcome;
        const choice = await new Promise<ApprovalChoice>((resolve) =>
          setInformAsk({ outcome: asked, sending: false, resolve }),
        );
        setInformAsk({ outcome: asked, sending: true, resolve: () => undefined });
        outcome = await call(choice);
      }
      if (outcome.status === "STAYS") return { stays: staysLine(outcome.arguments) };
      return outcome.status === "DONE" ? "done" : "denied";
    } finally {
      setInformAsk(undefined);
    }
  };
  const undoTasks = async () => {
    setUndoing("busy");
    setUndoNote("");
    let informUndone = false;
    try {
      // The text comes out of the note first, under its own Approval; a denied one leaves everything as it is.
      if (row.applied.includes("INFORM")) {
        informUndone = true;
        try {
          const answered = await askVault((choice) => onInformUndo(row.mailId, choice));
          if (answered === "denied") {
            setUndoing("idle");
            return;
          }
          // The text cannot be taken out (changed, moved, or the note is too long): the Tasks and the Archive go on.
          if (typeof answered === "object") {
            setUndoNote(answered.stays);
            setInform(undefined); // the same text is not offered again for the note the user changed
          }
        } catch (error) {
          // No Vault is in use: the Tasks and the Archive are undone now, and the text comes out once a Vault is back.
          if (!(error instanceof BackendRejected && error.code === "mail-unavailable")) throw error;
          setUndoNote(
            `No Vault is in use, so the text Inform added to ${row.informNote ?? "the note"} is still there. Press Undo all again when a Vault is in use to take it out.`,
          );
        }
      }
      await onUndo(row.mailId);
    } catch (error) {
      setUndoProblem(informUndone && !(error instanceof BackendRejected && error.code.startsWith("mail-run-undo")) ? informRefusal(error) : undoRefusal(error));
      setUndoing("failed");
      return;
    }
    setUndoing("idle");
    onFocus(row.mailId); // the row is open again: the keys act on it
    rowRef.current?.focus(); // the Undo all button is gone, and the focus must not fall to the page
  };
  const acts = useMailActs(row.mailId, !archived && !reported, archived, onAct, (act) => {
    onActed(row.mailId, act);
    if (act === "unarchive" && undoAfterUnarchive.current) {
      undoAfterUnarchive.current = false;
      void undoTasks();
    }
  }, reported, reported);
  // A denied or failed unarchive ends the wait: the Tasks stay.
  useEffect(() => {
    if (acts.state.kind === "done" || acts.state.kind === "failed") undoAfterUnarchive.current = false;
  }, [acts.state.kind]);
  const undoAll = () => {
    if (undoing === "busy") return;
    onUndoAll();
    setArchivedWithApply(false);
    if (!acts.inInbox && (archived || acts.archivedHere)) {
      undoAfterUnarchive.current = true;
      acts.unarchive();
    } else void undoTasks();
  };
  const rowRef = useRef<HTMLLIElement>(null);
  const [edits, setEdits] = useState<TaskEdit[]>(() => taskEdits(row));
  const [inform, setInform] = useState<InformEdit | undefined>(() => informEdit(row));
  /** Inform was tried in this row and not made (denied or failed): its part of the form stays after Apply. */
  const [informTried, setInformTried] = useState(false);
  const informText = useRef<HTMLTextAreaElement>(null);
  // `rows` is the least height; the box grows to hold the text at the width it has, so a narrow screen does not clip it.
  useLayoutEffect(() => {
    const box = informText.current;
    if (!box) return;
    box.style.height = "auto";
    if (box.scrollHeight > box.clientHeight) box.style.height = `${box.scrollHeight + 2}px`;
  }, [inform?.text]);
  // Archive is ticked by default, except beside a Reply: the user answers first and archives when they choose.
  const [archiveOn, setArchiveOn] = useState(() => !row.proposals.some((p) => p.act === "REPLY"));
  const [applying, setApplying] = useState<"idle" | "busy" | "failed">("idle");
  const [applyProblem, setApplyProblem] = useState("");
  /** The archive was sent with the Tasks: if it is denied, the Tasks stay and the mail too. */
  const [archivedWithApply, setArchivedWithApply] = useState(false);
  const [closing, setClosing] = useState<"idle" | "busy" | "failed">("idle");
  const open = row.closed === undefined;
  const hasArchive = row.proposals.some((p) => p.act === "ARCHIVE");
  // After a partial Apply the form stays for what is not made yet: Tasks made and Inform denied or failed, or Inform
  // made and the Tasks not.
  const tasksMade = row.applied.some((act) => act !== "INFORM"); // a Reply draft counts too
  const informMade = row.applied.includes("INFORM");
  const canApply =
    (open || applied) &&
    row.state === "PROPOSED" &&
    ((edits.length > 0 && !tasksMade) || (inform !== undefined && !informMade && (open || informTried)));
  const ticked = tasksMade ? [] : edits.filter((edit) => edit.on);
  const archiveNow = hasArchive && archiveOn && acts.inInbox;
  const informNow = inform?.on === true && !informMade;
  const blank = ticked.some((edit) => !edit.title.trim()) || (informNow && (!inform.note.trim() || !inform.text.trim()));
  const apply = usePresence(canApply);
  /** The Tasks first, then Inform and then the archive, each Vault or mailbox act with its own Approval; a denied one
   * leaves what came before it (ADR 0076, ADR 0081). */
  const applySet = async () => {
    if (applying === "busy" || blank || (ticked.length === 0 && !archiveNow && !informNow)) return;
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
    if (informNow) {
      setInformTried(true);
      try {
        const answered = await askVault((choice) => onInform(row.mailId, inform.note.trim(), inform.text.trim(), choice));
        if (answered === "denied") {
          setApplyProblem("Inform was denied. Nothing was written. Apply again to retry, or change the note first.");
          setApplying("failed");
          return; // the Tasks stay; the Archive waits for the user
        }
      } catch (error) {
        setApplyProblem(informRefusal(error));
        setApplying("failed");
        return;
      }
    }
    setApplying("idle");
    setApplyProblem("");
    if (archiveNow) {
      setArchivedWithApply(ticked.length > 0 || informNow);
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
  const applyKey = canApply && (ticked.length > 0 || informNow); // applySet ignores a press while it is busy
  keys.set(row.mailId, {
    archive: applyKey
      ? () => void applySet()
      : (open || applied) && acts.inInbox && acts.state.kind !== "busy" && acts.state.kind !== "asking"
        ? acts.archive
        : undefined,
    keep: canKeep ? () => close("KEPT") : undefined,
    skip: open ? () => close("SKIPPED") : undefined,
    undo: acts.inSpam ? acts.unspam : acts.unarchive, // the toast offers it before the report shows the row closed
  });
  const name = row.found ? sender.name || "(unknown sender)" : "Gmail did not return this mail";
  const headId = `${row.mailId}-head`;
  const formId = `${row.mailId}-apply`;
  // A done row is one line; while an Approval is asked in it, it is laid out as a card so the Approval has the room.
  const approvalOpen = acts.state.kind === "asking" || acts.state.kind === "busy" || informAsk !== undefined;
  const slim = row.closed !== undefined && !approvalOpen;
  const unsubscribeLink = unsubscribeOf(row);
  const showLabel = row.closed !== undefined && !(row.closed === "APPLIED" && row.applied.length > 0);
  const sentence = row.state === "PROPOSED" ? proposalSentence(row.proposals, row.spam) : "";
  const head = (
    <div id={headId} className={`flex min-w-0 items-center text-sm ${slim ? "flex-1 basis-0 gap-2 max-sm:basis-full" : "gap-2.5"}`}>
      <span aria-hidden="true" className="mail-avatar">
        {row.found ? initials(sender.name) : "?"}
      </span>
      <span className="min-w-0 truncate font-semibold text-ink">{name}</span>
      {row.found && (
        <span title={row.subject || undefined} className="min-w-0 flex-1 truncate text-muted">
          {row.subject || "(no subject)"}
        </span>
      )}
      <span className={`ml-auto flex-none font-mono text-[0.6875rem] text-muted ${slim ? "hidden" : ""}`}>{row.found ? listDate(row.date, now) : ""}</span>
    </div>
  );
  const madeText = row.applied
    .map((act) => (act === "INFORM" ? (row.informNote ? `Inform in ${row.informNote}` : "Inform") : inForm(act) ? TASK_LABEL[act] : "Task"))
    .join(", ");
  const made = row.applied.length > 0 && (
    <div className={`flex min-w-0 items-center gap-2 ${slim ? "grow-[1.4] sm:basis-0 max-sm:basis-auto" : "flex-wrap"}`}>
      <p className={`m-0 text-sm text-ink ${slim ? "min-w-0 truncate" : ""}`} title={slim ? madeText : undefined}>
        <span className={`hud-label ${slim ? "sr-only" : ""}`}>Made</span>{" "}
        {madeText}
        {row.applied.includes("REPLY") && acts.inInbox && (
          <span className="text-muted">
            <span aria-hidden="true" className={slim ? "hidden" : undefined}> · still in the inbox</span>
            <span className="sr-only">The mail stays in the inbox until you archive it.</span>
          </span>
        )}
      </p>
      {/* Not while the Archive of the same Apply asks its Approval: the Tasks would go and the mail be archived. */}
      {acts.state.kind !== "busy" && acts.state.kind !== "asking" && !informAsk && (
        <BusyButton busy={undoing === "busy"} onClick={undoAll} describedBy={headId} className="hud-button flex-none">
          Undo all
        </BusyButton>
      )}
    </div>
  );
  const buttons = (open || archived || applied || reported || settled || apply.mounted) && (
    <div className={`run-actions flex flex-wrap items-start gap-2 ${slim ? "ml-auto" : "border-t border-line-soft pt-3"}`}>
      {apply.mounted && (
        <button
          type="submit"
          form={formId}
          inert={apply.closing}
          aria-describedby={headId}
          aria-disabled={applying === "busy" || blank || (ticked.length === 0 && !archiveNow && !informNow) || undefined}
          className="hud-button hud-button-primary aria-disabled:cursor-default aria-disabled:opacity-40"
        >
          Apply
        </button>
      )}
      {open && canKeep && (
        <BusyButton busy={closing === "busy"} onClick={() => close("KEPT")} describedBy={headId} className="hud-button">
          Keep
        </BusyButton>
      )}
      {row.found && (
        <button
          type="button"
          aria-expanded={reading}
          aria-controls={`${row.mailId}-mail`}
          aria-describedby={headId}
          onClick={onToggleMail}
          className="hud-button"
        >
          {reading ? "Hide mail" : "Read mail"}
        </button>
      )}
      <MailActsPanel
        acts={acts}
        hideArchive={settled || (canApply && hasArchive && acts.inInbox)}
        reportSpam={offersReportSpam(row.closed)}
        unsubscribe={unsubscribeLink}
        unsubscribeHost={unsubscribeLink ? shownHost(httpsHost(unsubscribeLink) ?? "") : undefined}
        describedBy={headId}
        hideUndo={row.applied.length > 0}
        quiet
        className="run-acts"
      />
      {open && (
        <BusyButton busy={closing === "busy"} onClick={() => close("SKIPPED")} describedBy={headId} className="hud-button sm:ml-auto">
          Skip
        </BusyButton>
      )}
    </div>
  );
  return (
    <li
      ref={rowRef}
      tabIndex={-1}
      data-mail-id={row.mailId}
      aria-labelledby={headId}
      aria-current={focused ? "true" : undefined}
      // Whatever the user touches in a card is the card the keys act on.
      onFocusCapture={() => onFocus(row.mailId)}
      onClickCapture={() => onFocus(row.mailId)}
      className={`${slim ? "run-slim" : "run-card"} flex flex-col gap-3 outline-none`}
    >
      {slim ? (
        <div className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-2 max-sm:gap-x-1.5">
          {head}
          {showLabel && <p className={`hud-label m-0 ${row.applied.length > 0 ? "max-sm:sr-only" : ""}`}>{CLOSED_LABEL[row.closed!]}</p>}
          {made}
          {buttons}
        </div>
      ) : (
        <>
          {head}
          {row.closed && (
            <div className="flex flex-wrap items-center gap-2">
              {showLabel && <p className="hud-label m-0">{CLOSED_LABEL[row.closed]}</p>}
              {made}
            </div>
          )}
          {sentence && <p className="m-0 text-lg leading-snug font-semibold text-ink">{sentence}</p>}
          <ProposalLine row={row} assistant={assistant} />
        </>
      )}
      {/* A closed row's Apply form slides out, then leaves the row at its animationend (app.css .run-exit). */}
      {apply.mounted && (
        <form
          id={formId}
          aria-label="Apply Proposals"
          data-leaving={apply.closing || undefined}
          inert={apply.closing}
          onAnimationEnd={(event) => {
            if (event.target === event.currentTarget) apply.done();
          }}
          className="run-exit flex flex-col gap-3"
          onSubmit={(event) => {
            event.preventDefault();
            void applySet();
          }}
        >
          {!tasksMade && edits.map((edit, i) => {
            const set = (change: Partial<TaskEdit>) =>
              setEdits((all) => all.map((each, at) => (at === i ? { ...each, ...change } : each)));
            return (
              <div key={edit.act} className="grid grid-cols-1 gap-x-3 gap-y-2 sm:grid-cols-[8rem_1fr_10rem] sm:items-center">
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
                  className="hud-input min-w-0"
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
                {edit.reason && <span className="text-sm text-muted sm:col-span-2 sm:col-start-2">{edit.reason}</span>}
                {edit.draft && (
                  <p aria-label="Draft text" className="m-0 whitespace-pre-wrap border-l-2 border-line pl-3 text-sm text-ink sm:col-span-2 sm:col-start-2">
                    {edit.draft}
                  </p>
                )}
              </div>
            );
          })}
          {inform && !informMade && (
            <div className="grid grid-cols-1 gap-x-3 gap-y-2 sm:grid-cols-[8rem_1fr_10rem] sm:items-center">
              <label className="flex items-center gap-2 text-sm text-ink">
                <input
                  type="checkbox"
                  checked={inform.on}
                  onChange={(event) => setInform({ ...inform, on: event.target.checked })}
                />
                Inform
              </label>
              <input
                aria-label="Inform note"
                value={inform.note}
                onChange={(event) => setInform({ ...inform, note: event.target.value })}
                className="hud-input min-w-0 sm:col-span-2"
                autoComplete="off"
              />
              <textarea
                ref={informText}
                aria-label="Inform text"
                value={inform.text}
                rows={textRows(inform.text)}
                onChange={(event) => setInform({ ...inform, text: event.target.value })}
                className="hud-input min-w-0 resize-y sm:col-span-2 sm:col-start-2"
              />
              {inform.reason && <span className="text-sm text-muted sm:col-span-2 sm:col-start-2">{inform.reason}</span>}
              {inform.on && (
                <span className="text-sm text-muted sm:col-span-2 sm:col-start-2">The Vault asks its own Approval and shows the text.</span>
              )}
            </div>
          )}
          {ticked.some((edit) => !edit.title.trim()) && (
            <p id={`${row.mailId}-blank`} className="m-0 text-sm text-danger">
              Give each ticked Task a title.
            </p>
          )}
          {informNow && (!inform.note.trim() || !inform.text.trim()) && (
            <p className="m-0 text-sm text-danger">Give Inform a note and a text.</p>
          )}
          {hasArchive && acts.inInbox && (
            <label className="flex items-center gap-2 text-sm text-ink">
              <input type="checkbox" checked={archiveOn} onChange={(event) => setArchiveOn(event.target.checked)} />
              Archive
            </label>
          )}
          {archiveNow && <p className="m-0 text-sm text-muted">Archive asks its own Approval.</p>}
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
      {informMade && (archived || acts.archivedHere) && (undoing === "busy" || approvalOpen) && (
        <p className="m-0 text-sm text-muted">
          Undo all asks two Approvals: Gmail’s for bringing the mail back and the Vault’s for the note. One Approval never
          covers a set.
        </p>
      )}
      {undoNote && (
        <p role="status" className="m-0 text-sm text-ink">
          {undoNote}
        </p>
      )}
      {informAsk && (
        <ActApproval
          ref={approvalRef}
          outcome={informAsk.outcome}
          sending={informAsk.sending}
          onAnswer={informAsk.resolve}
        />
      )}
      {archivedWithApply && acts.state.kind === "done" && !acts.archivedHere && (
        <p role="status" className="m-0 text-sm text-ink">The Tasks were made. The mail stays in the inbox.</p>
      )}
      {undoing === "failed" && (
        <p role="alert" className="m-0 text-sm text-danger">
          {undoProblem}
        </p>
      )}
      {!slim && buttons}
      {closing === "failed" && (
        <p role="alert" className="m-0 text-sm text-danger">
          The row was not marked. Try again.
        </p>
      )}
      {reading && (
        <div id={`${row.mailId}-mail`} className="run-mail flex flex-col gap-3 border-t border-line-soft pt-3">
          {mail}
          {onNext && (
            <button type="button" onClick={onNext} aria-describedby={headId} className="hud-button self-start">
              Next
            </button>
          )}
        </div>
      )}
    </li>
  );
}

/** How long the Undo toast stays after an Archive. */
const TOAST_MS = 8000;

/** How long a screen reader's status keeps its text: long enough to be read, so it never holds an old count. */
const ANNOUNCE_MS = 4000;

function typing(target: EventTarget | null): boolean {
  return target instanceof HTMLElement && (target.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName));
}

/** What the Mail tab gives a card to show the opened mail with. */
export interface RunMailProps {
  id: string;
  /** Changes when a draft was saved or Undo all deleted it: the mail is read again, so it shows the draft as it is. */
  version: number;
}

/**
 * The Mail Inbox Run Report as a view of the Mail tab (ADR 0074): a summary of the latest run, then the rows of the
 * report in its order, the open rows of earlier runs included: a card for each open mail, a slim line for each closed
 * one. "Read mail" opens the mail in its card through `renderMail`; the address `#/mail/<id>` follows the opened card.
 *
 * Keys (RUN_KEYS): one listener for the life of the view reads the rows and the focus through refs, so a key pressed
 * while the view renders again is not lost (PER-198).
 */
export function MailRun({
  actions,
  onAct,
  renderMail,
  onOpenDrafts,
  openId,
  onOpenId,
}: {
  actions: MailRunActions;
  onAct: (id: string, act: MailAct, choice?: ApprovalChoice) => Promise<MailActOutcome>;
  renderMail: (props: RunMailProps) => ReactNode;
  /** Opens the Draft replies folder. */
  onOpenDrafts: () => void;
  /** The mail of the address: its card opens. */
  openId?: string;
  /** Told the mail whose card the user opened, or undefined when it closed, for the address. */
  onOpenId?: (id: string | undefined) => void;
}) {
  const [report, setReport] = useState<MailRunReport | undefined>(undefined);
  const [state, setState] = useState<"loading" | "ready" | "failed">("loading");
  const [starting, setStarting] = useState(false);
  const [problem, setProblem] = useState("");
  const [finished, setFinished] = useState<Finished>("");
  /** What a screen reader hears of a run: its start and its end, not each count that a Keep or Skip changes. */
  const [announce, setAnnounce] = useState("");
  const [focusId, setFocusId] = useState<string | undefined>(undefined);
  const [toast, setToast] = useState<{ id: string; act: MailAct; name: string } | undefined>(undefined);
  /** The mails opened in their cards. */
  const [reading, setReading] = useState<ReadonlySet<string>>(new Set());
  const [fresh, setFresh] = useState<Record<string, number>>({});
  const wasRunning = useRef(false);
  /** The id of the report a run started from, to tell a run that took nothing; set when Run now starts. */
  const startedFrom = useRef<{ id: number | undefined } | undefined>(undefined);
  const now = useRef(new Date());
  const latest = useRef({ actions });
  latest.current = { actions };
  const rowsRef = useRef<MailRunRow[]>([]);
  rowsRef.current = report?.rows ?? [];
  const focusRef = useRef(focusId);
  focusRef.current = focusId;
  /** Set by a key step or a move after an act: only then does the row take the DOM focus, not when a mouse opened it. */
  const takeFocus = useRef(false);
  /** Counts the moves, so a move to the card that has the focus mark already takes the DOM focus too. */
  const [focusMoves, setFocusMoves] = useState(0);
  const focusOn = (id: string) => {
    takeFocus.current = true;
    setFocusId(id);
    setFocusMoves((moves) => moves + 1);
  };
  const keys = useRef(new Map<string, RowKeys>());
  const listRef = useRef<HTMLUListElement>(null);
  /** The mail whose card the address names: set by a card the user opened, or by an address that arrived. */
  const addressed = useRef<string | undefined>(undefined);
  const cardOf = (id: string) => [...(listRef.current?.children ?? [])].find((el) => (el as HTMLElement).dataset.mailId === id) as HTMLElement | undefined;
  const openMail = (id: string, on: boolean, fromAddress = false) => {
    if (!on && document.getElementById(`${id}-mail`)?.contains(document.activeElement)) cardOf(id)?.focus(); // not to the page
    setReading((was) => {
      const next = new Set(was);
      if (on) next.add(id);
      else next.delete(id);
      return next;
    });
    if (fromAddress) return;
    if (on) {
      addressed.current = id;
      onOpenId?.(id);
    } else if (addressed.current === id) {
      addressed.current = undefined;
      onOpenId?.(undefined);
    }
  };
  const openMailRef = useRef(openMail);
  openMailRef.current = openMail;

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
  /** Reads the report; true while a run goes, and after a failed read, so the polling goes on. `onFound` is told the
   * report when it is the one on screen now. */
  const read = (onFound?: (found: MailRunReport | undefined) => void): Promise<boolean> => {
    const request = ++reads.current;
    return latest.current.actions.onReport().then(
      (found) => {
        setState("ready");
        if (!apply(request, found)) return true; // dropped: the polling reads again
        onFound?.(found);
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
  }, []);

  /** The run ended: the line says how, and the refusal of a Run now that met this run is done with. */
  const ended = (before: number | undefined, answered: MailRunReport) => {
    now.current = new Date();
    const kind = finishedKind(before, answered);
    setFinished(kind);
    setAnnounce(finishedText(kind, answered.open));
    setProblem("");
    startedFrom.current = undefined;
  };

  // A run goes on in the background: read the report again until it ended. A failed read does not stop the polling.
  const running = starting || report?.running === true;
  useEffect(() => {
    if (report?.running) {
      wasRunning.current = true;
      return pollWhile(read);
    }
    if (wasRunning.current) {
      wasRunning.current = false;
      if (report) ended(startedFrom.current?.id, report);
    }
  }, [report?.running]);

  const run = () => {
    const before = report?.id;
    const request = ++reads.current;
    startedFrom.current = { id: before };
    setStarting(true);
    setProblem("");
    setFinished("");
    setAnnounce("Reading your inbox.");
    latest.current.actions.onRun().then(
      (started) => {
        const used = apply(request, started);
        setState("ready");
        setStarting(false);
        if (!used) {
          // a newer answer is on screen, and may not know this run: read again, and say how the run ended if it has
          void read((found) => {
            if (found && !found.running) ended(before, found);
          });
        } else if (!started.running) ended(before, started);
      },
      (error: unknown) => {
        setStarting(false);
        setProblem(runRefusal(error));
        // A run goes already (the schedule's): read it, so the view shows it and polls until it ends.
        if (error instanceof BackendRejected && error.code === "mail-run-running") void read();
        else startedFrom.current = undefined;
      },
    );
  };

  /** Moves the focus to the open row after `id`, or to `id` itself when it was the last open one. */
  const moveFrom = (id: string) => focusOn(nextOpenRow(rowsRef.current, id) ?? id); // no open card left: the done line

  const nameOf = (id: string) => {
    const row = rowsRef.current.find((each) => each.mailId === id);
    return (row && (parseSender(row.from).name || row.subject)) || "the mail";
  };

  const acted = (id: string, act: MailAct) => {
    void read();
    if (act === "archive" || act === "spam") {
      setToast({ id, act, name: nameOf(id) });
      moveFrom(id);
    } else {
      setToast(undefined);
      // The Approval of the undo is gone: the focus is on the card again, so the keys act on it. Said once, not on the card.
      setAnnounce("Back in the inbox.");
      focusOn(id);
    }
  };

  useEffect(() => {
    if (!toast) return;
    const timer = setTimeout(() => setToast(undefined), TOAST_MS);
    return () => clearTimeout(timer);
  }, [toast]);

  useEffect(() => {
    if (!announce || running) return;
    const timer = setTimeout(() => setAnnounce(""), ANNOUNCE_MS);
    return () => clearTimeout(timer);
  }, [announce, running]);

  const undoToast = () => {
    if (!toast) return;
    keys.current.get(toast.id)?.undo?.(); // the row asks its Approval in place
    setToast(undefined);
  };
  const undoToastRef = useRef(undoToast);
  undoToastRef.current = undoToast;

  useEffect(() => {
    if (focusId === undefined || !takeFocus.current) return;
    takeFocus.current = false;
    const row = cardOf(focusId);
    row?.focus();
    row?.scrollIntoView?.({ block: "nearest" });
  }, [focusId, focusMoves]);

  // The address names a mail: its card opens. The address going away (the card closed) closes it. Browser Back is out of scope: the app sets the address with replaceState.
  useEffect(() => {
    if (openId === addressed.current) return;
    if (openId === undefined) {
      const was = addressed.current;
      addressed.current = undefined;
      if (was) openMailRef.current(was, false, true);
    } else if (report?.rows.some((row) => row.mailId === openId && row.found)) {
      addressed.current = openId;
      openMailRef.current(openId, true, true);
      focusOn(openId);
    }
  }, [openId, report?.rows]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      // A key App took, such as the letter of a G sequence, is not a run key.
      if (event.defaultPrevented || event.metaKey || event.ctrlKey || event.altKey || event.shiftKey || typing(event.target)) return;
      const focusedId = focusRef.current;
      const row = rowsRef.current.find((each) => each.mailId === focusedId);
      // Enter on the card (not on a button of it) opens or closes its mail. Escape closes it, and does nothing else
      // (not even keep other handlers from it) while the mail is closed, so App's Escape still closes its drawer.
      const onCard = event.target === document.body || (event.target as HTMLElement).dataset?.mailId !== undefined;
      const isOpen = focusedId !== undefined && document.getElementById(`${focusedId}-mail`) !== null;
      if ((event.key === "Escape" && isOpen) || (event.key === "Enter" && onCard)) {
        if (focusedId === undefined || !row?.found || listRef.current?.offsetParent === null) return;
        openMailRef.current(focusedId, event.key === "Enter" ? !isOpen : false);
        event.preventDefault();
        return;
      }
      const pressed = runKey(event.key, rowsRef.current, focusedId);
      if (!pressed) return;
      if ("focus" in pressed) focusOn(pressed.focus);
      else if (pressed.act === "undo") undoToastRef.current();
      else {
        const focused = focusedId === undefined ? undefined : keys.current.get(focusedId);
        focused?.[pressed.act]?.();
      }
      event.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const note = report && outcomeNote(report);
  const rows = report?.rows ?? [];
  const counts = report && runCounts(report);
  const status = running ? "Reading your inbox. This can take a few minutes." : finishedText(finished, report?.open ?? 0);
  return (
    <div aria-label="Inbox run" role="region" className="flex min-h-0 flex-1 flex-col overflow-y-auto">
      <div className={`mx-auto flex w-full max-w-3xl flex-col gap-4 px-3 pt-4 @3xl:px-6 ${toast ? "pb-24" : "pb-6"}`}>
        <div className="flex flex-wrap items-start gap-x-6 gap-y-3 border-b border-line pb-4">
          <div className="min-w-0 flex-1 basis-60">
            <p className="hud-label m-0">
              Inbox run
              {report?.endedAt ? ` · ${listDate(report.endedAt, now.current)}` : ""}
            </p>
            <h2 className="m-0 text-2xl leading-tight font-semibold text-ink">{report ? runHeadline(report.open) : "Inbox run"}</h2>
          </div>
          <BusyButton busy={running} running={running} onClick={run} className="hud-button">
            Run now
          </BusyButton>
          {report?.summary && <p className="m-0 basis-full text-base leading-relaxed whitespace-pre-wrap text-ink">{report.summary}</p>}
          {counts && (
            <dl className="m-0 flex w-max max-w-full border border-line">
              {(
                [
                  ["Open", counts.open],
                  ["Applied", counts.applied],
                  ["Archived", counts.archived],
                  ...(counts.spam > 0 ? [["Spam", counts.spam] as const] : []),
                  ["Read", counts.read],
                ] as const
              ).map(([label, value]) => (
                <div key={label} className="flex flex-col-reverse border-r border-line px-4 py-2 last:border-r-0 max-sm:flex-1 max-sm:px-2">
                  <dt className="hud-label">{label}</dt>
                  <dd className="m-0 font-mono text-xl text-ink">{value}</dd>
                </div>
              ))}
            </dl>
          )}
          {note && <p className="m-0 basis-full text-sm text-warn">{note}</p>}
          {report?.olderNotRead && <p className="m-0 basis-full text-sm text-muted">Older mail was not read.</p>}
          <p aria-hidden="true" className="m-0 basis-full font-mono text-label tracking-label text-muted uppercase max-sm:hidden">
            {RUN_KEYS.next} {RUN_KEYS.previous} move · {RUN_KEYS.archive} archive (apply, on a row with Tasks) · {RUN_KEYS.keep} keep · {RUN_KEYS.skip} skip · {RUN_KEYS.undo} undo · Enter read
          </p>
          <p className="m-0 basis-full text-sm text-muted empty:hidden">{status}</p>
          <p role="status" className="sr-only">
            {running ? "Reading your inbox." : announce}
          </p>
        </div>
        {problem && (
          <p role="alert" className="m-0 text-sm text-danger">
            {problem}
          </p>
        )}
        {state === "loading" && <p className="m-0 text-sm text-muted">Loading…</p>}
        {state === "failed" && (
          <p role="alert" className="m-0 text-sm text-danger">
            The report could not be read. Check the backend and try again.
          </p>
        )}
        {state === "ready" && !report && <p className="m-0 text-sm text-muted">No run yet. Press Run now to read a batch of your inbox mail.</p>}
        {report && (
          <ul ref={listRef} aria-label="Inbox run mails" className="m-0 flex list-none flex-col gap-3 p-0">
            {rows.map((row) => {
              const next = nextOpenRow(rows, row.mailId);
              return (
                <RunRow
                  key={row.mailId}
                  row={row}
                  now={now.current}
                  focused={row.mailId === focusId}
                  keys={keys.current}
                  onAct={onAct}
                  reading={reading.has(row.mailId)}
                  mail={reading.has(row.mailId) ? renderMail({ id: row.mailId, version: fresh[row.mailId] ?? 0 }) : null}
                  onToggleMail={() => openMail(row.mailId, !reading.has(row.mailId))}
                  onNext={
                    next
                      ? () => {
                          openMail(row.mailId, false);
                          openMail(next, true);
                          focusOn(next);
                        }
                      : undefined
                  }
                  onActed={acted}
                  onClosed={moveFrom}
                  onDraftSaved={(id) => {
                    focusOn(id); // the Apply button is gone with the form: the focus goes to the card, now a done line
                    setFresh((was) => ({ ...was, [id]: (was[id] ?? 0) + 1 })); // an opened mail reads again: the draft exists now
                  }}
                  onOpenDrafts={onOpenDrafts}
                  onClose={(id, closed) => {
                    const request = ++reads.current;
                    setToast(undefined); // the toast's Undo belongs to the mail before this one
                    return latest.current.actions.onClose(id, closed).then((closedReport) => {
                      if (!apply(request, closedReport)) void read(); // a newer report is on screen and may not know this close
                      return closedReport;
                    });
                  }}
                  onApply={(id, tasks) => {
                    const request = ++reads.current;
                    setToast(undefined);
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
                  onUndoAll={() => setToast(undefined)}
                  onUndo={(id) => {
                    const request = ++reads.current;
                    return latest.current.actions.onUndo(id).then(
                      (next) => {
                        apply(request, next);
                        // The opened mail reads again, without the draft Undo all deleted.
                        setFresh((was) => ({ ...was, [id]: (was[id] ?? 0) + 1 }));
                        return next;
                      },
                      (error: unknown) => {
                        void read(); // the backend may have removed some Tasks: show what is left
                        throw error;
                      },
                    );
                  }}
                  onInform={(id, note, text, choice) => {
                    setToast(undefined);
                    return latest.current.actions.onInform(id, note, text, choice).then((outcome) => {
                      if (outcome.status === "DONE") void read(); // the row is applied now
                      return outcome;
                    });
                  }}
                  onInformUndo={(id, choice) =>
                    latest.current.actions.onInformUndo(id, choice).then((outcome) => {
                      if (outcome.status === "DONE") void read();
                      return outcome;
                    })
                  }
                  onFocus={setFocusId}
                />
              );
            })}
          </ul>
        )}
      </div>
      {/* The toast floats at the foot of the view: a zero-height sticky box, so it moves nothing in the list. Its live
          region is in the page before it has text, so a screen reader reads the text when it comes. */}
      <div className="sticky bottom-3 z-10 h-0 flex-none px-3">
        <p
          role="status"
          className={
            toast
              ? "m-0 mx-auto flex w-full max-w-md -translate-y-full items-center gap-3 border border-line bg-crust py-2 pr-2 pl-4 text-sm text-ink shadow-[0_8px_28px_var(--color-shadow)]"
              : "sr-only"
          }
        >
          {toast && (
            <>
              <span className="min-w-0 truncate">{toast.act === "spam" ? `Reported ${toast.name} as spam.` : `Archived ${toast.name}.`}</span>
              <button type="button" aria-keyshortcuts={RUN_KEYS.undo} className="hud-button ml-auto flex-none" onClick={undoToast}>
                Undo
              </button>
            </>
          )}
        </p>
      </div>
    </div>
  );
}
