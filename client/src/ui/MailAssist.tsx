import { useCallback, useEffect, useId, useRef, useState, type ReactNode, type RefObject } from "react";
import { BackendRejected, type HarnessValues, type MailAssist, type MailDraft, type MailProposal, type MailVerdict } from "../capture/port";
import { Icon } from "./Icon";
import { NOT_PROPOSED, assistFailure, dayDate, draftsFullText, flagsMail, onOpen, senderCheck, storedFailures, warningHeadings, type AssistPart } from "./mail";

export interface MailAssistActions {
  onSettings: () => Promise<HarnessValues>;
  onAssist: (id: string) => Promise<MailAssist>;
  onSummarize: (id: string) => Promise<string>;
  onCheck: (id: string) => Promise<MailVerdict>;
  onRevise: (id: string, current?: string, instruction?: string) => Promise<string>;
  onSave: (id: string, body: string) => Promise<MailDraft>;
  onDiscard: (id: string) => Promise<void>;
  /** Opens a new Session with the mail attached, and shows it in the chat (ADR 0058). */
  onDiscuss: (id: string) => Promise<void>;
  /** The stored proposal, or one the model makes now (ADR 0066). On demand only. */
  onPropose: (id: string) => Promise<MailProposal>;
  /** A local Task with this title, in no Project and not linked to the mail. Resolves to its id. */
  onCreateTask: (title: string) => Promise<string>;
  /** Deletes the Task just added: the Undo of the Task act. */
  onDeleteTask: (taskId: string) => Promise<void>;
}

/** A failed call in words, with a way to ask again unless asking again gives the same answer. */
export interface Failure {
  text: string;
  retry?: () => void;
  /** Failed before the mail opened: shown as a status, so it does not interrupt a screen reader on every open. */
  stored?: boolean;
}

export type DraftWork = "revise" | "save" | "discard";

/** How long the Undo of an added Task stays, as the Undo toast of the Inbox run. */
const UNDO_MS = 8000;

/**
 * What the local model writes about the open mail (ADR 0038), around its body: the warning and the summary above,
 * the draft reply below. Keyed by the mail: a revision not accepted is lost when the user leaves the mail.
 */
