import { useEffect, useRef, useState, type RefObject } from "react";
import { BackendRejected, type ApprovalChoice, type MailActOutcome } from "../capture/port";
import { CHOICE_LABEL, formatArguments, toolKindExplanation, toolKindLabel } from "./approvals";
import { inGmail } from "./mail";

/** `spam` and `unspam` are Report spam and Not spam (ADR 0078). */
export type MailAct = "archive" | "unarchive" | "spam" | "unspam";

const TOOL_ACT: Record<string, MailAct> = {
  archive_message: "archive",
  unarchive_message: "unarchive",
  report_spam: "spam",
  unreport_spam: "unspam",
};

export type MailActState =
  | { kind: "idle" }
  /** A request is out. `outcome` is the Approval being answered, kept on screen while the answer is sent. */
  | { kind: "busy"; outcome?: MailActOutcome }
  | { kind: "asking"; outcome: MailActOutcome }
  | { kind: "done"; text: string }
  /** `noRetry`: asking again gives the same answer, so Retry is not offered. */
  | { kind: "failed"; text: string; noRetry?: boolean };

const CHOICE_CLASS: Partial<Record<ApprovalChoice, string>> = {
  ONCE: "hud-button hud-button-warn-solid",
  ALWAYS: "hud-button hud-button-warn",
  DENY: "hud-button hud-button-danger",
};

const WITHHELD: Record<NonNullable<MailActOutcome["alwaysWithheld"]>, string> = {
  FLAGGED: "Always allow is not offered: the check flagged this mail or its sender.",
  UNCHECKED: "Always allow is not offered: this mail was not checked yet.",
  NEVER: "Always allow is not offered for this act.",
};

const DENIED_TEXT = "Denied. Nothing was changed.";

/** The one mail account with All Mail, and with a rule for mail in Spam that is known. */
export const GMAIL = "gmail";

const DONE: Record<MailAct, string> = {
  archive: "Archived. The mail is still in All Mail.",
  unarchive: "Back in the inbox.",
  spam: "Reported as spam. Gmail deletes mail in Spam after 30 days.",
  unspam: "Back in the inbox.",
};

const DONE_ELSEWHERE: Record<MailAct, string> = {
  ...DONE,
  archive: "Archived. The mail is no longer in the inbox.",
  spam: "Moved to Spam. The mail service can delete it there after some days.",
};

/** Why an act did not go through. A failed call after its Disclosure may still have changed the mail. */
export function actFailure(error: unknown, mailId?: string): string {
  const where = inGmail(mailId) ? "in Gmail" : "in your mail program";
  if (!(error instanceof BackendRejected)) return `Backend unreachable. Check the mail ${where} before you try again.`;
  switch (error.code) {
    case "mail-act-failed":
      return `The change may have been made. Check the mail ${where} before you try again.`;
    case "mail-act-refused":
      return inGmail(mailId)
        ? "Gmail refused the change, for example because the mail is in Trash, Spam or Drafts. Nothing was changed."
        : "The mail server refused the change, for example because it has no folder for it or cannot move mail. Nothing was changed.";
    case "mail-sign-in-refused":
      return "The mail server refused the password of this account. Nothing was changed. Enter the new one on the Features page, under Other mail accounts.";
    case "mail-not-in-spam":
      return "Nothing was changed: the mail is not in Spam.";
    case "approval-choice-not-offered":
      return "That choice is not offered for this mail. Nothing was changed.";
    default:
      return `${inGmail(mailId) ? "Gmail" : "The mail account"} did not answer. Nothing was changed.`;
  }
}

export interface MailActIo {
  onAct: (act: MailAct, choice?: ApprovalChoice) => Promise<MailActOutcome>;
  /** The state as last set, read synchronously, so a second click before a render is refused too. */
  state: () => MailActState;
  setState: (state: MailActState) => void;
  /** Where the focus goes once the new state is on screen. */
  focus: (target: "approval" | "panel") => void;
  /** The mailbox changed. */
  onDone: (act: MailAct) => void;
  /** Tells the mail account of the mail; Gmail when absent. */
  mailId?: string;
}

