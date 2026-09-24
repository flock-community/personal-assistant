import type { PersistenceState } from "../capture/buffer";
import type { RecalledFact } from "../capture/port";
import { CatGlyph, CatMedallion, ColdOpenScene } from "./Cat";
import { Plate } from "./Plate";
import { ReplyStage } from "./ReplyStage";
import type { Phase } from "./choreography";
import type { BackendStatus } from "./Header";
import type { LocalMessage } from "./messages";
import type { Posture } from "./posture";
import type { ThemeFamily as Family } from "./theme";

export function formatClock(date: Date | string): string {
  // Dutch and English readers both read 24-hour time unambiguously.
  return new Date(date).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", hourCycle: "h23" });
}

export function Utterance({ family, message }: { family: Family; message: LocalMessage }) {
  const pending = message.status === "pending";
  const text = (
    <p className="m-0 text-[1.0625rem] leading-[1.45] break-words whitespace-pre-wrap" data-message-text>
      <span className="sr-only">You: </span>
      {message.text}
    </p>
  );

  if (family === "terminal") {
    return (
      <div className="flex gap-2">
        <span aria-hidden="true" className={pending ? "text-pending" : "text-accent"}>
          {pending ? "◌" : "❯"}
        </span>
        <div className="min-w-0 flex-1 text-ink">{text}</div>
        {pending ? (
          <span className="flex-none text-sm text-pending">Pending</span>
        ) : (
          <span className="flex-none text-sm text-muted">Stored {formatClock(message.authoredAt)}</span>
        )}
      </div>
    );
  }

  return (
    <div className="flex flex-col items-end gap-1">
      <div
        className={`max-w-[85%] rounded-[1.25rem] px-4 py-3 ${
          pending ? "border-2 border-dashed border-accent bg-page text-ink" : "bg-user text-on-user"
        }`}
      >
        {text}
      </div>
      {pending ? (
        <Plate size="chip">Pending</Plate>
      ) : (
        <span className="text-[0.8125rem] text-muted">Stored · {formatClock(message.authoredAt)}</span>
      )}
    </div>
  );
}

export function Reply({
  family,
  message,
  answered,
  posture,
  departed = false,
}: {
  family: Family;
  message: LocalMessage;
  answered: LocalMessage[];
  posture: Posture;
  /** The cat has left this reply's medallion for the strip (Mykonos only). */
  departed?: boolean;
}) {
  const re = answered.map((utterance) => formatClock(utterance.authoredAt)).join(", ");
  const text = (
    <p className="m-0 text-[1.0625rem] leading-[1.45] break-words whitespace-pre-wrap" data-message-text>
      <span className="sr-only">Assistant: </span>
      {message.text}
    </p>
  );

  const recalled = <Recalled facts={message.recalled ?? []} />;

  if (family === "terminal") {
    return (
      <div className="flex gap-3 rounded-sm border border-line bg-panel p-3">
        <CatGlyph posture={posture} className="h-10 w-10 flex-none" />
        <div className="min-w-0 flex-1">
          <p className="m-0 mb-1 text-sm text-muted">
            <span className="text-accent">assistant</span> {posture.toLowerCase()} {formatClock(message.authoredAt)}
            {re && ` re ${re}`}
          </p>
          <div className="text-ink">{text}</div>
          {recalled}
        </div>
      </div>
    );
  }

  return (
    <div className="flex items-start gap-3">
      <CatMedallion posture={posture} empty={departed} />
      <div className="flex min-w-0 max-w-[85%] flex-col items-start gap-1">
        <div className="max-w-full rounded-[1.25rem] border-2 border-line bg-panel px-4 py-3 text-ink">{text}</div>
        {re && <p className="m-0 text-xs text-muted">Re {re}</p>}
        {recalled}
      </div>
    </div>
  );
}

/** The earlier Facts the reply was given, as dated records, so the user can see and correct what was used. */
function Recalled({ facts }: { facts: RecalledFact[] }) {
  if (facts.length === 0) return null;
  return (
    <details className="text-xs text-muted">
      <summary className="cursor-pointer">Used {facts.length} earlier {facts.length === 1 ? "fact" : "facts"}</summary>
      <ul className="m-0 mt-1 list-none space-y-0.5 p-0">
        {facts.map((fact) => (
          <li key={`${fact.validFrom}${fact.statement}`}>
            <span className="tabular-nums">{fact.validFrom.slice(0, 10)}</span> · {fact.statement}
          </li>
        ))}
      </ul>
    </details>
  );
}

export function ColdOpen({
  family,
  posture,
  backend,
  persistence,
  pendingCount,
}: {
  family: Family;
  posture: Posture;
  backend: BackendStatus;
  persistence: PersistenceState;
  pendingCount: number;
}) {
  if (family === "terminal") {
    const backendLine =
      backend.kind === "unreachable" ? "unreachable" : backend.kind === "reachable" ? `reachable ${backend.at}` : "not contacted yet";
    return (
      <div className="flex flex-col gap-1 p-4 text-ink">
        <div className="mb-3 flex items-end gap-3">
          <CatGlyph posture={posture} className="h-20 w-20" />
          <span className="text-sm text-muted">{posture.toLowerCase()}</span>
        </div>
        <p className="m-0">
          <span className="text-muted">storage </span>
          {persistence === "granted" ? "persisted" : "not persisted"}
        </p>
        <p className="m-0">
          <span className="text-muted">backend </span>
          {backendLine}
        </p>
        <p className="m-0">
          <span className="text-muted">pending </span>
          <span className={pendingCount > 0 ? "text-pending" : ""}>{pendingCount}</span>
        </p>
        <p className="m-0 mt-3">
          <span className="text-accent">❯</span> say the thing
          <span aria-hidden="true" className="cursor-blink ml-1 inline-block h-[1.1em] w-[0.6em] translate-y-[0.2em] bg-ink" />
        </p>
      </div>
    );
  }

  return (
    <div className="flex h-full flex-col items-center justify-center">
      {/* The posture names itself on the plate standing on the wall: the
          cat's geometry is never the only signal for its state. */}
      <ColdOpenScene posture={posture} />
      <p className="mt-7 px-6 text-center text-[1.0625rem] leading-snug text-balance text-ink">
        Say the thing. It waits here until the laptop wakes.
      </p>
    </div>
  );
}

/**
 * Stays mounted so screen readers announce the text once when it appears.
 * The indicator renders in the position the reply takes. Empty, it is absolute
 * so the transcript's flex gap skips it.
 *
 * Mykonos shows the reply choreography (ReplyStage) and keys on its phase
 * rather than on `active`: the reply is held until the cat is home, so the
 * assistant is still "replying" for the length of the return trip. The text
 * never changes between phases, so the live region announces once.
 */
export function ReplyIndicator({ family, active, phase }: { family: Family; active: boolean; phase: Phase }) {
  const shown = family === "terminal" ? active : phase !== "home";
  return (
    <div role="status" className="flex items-center empty:absolute">
      {shown && (
        <>
          <span className="sr-only">Assistant is replying</span>
          {family === "terminal" ? (
            <p aria-hidden="true" className="m-0 text-sm text-muted">
              <span className="text-accent">assistant</span> replying
              <span className="cursor-blink ml-1 inline-block h-[1.1em] w-[0.6em] translate-y-[0.2em] bg-muted" />
            </p>
          ) : (
            phase !== "home" && <ReplyStage phase={phase} />
          )}
        </>
      )}
    </div>
  );
}
