import { useEffect, useId, useRef, useState, type ReactNode, type RefObject } from "react";
import { BackendRejected, type HarnessValues, type MailAssist, type MailDraft, type MailVerdict } from "../capture/port";
import { Icon } from "./Icon";
import { assistFailure, dayDate, draftsFullText, onOpen, senderCheck, warningHeadings, type AssistPart } from "./mail";

export interface MailAssistActions {
  onSettings: () => Promise<HarnessValues>;
  onAssist: (id: string) => Promise<MailAssist>;
  onSummarize: (id: string) => Promise<string>;
  onCheck: (id: string) => Promise<MailVerdict>;
  onRevise: (id: string, current?: string, instruction?: string) => Promise<string>;
  onSave: (id: string, body: string) => Promise<MailDraft>;
  onDiscard: (id: string) => Promise<void>;
  /** Opens a new Session with the mail attached, and shows it in the chat (ADR 0044). */
  onDiscuss: (id: string) => Promise<void>;
}

/** A failed call in words, with a way to ask again unless asking again gives the same answer. */
export interface Failure {
  text: string;
  retry?: () => void;
}

export type DraftWork = "revise" | "save" | "discard";

/**
 * What the local model writes about the open mail (ADR 0038), around its body: the warning and the summary above,
 * the draft reply below. Keyed by the mail: a revision not accepted is lost when the user leaves the mail.
 */
export function MailAssistPane({
  mailId,
  actions,
  settings,
  children,
}: {
  mailId: string;
  actions: MailAssistActions;
  /** The Harness Settings, read once by the Mail tab; empty when they could not be read. */
  settings: Promise<HarnessValues>;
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
  const live = useRef(true);
  const reads = useRef(0);
  const verdictRef = useRef<HTMLDivElement>(null);
  const summaryRef = useRef<HTMLDivElement>(null);
  const buttonRef = useRef<HTMLButtonElement>(null);
  const editorRef = useRef<HTMLTextAreaElement>(null);

  function read() {
    const request = ++reads.current;
    setReadFailed(false);
    Promise.all([actions.onAssist(mailId), settings]).then(
      ([stored, values]) => {
        if (!live.current || request !== reads.current) return;
        setAssist(stored);
        setText(stored.draft?.body ?? "");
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

  const running = pending.length > 0;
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
        <div className="flex flex-wrap gap-2">
          {button && (
            <BusyButton ref={buttonRef} busy={running} running={running} onClick={() => void summariseAndCheck()} className="hud-button">
              Summarise and check
            </BusyButton>
          )}
          <BusyButton busy={discussing} running={discussing} onClick={() => void discuss()} className="hud-button">
            Discuss in chat
          </BusyButton>
        </div>
        {discussFailure && <FailureLine failure={discussFailure} />}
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
              <h3 key={heading} className="m-0 font-display text-base font-bold tracking-[0.1em] text-danger uppercase">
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
    <section aria-label="Draft" className="flex flex-col gap-3 border-t border-line-soft pt-4">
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
      <p role="alert" className="m-0 text-sm text-danger">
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
function BusyButton({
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