export function MailAssistPane({
  mailId,
  subject,
  actions,
  settings,
  onArchive,
  archiveWaiting = false,
  onKeep,
  focusDraft = false,
  onDraftShown,
  children,
}: {
  mailId: string;
  subject: string;
  actions: MailAssistActions;
  /** The Harness Settings, read once by the Mail tab; empty when they could not be read. */
  settings: Promise<HarnessValues>;
  /** The same archive act as the Archive button; absent for a mail that is not in the inbox. */
  onArchive?: () => void;
  /** An act is being sent or its Approval is open: the proposal's Archive would start nothing. */
  archiveWaiting?: boolean;
  /** Opens the next mail of the list; absent when none follows. */
  onKeep?: () => void;
  /** Scrolls to the draft once it is read: Apply of a Reply saved it just now (ADR 0083). */
  focusDraft?: boolean;
  /** Told once the pane has read the mail, so the scroll to the draft happens for that open only. */
  onDraftShown?: () => void;
  children: ReactNode;
}) {
  const [assist, setAssist] = useState<MailAssist>({});
  const [readFailed, setReadFailed] = useState(false);
  const [button, setButton] = useState(false);
  const [pending, setPending] = useState<AssistPart[]>([]);
  const [failures, setFailures] = useState<Partial<Record<AssistPart, Failure>>>({});
  const [cap, setCap] = useState<number | undefined>(undefined);
  const [text, setText] = useState("");
  const [instruction, setInstruction] = useState("");
  const [revision, setRevision] = useState<string | undefined>(undefined);
  const [draftBusy, setDraftBusy] = useState<DraftWork | undefined>(undefined);
  const [draftFailure, setDraftFailure] = useState<Failure | undefined>(undefined);
  const [discussing, setDiscussing] = useState(false);
  const [discussFailure, setDiscussFailure] = useState<Failure | undefined>(undefined);
  const [proposing, setProposing] = useState(false);
  const [proposalNote, setProposalNote] = useState<{ text: string; failed: boolean; retry?: () => void } | undefined>(undefined);
  const [added, setAdded] = useState<{ taskId: string; title: string } | undefined>(undefined);
  const live = useRef(true);
  const reads = useRef(0);
  const verdictRef = useRef<HTMLDivElement>(null);
  const summaryRef = useRef<HTMLDivElement>(null);
  const buttonRef = useRef<HTMLButtonElement>(null);
  const proposeRef = useRef<HTMLButtonElement>(null);
  const proposalRef = useRef<HTMLElement>(null);
  const focusProposal = useRef(false);
  const editorRef = useRef<HTMLTextAreaElement>(null);

  function read() {
    const request = ++reads.current;
    setReadFailed(false);
    Promise.all([actions.onAssist(mailId), settings]).then(
      ([stored, values]) => {
        if (!live.current || request !== reads.current) return;
        setAssist(stored);
        // What failed before the mail opened, also in the prefetch; a part that runs now drops its line.
        setFailures(
          Object.fromEntries(
            Object.entries(storedFailures(stored, values)).map(([part, failure]) => [
              part,
              { text: failure.text, retry: failure.retry ? () => retry(part as AssistPart) : undefined, stored: true },
            ]),
          ),
        );
        setText(stored.draft?.body ?? "");
        if (focusDraft && stored.draft) requestAnimationFrame(() => editorRef.current?.scrollIntoView({ block: "center" }));
        if (focusDraft) onDraftShown?.();
        const draftCap = values["mail_assist.draft.cap"];
        setCap(typeof draftCap === "number" ? draftCap : undefined);
        const open = onOpen(stored, values["mail_assist.summarize_on_open"] === true);
        setButton(open.button);
        void run(open.run);
      },
      () => {
        if (live.current && request === reads.current) setReadFailed(true);
      },
    );
  }

  useEffect(() => {
    live.current = true;
    read();
    return () => {
      live.current = false;
    };
    // Once per mail: the pane is keyed by it.
  }, []);

  /** Asks for the parts one after the other; each fails on its own. */
  async function run(parts: AssistPart[]) {
    if (parts.length === 0) return;
    setPending(parts);
    setFailures((current) => Object.fromEntries(Object.entries(current).filter(([part]) => !parts.includes(part as AssistPart))));
    for (const part of parts) {
      try {
        if (part === "verdict") {
          const verdict = await actions.onCheck(mailId);
          if (live.current) setAssist((current) => ({ ...current, verdict }));
        } else {
          const summary = await actions.onSummarize(mailId);
          if (live.current) setAssist((current) => ({ ...current, summary }));
        }
      } catch (error) {
        const failure = assistFailure(error);
        if (live.current) setFailures((current) => ({ ...current, [part]: { text: failure.text, retry: failure.retry ? () => retry(part) : undefined } }));
      }
      if (!live.current) return;
      setPending((current) => current.filter((waiting) => waiting !== part));
    }
  }

  function retry(part: AssistPart) {
    // The Retry button goes while the part runs: keep the focus on the part.
    const row = part === "verdict" ? verdictRef.current : summaryRef.current;
    if (row?.contains(document.activeElement)) row.focus();
    void run([part]);
  }

  async function summariseAndCheck() {
    if (pending.length > 0) return;
    await run(onOpen(assist, true).run);
    if (!live.current) return;
    if (document.activeElement === buttonRef.current) summaryRef.current?.focus();
    setButton(false);
  }

  async function draftCall<T>(work: DraftWork, call: () => Promise<T>, done: (value: T) => void, again: () => void) {
    if (draftBusy) return;
    setDraftBusy(work);
    setDraftFailure(undefined);
    try {
      const value = await call();
      if (live.current) done(value);
    } catch (error) {
      if (!live.current) return;
      if (error instanceof BackendRejected && error.code === "drafts-full") setDraftFailure({ text: draftsFullText(cap) });
      else {
        const failure = assistFailure(error);
        setDraftFailure({ text: failure.text, retry: failure.retry ? again : undefined });
      }
    } finally {
      if (live.current) setDraftBusy(undefined);
    }
  }

  function revise() {
    const empty = text.trim() === "";
    const asked = empty || instruction.trim() === "" ? undefined : instruction.trim();
    void draftCall("revise", () => actions.onRevise(mailId, empty ? undefined : text, asked), setRevision, revise);
  }

  function save(body: string) {
    void draftCall("save", () => actions.onSave(mailId, body), (draft) => setAssist((current) => ({ ...current, draft })), () => save(body));
  }

  function accept() {
    if (revision === undefined || draftBusy) return;
    setText(revision);
    setRevision(undefined);
    editorRef.current?.focus();
    save(revision);
  }

  function discardRevision() {
    setRevision(undefined);
    editorRef.current?.focus();
  }

  function discardDraft() {
    void draftCall(
      "discard",
      () => actions.onDiscard(mailId),
      () => {
        setText("");
        setInstruction("");
        setAssist((current) => ({ ...current, draft: undefined }));
        editorRef.current?.focus();
      },
      discardDraft,
    );
  }

  /** On success the chat replaces the Mail tab, and this pane with it. */
  async function discuss() {
    if (discussing) return;
    setDiscussing(true);
    setDiscussFailure(undefined);
    try {
      await actions.onDiscuss(mailId);
    } catch (error) {
      if (live.current) setDiscussFailure({ text: assistFailure(error).text, retry: () => void discuss() });
    } finally {
      if (live.current) setDiscussing(false);
    }
  }

  /** The rule of the Run (decision #31): an unchecked mail is checked first, and a flagged mail gets no proposal. */
  async function propose() {
    if (proposing) return;
    setProposing(true);
    setProposalNote(undefined);
    try {
      let verdict = assist.verdict;
      if (!verdict) {
        verdict = await actions.onCheck(mailId);
        const checked = verdict;
        if (live.current) setAssist((current) => ({ ...current, verdict: checked }));
      }
      // The Propose button goes once there is a proposal or a reason for none: the focus follows to it.
      focusProposal.current = document.activeElement === proposeRef.current;
      if (flagsMail(verdict)) return;
      const proposal = await actions.onPropose(mailId);
      if (live.current) setAssist((current) => ({ ...current, proposal }));
    } catch (error) {
      focusProposal.current = false;
      const failure = assistFailure(error);
      if (live.current) setProposalNote({ text: failure.text, failed: true, retry: failure.retry ? () => void propose() : undefined });
    } finally {
      if (live.current) setProposing(false);
    }
  }

  const flagged = assist.verdict !== undefined && flagsMail(assist.verdict);
  useEffect(() => {
    if (!focusProposal.current || (!assist.proposal && !flagged)) return;
    focusProposal.current = false;
    proposalRef.current?.focus();
  }, [assist.proposal, flagged]);

  /** Added at once, with an Undo for a while after (as the Inbox run's Archive), rather than a question first. */
  async function addTask() {
    const title = subject.trim() || "(no subject)";
    setProposalNote(undefined);
    try {
      const taskId = await actions.onCreateTask(title);
      if (live.current) setAdded({ taskId, title });
    } catch {
      if (live.current) setProposalNote({ text: "The Task could not be added.", failed: true, retry: () => void addTask() });
    }
  }

  async function undoTask() {
    if (!added) return;
    const { taskId } = added;
    setAdded(undefined);
    try {
      await actions.onDeleteTask(taskId);
      if (live.current) setProposalNote({ text: "Task removed.", failed: false });
    } catch {
      if (live.current) setProposalNote({ text: "The Task could not be removed. Delete it under Tasks.", failed: true });
    }
  }

  useEffect(() => {
    if (!added) return;
    const timer = setTimeout(() => setAdded(undefined), UNDO_MS);
    return () => clearTimeout(timer);
  }, [added]);

  // The act buttons are one sideways-scrolling row: an end with more buttons past it fades out.
  const rowRef = useRef<HTMLDivElement>(null);
  const [rowMore, setRowMore] = useState({ start: false, end: false });
  const measureRow = useCallback(() => {
    const row = rowRef.current;
    if (!row) return;
    const start = row.scrollLeft > 1;
    const end = row.scrollLeft + row.clientWidth < row.scrollWidth - 1;
    setRowMore((now) => (now.start === start && now.end === end ? now : { start, end }));
  }, []);
  useEffect(measureRow);
  useEffect(() => {
    window.addEventListener("resize", measureRow);
    return () => window.removeEventListener("resize", measureRow);
  }, [measureRow]);

  const running = pending.length > 0;
  const proposalPanel = (
    <ProposalPanel
      proposal={assist.proposal}
      flagged={flagged}
      busy={proposing}
      proposeRef={proposeRef}
      focusRef={proposalRef}
      onPropose={() => void propose()}
      onArchive={onArchive}
      archiveWaiting={archiveWaiting}
      onReply={readFailed ? undefined : () => editorRef.current?.focus()}
      onTask={() => void addTask()}
      onKeep={onKeep}
    />
  );
  return (
    <>
      <div className="flex flex-col gap-3">
        {readFailed && <FailureLine failure={{ text: "The summary and the check could not be read.", retry: read }} />}
        <VerdictNotice ref={verdictRef} verdict={assist.verdict}>
          {pending.includes("verdict") && (
            <p role="status" className="m-0 text-sm text-muted">
              Checking…
            </p>
          )}
          {failures.verdict && <FailureLine failure={failures.verdict} />}
        </VerdictNotice>
        <div ref={summaryRef} tabIndex={-1} className="flex flex-col gap-2 empty:hidden">
          {assist.summary !== undefined && (
            <section aria-label="Summary" className="record">
              <h3 className="hud-label m-0 mb-1">Summary</h3>
              <p className="m-0 text-sm leading-relaxed break-words whitespace-pre-wrap text-ink">{assist.summary}</p>
            </section>
          )}
          {pending.includes("summary") && (
            <p role="status" className="m-0 text-sm text-muted">
              Summarising…
            </p>
          )}
          {failures.summary && <FailureLine failure={failures.summary} />}
        </div>
        <div
          ref={rowRef}
          onScroll={measureRow}
          data-more-start={rowMore.start || undefined}
          data-more-end={rowMore.end || undefined}
          className="mail-assist-row flex gap-2 overflow-x-auto @3xl:flex-wrap @3xl:overflow-visible @3xl:after:hidden @3xl:pointer-fine:[&_.hud-button]:px-2.5"
        >
          {/* The open mail's Archive is in this row, next to the other things to do with it. */}
          {onArchive && (
            <BusyButton busy={archiveWaiting} onClick={onArchive} className="hud-button">
              Archive
            </BusyButton>
          )}
          {button && (
            <BusyButton ref={buttonRef} busy={running} running={running} onClick={() => void summariseAndCheck()} className="hud-button">
              Summarise and check
            </BusyButton>
          )}
          <BusyButton busy={discussing} running={discussing} onClick={() => void discuss()} className="hud-button">
            Discuss in chat
          </BusyButton>
          {/* Before there is a proposal, the panel is its Propose button, in this row. */}
          {!assist.proposal && !flagged && proposalPanel}
        </div>
        {discussFailure && <FailureLine failure={discussFailure} />}
        {(assist.proposal || flagged) && proposalPanel}
        {proposalNote &&
          (proposalNote.failed ? (
            <FailureLine failure={{ text: proposalNote.text, retry: proposalNote.retry }} />
          ) : (
            <p role="status" className="m-0 text-sm text-muted">
              {proposalNote.text}
            </p>
          ))}
        {added && (
          <p role="status" className="m-0 flex flex-wrap items-center gap-3 text-sm break-words text-ink">
            <span className="min-w-0">Task added: {added.title}. It is not linked to the mail.</span>
            <button type="button" onClick={() => void undoTask()} className="hud-button">
              Undo
            </button>
          </p>
        )}
      </div>
      {children}
      {!readFailed && (
        <DraftPanel
          text={text}
          onText={setText}
          instruction={instruction}
          onInstruction={setInstruction}
          saved={assist.draft}
          revision={revision}
          busy={draftBusy}
          failure={draftFailure}
          editorRef={editorRef}
          onRevise={revise}
          onSave={() => save(text)}
          onDiscardDraft={discardDraft}
          onAccept={accept}
          onDiscardRevision={discardRevision}
        />
      )}
    </>
  );
}