/**
 * The steps of the acts, apart from React. A new act starts only while no request is out and no Approval is open. The
 * focus goes to the Approval when one is needed, and to the panel otherwise, as the pressed button may be gone.
 */
export function mailActController(io: MailActIo) {
  let last: { act: MailAct; choice?: ApprovalChoice } = { act: "archive" };

  async function send(act: MailAct, choice?: ApprovalChoice, answering?: MailActOutcome) {
    last = { act, choice };
    io.setState({ kind: "busy", outcome: answering });
    try {
      const outcome = await io.onAct(act, choice);
      if (outcome.status === "APPROVAL_NEEDED") {
        io.setState({ kind: "asking", outcome });
        io.focus("approval");
        return;
      }
      if (outcome.status === "DENIED") io.setState({ kind: "done", text: DENIED_TEXT });
      else {
        io.onDone(act);
        io.setState({ kind: "done", text: inGmail(io.mailId) ? DONE[act] : DONE_ELSEWHERE[act] });
      }
    } catch (error) {
      // The backend refused the choice: Retry asks again, and the backend offers what it offers now.
      if (error instanceof BackendRejected && error.code === "approval-choice-not-offered") last = { act };
      const refused =
        error instanceof BackendRejected && (error.code === "mail-act-refused" || error.code === "mail-not-in-spam");
      io.setState({ kind: "failed", text: actFailure(error, io.mailId), noRetry: refused || undefined });
    }
    io.focus("panel");
  }

  const free = () => !["busy", "asking"].includes(io.state().kind);
  return {
    start: async (act: MailAct) => {
      if (free()) await send(act);
    },
    answer: async (choice: ApprovalChoice) => {
      const state = io.state();
      if (state.kind === "asking") await send(TOOL_ACT[state.outcome.tool] ?? "unarchive", choice, state.outcome);
    },
    retry: async () => {
      const state = io.state();
      if (state.kind === "failed" && !state.noRetry) await send(last.act, last.choice);
    },
  };
}

/** What the panel shows and the handlers of its buttons. */
export interface MailActsView {
  inInbox: boolean;
  /** Out of the inbox and in none of Trash, Spam and Drafts: Move to inbox applies. */
  archived: boolean;
  archivedHere: boolean;
  /** The mail has the SPAM label: Not spam applies. */
  inSpam: boolean;
  /** The mail was reported as spam from here, or its row in the report is closed as spam: Undo applies. */
  spamHere: boolean;
  state: MailActState;
  panelRef?: RefObject<HTMLDivElement | null>;
  approvalRef?: RefObject<HTMLElement | null>;
  archive: () => void;
  unarchive: () => void;
  spam: () => void;
  unspam: () => void;
  answer: (choice: ApprovalChoice) => void;
  retry: () => void;
}

/**
 * Archive, Undo and Move to inbox on the open mail (ADR 0066), and Report spam and Not spam (ADR 0078). Each is a button
 * act: the first request has no choice, and the backend answers DONE under an always the user gave the button, or asks.
 * Report spam and Not spam always ask. `onChanged` runs once the mailbox changed. `inSpam` is true for a mail in Spam, and
 * `reported` for one whose row in the report is closed as spam.
 */
