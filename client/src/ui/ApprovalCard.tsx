import { useId, useState } from "react";
import type { ApprovalChoice } from "../capture/port";
import {
  CHOICE_LABEL,
  formatArguments,
  offeredChoices,
  outcomeSentence,
  toolKindExplanation,
  toolKindLabel,
  type ApprovalCardState,
} from "./approvals";

const CHOICE_CLASS: Record<ApprovalChoice, string> = {
  ONCE: "hud-button hud-button-warn-solid",
  SESSION: "hud-button hud-button-warn",
  ALWAYS: "hud-button hud-button-warn",
  DENY: "hud-button hud-button-danger",
};

/** The change the backend computed for the prompt (ADR 0060): removed lines red, added lines green. Display only. */
function ChangeDiff({ diff }: { diff: string }) {
  return (
    <>
      <p className="hud-label m-0 mb-1 text-warn">What changes</p>
      <pre tabIndex={0} aria-label="What changes" className="code-block code-block-warn mb-3">
        {diff.split("\n").map((line, index) => (
          <span
            key={index}
            className={`block ${line.startsWith("+") ? "text-ok" : line.startsWith("-") || line.startsWith("And moves ") ? "text-danger" : "text-muted"}`}
          >
            {line}
          </span>
        ))}
      </pre>
    </>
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
        <span className="font-display text-lg font-bold tracking-[0.12em] text-warn uppercase">{title}</span>
        <span className="hud-chip hud-chip-warn">{toolKindLabel(request.kind)}</span>
      </header>
      <p className="m-0 mb-1 text-[1.0625rem] leading-[1.45] break-words">
        Connector <strong>{request.connector}</strong>, tool <strong>{request.tool}</strong>.
      </p>
      <p className="m-0 mb-3 text-sm text-muted">{toolKindExplanation(request.kind)}</p>
      {/* The slot for the injection warning (ADR 0021): not wired yet. */}
      <div data-injection-warning-slot />
      {request.diff && <ChangeDiff diff={request.diff} />}
      <p className="hud-label m-0 mb-1 text-warn">Exactly what is sent</p>
      <pre tabIndex={0} aria-label="Arguments sent" className="code-block code-block-warn mb-3">
        {formatArguments(request.arguments)}
      </pre>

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