const PROPOSAL_ACTS: { act: MailProposal["act"]; label: string; unavailable: string }[] = [
  { act: "ARCHIVE", label: "Archive", unavailable: "Archive is proposed, but this mail is not in the inbox." },
  { act: "REPLY", label: "Reply", unavailable: "Reply is proposed, but the mail could not be read." },
  { act: "TASK", label: "Task", unavailable: "" },
  { act: "KEEP", label: "Keep", unavailable: "Keep is proposed. No mail follows in the list." },
  { act: "INFORM", label: "Inform", unavailable: "Inform is proposed. Apply it from the Mail Inbox Run, which shows the note and the text." },
];

/**
 * The one act the model proposes for the mail (ADR 0066), asked on demand, and the four acts with the proposed one
 * marked in words. A hint only: each act is the user's own button, and Archive asks for its Approval as any archive.
 * An act that cannot be done here is left out, except the proposed one, which stays disabled with the reason. A mail
 * the check flagged gets no proposal (decision #31), and the panel says so.
 */
export function ProposalPanel({
  proposal,
  flagged = false,
  busy,
  proposeRef,
  focusRef,
  onPropose,
  onArchive,
  archiveWaiting = false,
  onReply,
  onTask,
  onKeep,
}: {
  proposal?: MailProposal;
  flagged?: boolean;
  busy: boolean;
  proposeRef?: RefObject<HTMLButtonElement | null>;
  /** The proposal, or the reason for none: where the focus goes when the Propose button is gone. */
  focusRef?: RefObject<HTMLElement | null>;
  onPropose: () => void;
  onArchive?: () => void;
  archiveWaiting?: boolean;
  onReply?: () => void;
  onTask: () => void;
  onKeep?: () => void;
}) {
  const reasonId = useId();
  if (flagged) {
    return (
      <p ref={focusRef as RefObject<HTMLParagraphElement | null>} tabIndex={-1} role="status" className="m-0 text-sm text-muted">
        {NOT_PROPOSED}
      </p>
    );
  }
  if (!proposal) {
    return (
      <BusyButton ref={proposeRef} busy={busy} running={busy} onClick={onPropose} className="hud-button">
        Propose an act
      </BusyButton>
    );
  }
  const handlers: Record<MailProposal["act"], (() => void) | undefined> = { ARCHIVE: onArchive, REPLY: onReply, TASK: onTask, KEEP: onKeep, WAITING_FOR: undefined, UNSUBSCRIBE: undefined, INFORM: undefined };
  const blocked = PROPOSAL_ACTS.find(({ act }) => act === proposal.act && !handlers[act]);
  return (
    <section ref={focusRef} tabIndex={-1} aria-label="Proposal" className="record flex flex-col gap-2">
      <h3 className="hud-label m-0">Proposal</h3>
      <p className="m-0 text-sm break-words text-ink">{proposal.reason}</p>
      <div className="flex flex-wrap gap-2">
        {PROPOSAL_ACTS.map(({ act, label }) => {
          const onClick = handlers[act];
          const proposed = act === proposal.act;
          if (!onClick && !proposed) return null;
          const waiting = act === "ARCHIVE" && archiveWaiting;
          return (
            <button
              key={act}
              type="button"
              aria-disabled={onClick && !waiting ? undefined : true}
              aria-describedby={onClick ? undefined : reasonId}
              onClick={waiting ? undefined : onClick}
              className={`${proposed ? "hud-button hud-button-primary" : "hud-button"} aria-disabled:cursor-default aria-disabled:opacity-40`}
            >
              {label}
              {proposed && (
                <>
                  {" "}
                  <span className="hud-chip">Proposed</span>
                </>
              )}
            </button>
          );
        })}
      </div>
      {blocked && (
        <p id={reasonId} className="m-0 text-xs text-muted">
          {blocked.unavailable}
        </p>
      )}
    </section>
  );
}