export function useMailActs(
  mailId: string,
  inInbox: boolean,
  archived: boolean,
  onAct: (id: string, act: MailAct, choice?: ApprovalChoice) => Promise<MailActOutcome>,
  onChanged: (act: MailAct) => void,
  inSpam = false,
  reported = false,
): MailActsView {
  const [inbox, setInbox] = useState(inInbox);
  const [spamNow, setSpamNow] = useState(inSpam);
  useEffect(() => setSpamNow(inSpam), [inSpam]);
  const [spamHere, setSpamHere] = useState(reported);
  // The mail was archived or moved back somewhere else too, e.g. in the reading pane: follow what the caller knows.
  useEffect(() => setInbox(inInbox), [inInbox]);
  const [archivedHere, setArchivedHere] = useState(false);
  const [state, setState] = useState<MailActState>({ kind: "idle" });
  const stateRef = useRef(state);
  const panelRef = useRef<HTMLDivElement>(null);
  const approvalRef = useRef<HTMLElement>(null);
  const focusTarget = useRef<"approval" | "panel" | undefined>(undefined);
  const latest = useRef({ onAct, onChanged });
  latest.current = { onAct, onChanged };
  const [controller] = useState(() =>
    mailActController({
      onAct: (act, choice) => latest.current.onAct(mailId, act, choice),
      state: () => stateRef.current,
      setState: (next) => {
        stateRef.current = next;
        setState(next);
      },
      focus: (target) => {
        focusTarget.current = target;
      },
      onDone: (act) => {
        setInbox(act === "unarchive" || act === "unspam");
        setArchivedHere(act === "archive");
        if (act === "spam" || act === "unspam") setSpamNow(act === "spam");
        setSpamHere(act === "spam");
        latest.current.onChanged(act);
      },
      mailId,
    }),
  );

  useEffect(() => {
    const target = focusTarget.current;
    focusTarget.current = undefined;
    (target === "approval" ? approvalRef : target === "panel" ? panelRef : undefined)?.current?.focus();
  }, [state]);

  return {
    inInbox: inbox,
    archived,
    archivedHere,
    inSpam: spamNow,
    spamHere,
    state,
    panelRef,
    approvalRef,
    archive: () => void controller.start("archive"),
    unarchive: () => void controller.start("unarchive"),
    spam: () => void controller.start("spam"),
    unspam: () => void controller.start("unspam"),
    answer: (choice) => void controller.answer(choice),
    retry: () => void controller.retry(),
  };
}

/**
 * The buttons of the acts, the Approval in place, and the result, announced. `onNext` is absent when no mail follows.
 * `reportSpam` shows Report spam on a mail in the inbox: the report asks for it, the reading pane only for an account the
 * report does not cover.
 */
export function MailActsPanel({
  acts,
  onNext,
  hideArchive,
  reportSpam,
  unsubscribe,
  unsubscribeHost,
  describedBy,
  hideUndo,
  quiet,
  className = "",
}: {
  acts: MailActsView;
  onNext?: () => void;
  /** Another control shows Archive already (a Run row's checkbox, the open mail's assist row) or the row is kept or skipped: the button would show Archive twice or not belong. */
  hideArchive?: boolean;
  reportSpam?: boolean;
  /** An https link from the mail's own header: opened as an ordinary link in a new window. The assistant never requests it. */
  unsubscribe?: string;
  /** The host the link opens, shown in its text: the user's check of where a link from a stranger goes. */
  unsubscribeHost?: string;
  /** Another control undoes the act (a Run row's Undo all): no Undo or Move to inbox here. */
  hideUndo?: boolean;
  /** The id of the text that says which mail the buttons act on, for a list of cards. */
  describedBy?: string;
  /** Another control announces the result of an act (the Run view's toast and status): it is not shown or announced here. */
  quiet?: boolean;
  className?: string;
}) {
  const { inInbox, archived, archivedHere, inSpam, spamHere, state } = acts;
  const busy = state.kind === "busy" || state.kind === "asking";
  const hush = quiet && state.kind === "done" && state.text !== DENIED_TEXT; // a denial is said here, nothing else says it
  const button = (label: string, onClick: () => void, extra = "") => (
    <button
      type="button"
      aria-disabled={busy || undefined}
      aria-describedby={describedBy}
      onClick={busy ? undefined : onClick}
      className={`hud-button aria-disabled:cursor-default aria-disabled:opacity-40 ${extra}`}
    >
      {label}
    </button>
  );
  const approval = state.kind === "asking" || state.kind === "busy" ? state.outcome : undefined;
  return (
    <div ref={acts.panelRef} tabIndex={-1} role="group" aria-label="Mail actions" className={`flex flex-col gap-3 ${className}`}>
      <div className="flex flex-wrap gap-2">
        {inInbox && !hideArchive && button("Archive", acts.archive)}
        {inInbox && reportSpam && button("Report spam", acts.spam)}
        {unsubscribe && (
          <a href={unsubscribe} target="_blank" rel="noopener noreferrer" aria-describedby={describedBy} className="hud-button">
            Unsubscribe{unsubscribeHost && ` · ${unsubscribeHost}`}
          </a>
        )}
        {inSpam && button(spamHere ? "Undo" : "Not spam", acts.unspam)}
        {!hideUndo && !inInbox && !inSpam && archivedHere && button("Undo", acts.unarchive)}
        {!hideUndo && !inInbox && !inSpam && !archivedHere && archived && button("Move to inbox", acts.unarchive)}
        {(archivedHere || spamHere) && onNext && button("Next mail", onNext)}
      </div>
      {approval && (
        <ActApproval ref={acts.approvalRef} outcome={approval} sending={state.kind === "busy"} onAnswer={acts.answer} />
      )}
      {/* Out of the flow while empty, but kept in the tree, so the first announcement is read out. */}
      {/* The Run view says the result itself (toast, status): this line is then neither announced nor shown. */}
      <p
        role={hush ? undefined : "status"}
        hidden={hush}
        className="m-0 text-sm text-muted empty:absolute"
      >
        {state.kind === "busy" ? "Sending…" : state.kind === "done" ? state.text : ""}
      </p>
      {state.kind === "failed" && (
        <div className="flex flex-wrap items-center gap-3">
          <p role="alert" className="m-0 text-sm text-danger">
            {state.text}
          </p>
          {!state.noRetry && (
            <button type="button" onClick={acts.retry} className="hud-button">
              Retry
            </button>
          )}
        </div>
      )}
    </div>
  );
}

