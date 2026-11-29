import { useId, useState } from "react";
import type { Disclosure, ModeCatalog, RecalledFact } from "../capture/port";
import { useAssistantName } from "./assistantName";
import { AttachmentList } from "./AttachmentList";
import { DisclosureDot, DisclosureList } from "./DisclosureList";
import { Markdown } from "./Markdown";
import { Reactor } from "./Reactor";
import { REACTOR_LABEL, type ReactorState } from "./reactorState";
import { closeOpenMarkdown } from "./partial-markdown";
import type { Draft } from "./streaming";
import { backendStatusText, type BackendStatus } from "./Header";
import type { LocalMessage } from "./messages";
import { BUILT_IN_CATALOG, modeInfo } from "./modes";

export function formatClock(date: Date | string): string {
  // Dutch and English readers both read 24-hour time unambiguously.
  return new Date(date).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", hourCycle: "h23" });
}

/**
 * The user's own words: right-aligned and terse, an entry in the log rather than a card. [showMode] names the Mode it
 * was sent in, where it differs from the Message before (ADR 0042).
 */
export function Utterance({
  message,
  showMode = false,
  catalog = BUILT_IN_CATALOG,
  interrupted = false,
}: {
  message: LocalMessage;
  showMode?: boolean;
  catalog?: ModeCatalog;
  /** The user stopped the reply to it (PER-192). */
  interrupted?: boolean;
}) {
  const mode = showMode && message.mode !== undefined ? modeInfo(catalog, message.mode) : undefined;
  const modeLabel = mode && (
    <span className="utterance-mode" data-message-mode={mode.id}>
      {" · "}
      <span aria-hidden="true">{mode.symbol} </span>
      {mode.name}
    </span>
  );
  const pending = message.status === "pending";
  return (
    <div className="utterance flex flex-col items-end gap-1" data-pending={pending || undefined}>
      {message.text && (
        <div className="utterance-body max-w-[85%] px-4 py-2.5 text-ink">
          <p className="m-0 text-[1.0625rem] leading-[1.45] break-words whitespace-pre-wrap" data-message-text>
            <span className="sr-only">You: </span>
            {message.text}
          </p>
        </div>
      )}
      {message.attachments && <AttachmentList attachments={message.attachments} />}
      {pending ? (
        <span className="flex items-center gap-2">
          <span className="hud-chip hud-chip-pending">Pending</span>
          {mode && <span className="font-mono text-[0.6875rem] tracking-[0.1em] text-muted uppercase">{modeLabel}</span>}
        </span>
      ) : (
        <span className="font-mono text-[0.6875rem] tracking-[0.1em] text-muted uppercase">
          Stored · {formatClock(message.authoredAt)}
          {modeLabel}
          {interrupted && <span data-interrupted> · Interrupted</span>}
        </span>
      )}
    </div>
  );
}

export function Reply({
  message,
  answered,
  streaming = false,
  disclosures = [],
}: {
  message: LocalMessage;
  answered: LocalMessage[];
  /** The model is still writing it: open markdown is closed as it renders, and a caret (app.css) marks where text arrives. */
  streaming?: boolean;
  /** What left the machine for this reply (ADR 0020). */
  disclosures?: Disclosure[];
}) {
  const name = useAssistantName();
  const re = answered.map((utterance) => formatClock(utterance.authoredAt)).join(", ");
  const facts = message.recalled ?? [];
  const [showRecalled, setShowRecalled] = useState(false);
  const recalledId = useId();
  const [showDisclosures, setShowDisclosures] = useState(true);
  const disclosuresId = useId();

  return (
    <article aria-label="Reply" className="reply hud-frame" data-streaming-reply={streaming || undefined}>
      <header className="reply-head flex flex-wrap items-center gap-x-3 gap-y-1">
        <span aria-hidden="true" className="reply-sigil" />
        <span aria-hidden="true" className="hud-label text-accent">
          {name}
        </span>
        <span className="hud-label tabular-nums">{formatClock(message.authoredAt)}</span>
        {re && <span className="hud-label">Re {re}</span>}
        {streaming && (
          <span aria-hidden="true" className="hud-label text-accent">
            Transmitting
          </span>
        )}
        <span className="ml-auto flex items-center gap-1">
          <RecalledDot count={facts.length} expanded={showRecalled} controls={recalledId} onToggle={() => setShowRecalled(!showRecalled)} />
          <DisclosureDot
            count={disclosures.length}
            expanded={showDisclosures}
            controls={disclosuresId}
            onToggle={() => setShowDisclosures(!showDisclosures)}
          />
        </span>
      </header>
      <div className="reply-text text-[1.0625rem] leading-[1.5] break-words text-ink" data-message-text data-streaming={streaming || undefined}>
        <span className="sr-only">Assistant: </span>
        <Markdown text={streaming ? closeOpenMarkdown(message.text) : message.text} />
      </div>
      {facts.length > 0 && <RecalledList id={recalledId} facts={facts} hidden={!showRecalled} />}
      {disclosures.length > 0 && <DisclosureList id={disclosuresId} disclosures={disclosures} hidden={!showDisclosures} />}
    </article>
  );
}