/**
 * The model's check of the mail. A warning for phishing, instructions for the assistant or a failed sender check,
 * as an alert for the first and the last; without one, only the sender check, never a word that calls the mail safe.
 * The live region stays in place, out of the flow while empty, so a verdict that arrives later is read out.
 */
export function VerdictNotice({ ref, verdict, children }: { ref?: RefObject<HTMLDivElement | null>; verdict?: MailVerdict; children?: ReactNode }) {
  const headings = verdict ? warningHeadings(verdict) : [];
  const alert = verdict !== undefined && (verdict.spamOrPhishing || verdict.auth === "fail");
  return (
    <div ref={ref} tabIndex={-1} aria-live="polite" className="flex flex-col gap-2 empty:absolute">
      {verdict && headings.length > 0 && (
        <section role={alert ? "alert" : undefined} aria-label="Warning" className="mail-warning flex gap-3">
          <Icon name="warning" className="mt-0.5 h-5 w-5 text-danger" />
          <div className="min-w-0 flex-1">
            {headings.map((heading) => (
              <h3 key={heading} className="m-0 text-base font-semibold text-danger">
                {heading}
              </h3>
            ))}
            {/* The reason explains the model's flags. With only a failed sender check it is the model's all-clear. */}
            {(verdict.spamOrPhishing || verdict.assistantInstructions) && (
              <p className="m-0 mt-1 text-sm break-words text-ink">{verdict.reason}</p>
            )}
            <p className="m-0 mt-2 font-mono text-xs text-muted">{senderCheck(verdict)}</p>
          </div>
        </section>
      )}
      {verdict && headings.length === 0 && <p className="m-0 font-mono text-xs text-muted">{senderCheck(verdict)}</p>}
      {children}
    </div>
  );
}

