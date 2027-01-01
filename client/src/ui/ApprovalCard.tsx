import { useId, useState } from "react";
import type { ApprovalChoice, ApprovalId } from "../capture/port";
import {
  CHOICE_LABEL,
  formatArguments,
  offeredChoices,
  outcomeSentence,
  toolKindExplanation,
  toolKindLabel,
  unanswered,
  type ApprovalCardState,
} from "./approvals";
import { AGENTS, handOver } from "./delegations";

const CHOICE_CLASS: Record<ApprovalChoice, string> = {
  ONCE: "hud-button hud-button-warn-solid",
  SESSION: "hud-button hud-button-warn",
  ALWAYS: "hud-button hud-button-quiet", // The widest allow, so the least prominent one.
  DENY: "hud-button hud-button-danger",
};

function DiffLines({ diff }: { diff: string }) {
  return diff.split("\n").map((line, index) => (
    <span
      key={index}
      className={`block ${line.startsWith("+") ? "text-ok" : line.startsWith("-") || line.startsWith("And moves ") ? "text-danger" : "text-muted"}`}
    >
      {line}
    </span>
  ));
}

/** The change the backend computed for the prompt (ADR 0064): removed lines red, added lines green. Display only. */
function ChangeDiff({ diff }: { diff: string }) {
  return (
    <>
      <p className="hud-label m-0 mb-1 text-warn">What changes</p>
      <pre tabIndex={0} aria-label="What changes" className="code-block code-block-warn mb-3">
        <DiffLines diff={diff} />
      </pre>
    </>
  );
}

/** Work for an agent (ADR 0103): its Brief as the agent reads it, which is what the user approves. */
function AgentBrief({ work }: { work: NonNullable<ReturnType<typeof handOver>> }) {
  return (
    <>
      <p className="m-0 mb-3 text-sm break-words">
        Agent <strong>{work.agent}</strong>, folder <strong>{work.folder}</strong>
      </p>
      <p className="hud-label m-0 mb-1 text-warn">The brief it gets</p>
      <pre tabIndex={0} aria-label="The brief it gets" className="code-block code-block-warn mb-3 whitespace-pre-wrap">
        {work.brief}
      </pre>
    </>
  );
}

/** With a diff to read, the exact arguments are one click away rather than a second block of code. */
function ArgumentsDetails({ args, className = "" }: { args: Parameters<typeof formatArguments>[0]; className?: string }) {
  return (
    <details className={`approval-arguments ${className}`}>
      <summary className="hud-label text-warn">Exactly what is sent</summary>
      <pre tabIndex={0} aria-label="Arguments sent" className="code-block code-block-warn mt-1 mb-0">
        {formatArguments(args)}
      </pre>
    </details>
  );
}

/**
 * The question the app asks before a Connector call leaves the machine (ADR 0020). A control the model cannot trigger,
 * so it is not a speech card: an amber alert that spans the column and dims the transcript behind it while it waits,
 * and nothing the model wrote appears in it except the arguments, which are shown in full as code. It does not block
 * the composer: a new Message is how the user goes on without answering.
 */
export function ApprovalCard({
  card,
  onAnswer,
}: {
  card: ApprovalCardState;
  onAnswer: (choice: ApprovalChoice, reason?: string) => Promise<void>;
}) {
  const { request, outcome, error } = card;
  const [denying, setDenying] = useState(false);
  const [reason, setReason] = useState("");
  const [sending, setSending] = useState(false);
  const reasonId = useId();
  const work = request.connector === AGENTS ? handOver(request.arguments) : undefined;
  const title = outcome ? "Approval answered" : "Approval needed";

  async function answer(choice: ApprovalChoice, withReason?: string) {
    setSending(true);
    try {
      await onAnswer(choice, withReason);
    } finally {
      setSending(false);
    }
  }

  return (
    <section
      aria-label="Approval request"
      data-approval-card
      data-waiting={outcome ? undefined : true}
      className="approval hud-frame w-full text-ink"
    >
      <div aria-hidden="true" className="hazard" />
      <header className="mb-3 flex flex-wrap items-center gap-x-3 gap-y-1">
        <span aria-hidden="true" className="approval-glyph" />
        <span className="text-base font-semibold text-warn">{title}</span>
        <span className="hud-chip hud-chip-warn">{toolKindLabel(request.kind)}</span>
      </header>
      <p className="m-0 mb-1 text-[1.0625rem] leading-[1.45] break-words">
        Connector <strong>{request.connector}</strong>, tool <strong>{request.tool}</strong>.
      </p>
      <p className="m-0 mb-3 text-sm text-muted">{toolKindExplanation(request)}</p>
      {/* The slot for the injection warning (ADR 0021): not wired yet. */}
      <div data-injection-warning-slot />
      {request.diff && <ChangeDiff diff={request.diff} />}
      {work && <AgentBrief work={work} />}
      {request.diff || work ? (
        <ArgumentsDetails args={request.arguments} className="mb-3" />
      ) : (
        <>
          <p className="hud-label m-0 mb-1 text-warn">Exactly what is sent</p>
          <pre tabIndex={0} aria-label="Arguments sent" className="code-block code-block-warn mb-3">
            {formatArguments(request.arguments)}
          </pre>
        </>
      )}

      {outcome ? (
        <p role="status" className="approval-outcome m-0 font-mono text-sm break-words text-ink">
          {outcomeSentence(outcome)}
        </p>
      ) : denying ? (
        <form
          className="flex flex-col gap-2"
          onSubmit={(event) => {
            event.preventDefault();
            void answer("DENY", reason.trim() === "" ? undefined : reason.trim());
          }}
        >
          <label htmlFor={reasonId} className="text-sm text-muted">
            Reason (optional). It goes to the assistant with the refusal.
          </label>
          <textarea
            id={reasonId}
            rows={2}
            value={reason}
            onChange={(event) => setReason(event.target.value)}
            className="hud-input w-full"
          />
          <div className="flex flex-wrap gap-2">
            <button type="submit" disabled={sending} className="hud-button hud-button-danger">
              Send denial
            </button>
            <button type="button" disabled={sending} onClick={() => setDenying(false)} className="hud-button">
              Back
            </button>
          </div>
        </form>
      ) : (
        <div className="flex flex-wrap gap-2">
          {offeredChoices(request).map((choice) => (
            <button
              key={choice}
              type="button"
              disabled={sending}
              onClick={() => (choice === "DENY" ? setDenying(true) : void answer(choice))}
              className={CHOICE_CLASS[choice]}
            >
              {CHOICE_LABEL[choice]}
            </button>
          ))}
        </div>
      )}
      {error && (
        <p role="alert" className="m-0 mt-2 text-sm break-words text-danger">
          {error}
        </p>
      )}
    </section>
  );
}