/**
 * The reply the model is still writing (docs/spec/streaming.md), drawn as the reply it becomes. It stays until the
 * stored reply is on screen.
 */
export function DraftReply({ draft }: { draft: Draft }) {
  const message: LocalMessage = {
    messageId: `draft-${draft.answers.join("-")}`,
    authoredAt: new Date().toISOString(),
    text: draft.text,
    role: "assistant",
    answers: draft.answers,
    status: "answered",
  };
  return (
    <div data-draft-reply>
      <Reply message={message} answered={[]} streaming={!draft.done} />
    </div>
  );
}

/** Opens the earlier Facts the reply was given. The reply itself does not name them; the user checks them here. */
function RecalledDot({
  count,
  expanded,
  controls,
  onToggle,
}: {
  count: number;
  expanded: boolean;
  controls: string;
  onToggle: () => void;
}) {
  if (count === 0) return null;
  return (
    <button
      type="button"
      aria-expanded={expanded}
      aria-controls={controls}
      aria-label={`Used ${count} earlier ${count === 1 ? "fact" : "facts"}`}
      onClick={onToggle}
      className="hud-dot"
    >
      <svg aria-hidden="true" viewBox="0 0 16 16" className="h-4 w-4">
        <circle cx="8" cy="8" r="6.5" fill="none" stroke="currentColor" strokeWidth="1.2" />
        <circle cx="8" cy="4.75" r="1" fill="currentColor" />
        <path d="M8 7v4.75" stroke="currentColor" strokeWidth="1.4" strokeLinecap="square" />
      </svg>
      <span aria-hidden="true" className="tabular-nums">
        {count}
      </span>
    </button>
  );
}

export function RecalledList({ id, facts, hidden, label = "Earlier facts used" }: { id?: string; facts: RecalledFact[]; hidden?: boolean; label?: string }) {
  return (
    <ul id={id} hidden={hidden} aria-label={label} className="feed m-0 list-none p-0">
      {facts.map((fact) => (
        <li key={`${fact.validFrom}${fact.statement}`}>
          <span className="tabular-nums">{fact.validFrom.slice(0, 10)}</span> · {fact.statement}
        </li>
      ))}
    </ul>
  );
}

/** The boot readout under the large reactor: what the client knows before the first Message. */
export function ColdOpen({
  reactor,
  backend,
  pendingCount,
}: {
  reactor: ReactorState;
  backend: BackendStatus;
  pendingCount: number;
}) {
  const name = useAssistantName();
  const link = backendStatusText(backend);
  return (
    <div className="cold-open mt-auto flex flex-col items-center gap-3 px-4 pt-2 pb-4 sm:gap-4 sm:pt-6">
      <div className="relative">
        <Reactor state={reactor} label={`${name}'s core: ${REACTOR_LABEL[reactor].toLowerCase()}`} className="cold-reactor" />
        <span aria-hidden="true" className="reactor-caption hud-label">
          {REACTOR_LABEL[reactor]}
        </span>
      </div>
      <p className="m-0 max-w-[32ch] text-center font-display text-lg leading-snug font-medium tracking-[0.04em] text-balance text-ink sm:text-xl">
        Say the thing. It waits here until the laptop wakes.
      </p>
      <dl aria-label="Systems" className="readout readout-inline m-0 hidden sm:flex">
        <div>
          <dt>Backend</dt>
          <dd className={backend.kind === "unreachable" ? "text-danger" : ""}>{link}</dd>
        </div>
        <div>
          <dt>Queue</dt>
          <dd className={pendingCount > 0 ? "text-pending" : ""}>{pendingCount}</dd>
        </div>
      </dl>
    </div>
  );
}

/**
 * Stays mounted so screen readers announce the text once when it appears.
 * The indicator renders in the position the reply takes. Empty, it is absolute
 * so the transcript's flex gap skips it. Only the hidden sentence is announced:
 * the visible readout changes as the turn moves on, and would be read again each time.
 */
export function ReplyIndicator({ active, streaming }: { active: boolean; streaming: boolean }) {
  return (
    <div role="status" className="flex items-center empty:absolute">
      {active && (
        <>
          <span className="sr-only">Assistant is replying</span>
          <p aria-hidden="true" data-reply-indicator className="reply-indicator m-0">
            <span className="indicator-ring" />
            <span className="hud-label text-accent">{streaming ? "Transmitting" : "Processing"}</span>
            <span className="hud-label">{streaming ? "Reply in progress" : "Recall · compose"}</span>
            <span className="indicator-bars">
              <span />
              <span />
              <span />
              <span />
            </span>
          </p>
        </>
      )}
    </div>
  );
}