/** The draft reply: the editor with the saved draft, its actions, and a revision the user accepts or discards. */
export function DraftPanel({
  text,
  onText,
  instruction,
  onInstruction,
  saved,
  revision,
  busy,
  failure,
  editorRef,
  onRevise,
  onSave,
  onDiscardDraft,
  onAccept,
  onDiscardRevision,
}: {
  text: string;
  onText: (text: string) => void;
  instruction: string;
  onInstruction: (instruction: string) => void;
  saved?: MailDraft;
  revision?: string;
  busy?: DraftWork;
  failure?: Failure;
  editorRef?: RefObject<HTMLTextAreaElement | null>;
  onRevise: () => void;
  onSave: () => void;
  onDiscardDraft: () => void;
  onAccept: () => void;
  onDiscardRevision: () => void;
}) {
  const editorId = useId();
  const instructionId = useId();
  const empty = text.trim() === "";
  return (
    <section aria-label="Draft" className="flex flex-col gap-3 border-t border-line pt-4">
      <label htmlFor={editorId} className="hud-label">
        Draft
      </label>
      <textarea
        id={editorId}
        ref={editorRef}
        rows={6}
        value={text}
        onChange={(event) => onText(event.target.value)}
        className="hud-input w-full text-sm leading-relaxed"
      />
      {saved && <p className="m-0 -mt-1 text-xs text-muted">Kept until {dayDate(saved.keptUntil)}</p>}
      {!empty && (
        <div className="flex flex-col gap-1">
          <label htmlFor={instructionId} className="text-xs text-muted">
            What to change
          </label>
          <input
            id={instructionId}
            type="text"
            value={instruction}
            onChange={(event) => onInstruction(event.target.value)}
            placeholder="e.g. shorter, more formal"
            className="hud-input text-sm"
          />
        </div>
      )}
      <div className="flex flex-wrap gap-2">
        <BusyButton busy={busy !== undefined} running={busy === "revise"} onClick={onRevise} className="hud-button">
          {empty ? "Draft reply" : "Amend"}
        </BusyButton>
        {!empty && (
          <BusyButton busy={busy !== undefined || text === saved?.body} running={busy === "save"} onClick={onSave} className="hud-button">
            Save
          </BusyButton>
        )}
        {(!empty || saved) && (
          <BusyButton busy={busy !== undefined} running={busy === "discard"} onClick={onDiscardDraft} className="hud-button hud-button-danger">
            Discard draft
          </BusyButton>
        )}
      </div>
      {failure && <FailureLine failure={failure} onRetry={() => editorRef?.current?.focus()} />}
      {revision !== undefined && (
        <section aria-label="Revision" className="record flex flex-col gap-2">
          <h3 className="hud-label m-0">Revision</h3>
          <p className="m-0 text-sm leading-relaxed break-words whitespace-pre-wrap text-ink">{revision}</p>
          <div className="flex flex-wrap gap-2">
            <BusyButton busy={busy !== undefined} onClick={onAccept} className="hud-button hud-button-primary">
              Accept
            </BusyButton>
            <button type="button" onClick={onDiscardRevision} className="hud-button">
              Discard
            </button>
          </div>
        </section>
      )}
    </section>
  );
}