/**
 * The task writes the model asked for in one turn (ADR 0070), on one card: each change with its exact arguments and its
 * own Deny, and one answer for all that still wait. The turn goes on once each is answered.
 */
export function ApprovalGroupCard({
  cards,
  onAnswer,
}: {
  cards: ApprovalCardState[];
  onAnswer: (id: ApprovalId, choice: ApprovalChoice, reason?: string) => Promise<void>;
}) {
  const [denying, setDenying] = useState(false);
  const [reason, setReason] = useState("");
  const [sending, setSending] = useState(false);
  const reasonId = useId();
  const waiting = unanswered(cards);
  const first = cards[0]!.request;
  const errors = cards.flatMap((card) => (card.error ? [card.error] : []));

  async function answer(targets: ApprovalCardState[], choice: ApprovalChoice, withReason?: string) {
    setSending(true);
    try {
      for (const card of targets) await onAnswer(card.request.approvalId, choice, withReason);
    } finally {
      setSending(false);
    }
  }

  return (
    <section
      aria-label="Approval request"
      data-approval-card
      data-waiting={waiting.length > 0 ? true : undefined}
      className="approval hud-frame w-full text-ink"
    >
      <div aria-hidden="true" className="hazard" />
      <header className="mb-3 flex flex-wrap items-center gap-x-3 gap-y-1">
        <span aria-hidden="true" className="approval-glyph" />
        <span className="text-base font-semibold text-warn">
          {waiting.length > 0 ? "Approval needed" : "Approval answered"}
        </span>
        <span className="hud-chip hud-chip-warn">{cards.length} changes</span>
      </header>
      <p className="m-0 mb-3 text-sm text-muted">{toolKindExplanation(first)}</p>
      <ol aria-label="Changes" className="m-0 mb-3 flex list-none flex-col gap-3 p-0">
        {cards.map((card) => (
          <li key={card.request.approvalId} aria-label={card.request.diff ?? card.request.tool} className="flex flex-col gap-1">
            <p className="m-0 text-sm break-words">
              Tool <strong>{card.request.tool}</strong>
            </p>
            {card.request.diff && (
              <pre tabIndex={0} aria-label="What changes" className="code-block code-block-warn m-0">
                <DiffLines diff={card.request.diff} />
              </pre>
            )}
            {card.request.diff ? (
              <ArgumentsDetails args={card.request.arguments} />
            ) : (
              <pre tabIndex={0} aria-label="Arguments sent" className="code-block code-block-warn m-0">
                {formatArguments(card.request.arguments)}
              </pre>
            )}
            {card.outcome ? (
              <p role="status" className="approval-outcome m-0 font-mono text-sm break-words text-ink">
                {outcomeSentence(card.outcome)}
              </p>
            ) : (
              !denying && (
                <div>
                  <button type="button" disabled={sending} onClick={() => void answer([card], "DENY")} className="hud-button hud-button-danger">
                    Deny this one
                  </button>
                </div>
              )
            )}
          </li>
        ))}
      </ol>
      {waiting.length > 0 &&
        (denying ? (
          <form
            className="flex flex-col gap-2"
            onSubmit={(event) => {
              event.preventDefault();
              void answer(waiting, "DENY", reason.trim() === "" ? undefined : reason.trim());
            }}
          >
            <label htmlFor={reasonId} className="text-sm text-muted">
              Reason (optional). It goes to the assistant with the refusal.
            </label>
            <textarea id={reasonId} rows={2} value={reason} onChange={(event) => setReason(event.target.value)} className="hud-input w-full" />
            <div className="flex flex-wrap gap-2">
              <button type="submit" disabled={sending} className="hud-button hud-button-danger">
                Send denial
              </button>
              <button type="button" disabled={sending} onClick={() => setDenying(false)} className="hud-button">
                Back
              </button>
            </div>
          </form>
        ) : (
          <div className="flex flex-wrap gap-2">
            <button type="button" disabled={sending} onClick={() => void answer(waiting, "ONCE")} className={CHOICE_CLASS.ONCE}>
              {waiting.length === cards.length ? `Allow all ${waiting.length}` : `Allow the other ${waiting.length}`}
            </button>
            <button type="button" disabled={sending} onClick={() => setDenying(true)} className={CHOICE_CLASS.DENY}>
              {waiting.length === cards.length ? "Deny all" : `Deny the other ${waiting.length}`}
            </button>
          </div>
        ))}
      {errors.map((error, index) => (
        <p key={index} role="alert" className="m-0 mt-2 text-sm break-words text-danger">
          {error}
        </p>
      ))}
    </section>
  );
}
