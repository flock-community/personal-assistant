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
import { Plate } from "./Plate";
import type { ThemeFamily as Family } from "./theme";

const BUTTON =
  "cursor-pointer rounded-md border border-line bg-page px-3 py-2 text-ink enabled:hover:bg-crust disabled:cursor-default disabled:opacity-50";

/**
 * The question the app asks before a Connector call leaves the machine (ADR 0020). A control the model cannot trigger,
 * so it is not a speech card: it spans the column, has a heavy ink border and its own label, and nothing the model
 * wrote appears in it except the arguments, which are shown in full as code.
 */
export function ApprovalCard({
  family,
  card,
  onAnswer,
}: {
  family: Family;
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
      className={`w-full rounded-sm bg-page p-4 text-ink ${outcome ? "border border-line" : "border-[3px] border-ink"}`}
    >
      <header className="mb-3 flex flex-wrap items-center gap-2">
        {family === "mykonos" ? (
          <Plate size="chip">{title}</Plate>
        ) : (
          <span className="text-sm font-bold uppercase">{title}</span>
        )}
        <span className="text-sm text-muted">{toolKindLabel(request.kind)}</span>
      </header>
      <p className="m-0 mb-1 text-[1.0625rem] leading-[1.45] break-words">
        Connector <strong>{request.connector}</strong>, tool <strong>{request.tool}</strong>.
      </p>
      <p className="m-0 mb-3 text-sm text-muted">{toolKindExplanation(request.kind)}</p>
      {/* The slot for the injection warning (ADR 0021): not wired yet. */}
      <div data-injection-warning-slot />
      <p className="m-0 mb-1 text-sm font-semibold">Exactly what is sent:</p>
      <pre
        tabIndex={0}
        aria-label="Arguments sent"
        className="m-0 mb-3 rounded-sm border border-line bg-crust p-3 font-mono text-sm leading-snug break-words whitespace-pre-wrap text-ink"
      >
        {formatArguments(request.arguments)}
      </pre>

      {outcome ? (
        <p role="status" className="m-0 font-semibold break-words">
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
          <label htmlFor={reasonId} className="text-sm">
            Reason (optional). It goes to the assistant with the refusal.
          </label>
          <textarea
            id={reasonId}
            rows={2}
            value={reason}
            onChange={(event) => setReason(event.target.value)}
            className="w-full rounded-sm border border-line bg-page p-2 text-ink"
          />
          <div className="flex flex-wrap gap-2">
            <button type="submit" disabled={sending} className={BUTTON}>
              Send denial
            </button>
            <button type="button" disabled={sending} onClick={() => setDenying(false)} className={BUTTON}>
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
              className={BUTTON}
            >
              {CHOICE_LABEL[choice]}
            </button>
          ))}
        </div>
      )}
      {error && (
        <p role="alert" className="m-0 mt-2 text-sm break-words">
          {error}
        </p>
      )}
    </section>
  );
}