function FailureLine({ failure, onRetry }: { failure: Failure; onRetry?: () => void }) {
  return (
    <div className="flex flex-wrap items-center gap-3">
      <p role={failure.stored ? "status" : "alert"} className="m-0 text-sm text-danger">
        {failure.text}
      </p>
      {failure.retry && (
        <button
          type="button"
          onClick={() => {
            onRetry?.();
            failure.retry?.();
          }}
          className="hud-button"
        >
          Retry
        </button>
      )}
    </div>
  );
}

/**
 * aria-disabled, not disabled, while a call runs: a disabled button drops the focus. The one whose call runs shows
 * the progress edge.
 */
export function BusyButton({
  ref,
  busy,
  running = false,
  onClick,
  className,
  children,
}: {
  ref?: RefObject<HTMLButtonElement | null>;
  busy: boolean;
  running?: boolean;
  onClick: () => void;
  className: string;
  children: ReactNode;
}) {
  return (
    <button
      ref={ref}
      type="button"
      aria-disabled={busy || undefined}
      aria-busy={running || undefined}
      onClick={busy ? undefined : onClick}
      className={`${className} aria-disabled:cursor-default aria-disabled:opacity-40`}
    >
      {running && <span aria-hidden="true" className="progress-edge" />}
      {children}
    </button>
  );
}