/** The question before the mailbox changes, as the chat's Approval card asks it: what is sent, in full. */
export function ActApproval({
  ref,
  outcome,
  sending,
  onAnswer,
}: {
  ref?: RefObject<HTMLElement | null>;
  outcome: MailActOutcome;
  sending: boolean;
  onAnswer: (choice: ApprovalChoice) => void;
}) {
  return (
    <section ref={ref} tabIndex={-1} aria-label="Approval request" className="approval hud-frame w-full text-ink">
      <div aria-hidden="true" className="hazard" />
      <header className="mb-3 flex flex-wrap items-center gap-x-3 gap-y-1">
        <span aria-hidden="true" className="approval-glyph" />
        <span className="text-base font-semibold text-warn">Approval needed</span>
        <span className="hud-chip hud-chip-warn">{toolKindLabel("OUTWARD_ACT")}</span>
      </header>
      <p className="m-0 mb-1 break-words">
        Connector <strong>{outcome.connector}</strong>, tool <strong>{outcome.tool}</strong>.
      </p>
      <p className="m-0 mb-3 text-sm text-muted">{toolKindExplanation({ connector: outcome.connector, kind: "OUTWARD_ACT" })}</p>
      <p className="hud-label m-0 mb-1 text-warn">Exactly what is sent</p>
      <pre tabIndex={0} aria-label="Arguments sent" className="code-block code-block-warn code-wrap mb-3">
        {formatArguments(outcome.arguments)}
      </pre>
      {outcome.tool === "report_spam" && (
        <p className="m-0 mb-3 text-sm text-warn">
          {outcome.connector === GMAIL
            ? "Gmail deletes mail in Spam after 30 days. Not spam moves the mail back before then."
            : "Your mail server may delete mail there after a while. Not spam moves the mail back before then."}
        </p>
      )}
      {outcome.alwaysWithheld && <p className="m-0 mb-3 text-sm text-muted">{WITHHELD[outcome.alwaysWithheld]}</p>}
      <div className="flex flex-wrap gap-2">
        {outcome.offered.map((choice) => (
          <button key={choice} type="button" disabled={sending} onClick={() => onAnswer(choice)} className={CHOICE_CLASS[choice] ?? "hud-button"}>
            {CHOICE_LABEL[choice]}
          </button>
        ))}
      </div>
    </section>
  );
}
