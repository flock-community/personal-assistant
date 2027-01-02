import { useEffect, useId, useState } from "react";
import type { Disclosure, ModeCatalog, RecalledFact } from "../capture/port";
import { useAnnounce } from "./announce";
import { useAssistantName } from "./assistantName";
import { AttachmentList } from "./AttachmentList";
import { DisclosureDot, DisclosureList } from "./DisclosureList";
import { Icon } from "./Icon";
import { InfoDot } from "./InfoDot";
import { Markdown } from "./Markdown";
import { Reactor } from "./Reactor";
import { REACTOR_LABEL, type ReactorState } from "./reactorState";
import { closeOpenMarkdown } from "./partial-markdown";
import type { Draft } from "./streaming";
import type { LocalMessage } from "./messages";
import { BUILT_IN_CATALOG, modeInfo } from "./modes";
import { keysLabel } from "./shortcuts";
import { paletteSeen } from "./CommandPalette";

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
  isNew = false,
}: {
  message: LocalMessage;
  /** Added after the Session opened: it plays its entrance (app.css). */
  isNew?: boolean;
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
    <div className="utterance flex flex-col items-end gap-1" data-pending={pending || undefined} data-new={isNew || undefined}>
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
          {mode && <span className="text-xs text-muted tabular-nums">{modeLabel}</span>}
        </span>
      ) : (
        <span className="text-xs text-muted tabular-nums">
          Sent · {formatClock(message.authoredAt)}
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
  isNew = false,
}: {
  message: LocalMessage;
  answered: LocalMessage[];
  /** Added after the Session opened: it plays its entrance (app.css). */
  isNew?: boolean;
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
    <article
      aria-label="Reply"
      aria-busy={streaming || undefined}
      className="reply"
      data-streaming-reply={streaming || undefined}
      data-new={isNew || undefined}
    >
      <header className="reply-head flex flex-wrap items-center gap-x-2 gap-y-1 text-xs text-muted">
        <span aria-hidden="true" className="reply-sigil mr-1" />
        <span aria-hidden="true" className="font-medium">
          {name}
        </span>
        <span className="tabular-nums">{formatClock(message.authoredAt)}</span>
        {re && <span className="tabular-nums">· reply to {re}</span>}
        {streaming && (
          <span aria-hidden="true" className="text-accent">
            · Transmitting
          </span>
        )}
        <span className="ml-auto flex items-center gap-1">
          {!streaming && message.text && <CopyReply text={message.text} />}
          <RecalledDot count={facts.length} expanded={showRecalled} controls={recalledId} onToggle={() => setShowRecalled(!showRecalled)} />
          <DisclosureDot
            count={disclosures.length}
            expanded={showDisclosures}
            controls={disclosuresId}
            onToggle={() => setShowDisclosures(!showDisclosures)}
          />
        </span>
      </header>
      <div className="reply-text text-[1.0625rem] leading-[1.55] break-words text-ink" data-message-text data-streaming={streaming || undefined}>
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
  // Set once: the reply's time does not move while its text streams in.
  const [startedAt] = useState(() => new Date().toISOString());
  const message: LocalMessage = {
    messageId: `draft-${draft.answers.join("-")}`,
    authoredAt: startedAt,
    text: draft.text,
    role: "assistant",
    answers: draft.answers,
    status: "answered",
  };
  return (
    <div data-draft-reply>
      <Reply message={message} answered={[]} streaming={!draft.done} isNew />
    </div>
  );
}

/**
 * Writes [text] to the clipboard and says how it went. The clipboard is missing outside a secure context and refuses
 * without the user's permission, so a failure is an outcome to tell, not an error.
 */
export async function copyText(text: string, clipboard: Pick<Clipboard, "writeText"> | undefined): Promise<"Copied" | "Couldn't copy"> {
  try {
    if (!clipboard) return "Couldn't copy";
    await clipboard.writeText(text);
    return "Copied";
  } catch {
    return "Couldn't copy";
  }
}

/** Copies the reply's text. Quiet until the reply is hovered or focused, except on a touch screen (app.css). */
function CopyReply({ text }: { text: string }) {
  return <CopyText text={text} what="reply" className="reply-copy" />;
}

export function CopyText({ text, what, className = "" }: { text: string; what: string; className?: string }) {
  const [outcome, setOutcome] = useState<"Copied" | "Couldn't copy">();
  const announce = useAnnounce();
  useEffect(() => {
    if (!outcome) return;
    const timer = setTimeout(() => setOutcome(undefined), 2000);
    return () => clearTimeout(timer);
  }, [outcome]);
  return (
    <span className={`${className} flex items-center`} data-copied={outcome ? "" : undefined}>
      <button
        type="button"
        onClick={() => {
          void copyText(text, navigator.clipboard).then((said) => {
            setOutcome(said);
            announce(said);
          });
        }}
        className="hud-button hud-button-quiet gap-1.5"
      >
        <Icon name="copy" className="h-3.5 w-3.5" />
        {/* The app's status region says the outcome; the label only shows it. */}
        <span>{outcome ?? "Copy"}</span>
        <span className="sr-only"> {what}</span>
      </button>
    </span>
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
    <InfoDot
      label={`Used ${count} earlier ${count === 1 ? "fact" : "facts"}`}
      count={count}
      expanded={expanded}
      controls={controls}
      onToggle={onToggle}
    />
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

/** Starters under the cold open, after Start onboarding: they put their words in the composer, to send or change. */
const STARTERS = ["Plan my week", "What's in my inbox?"];

/** The large reactor and a first line, with starters for a user who does not know what to say yet. */
export function ColdOpen({
  reactor,
  onStarter,
  onStartOnboarding,
  showOnboarding = true,
  menuHint = false,
}: {
  reactor: ReactorState;
  /** Puts the text in the composer, without sending it. */
  onStarter: (text: string) => void;
  onStartOnboarding: () => void;
  /** False once the user has Sessions from before today: onboarding then stays in the palette only (App). */
  showOnboarding?: boolean;
  /** Below md, until the user first opens a view: where the views are, behind the Sessions drawer's toggle (App). */
  menuHint?: boolean;
}) {
  const name = useAssistantName();
  return (
    <div className="cold-open mt-auto flex flex-col items-center gap-2 px-4 pt-2 pb-4 sm:gap-4 sm:pt-6">
      <div className="relative">
        <Reactor state={reactor} label={`${name}'s core: ${REACTOR_LABEL[reactor].toLowerCase()}`} className="cold-reactor" />
        <span aria-hidden="true" className="reactor-caption hud-label">
          {REACTOR_LABEL[reactor]}
        </span>
      </div>
      <p className="m-0 max-w-[36ch] text-center font-display text-lg leading-snug font-medium tracking-[0.02em] text-balance text-ink sm:text-xl">
        Ask, or tell it something to remember.
      </p>
      <div role="group" aria-label="Starters" className="flex flex-wrap justify-center gap-2">
        {/* The client cannot tell whether onboarding ever ran: for a new user it is the first thing to try. */}
        {showOnboarding && (
          <button type="button" onClick={onStartOnboarding} className="hud-button starter starter-first">
            Start onboarding
          </button>
        )}
        {STARTERS.map((text) => (
          <button key={text} type="button" onClick={() => onStarter(text)} className="hud-button starter">
            {text}
          </button>
        ))}
      </div>
      {menuHint && <p className="m-0 text-center text-xs text-muted md:hidden">Tap ☰ for Mail, Tasks and more.</p>}
      {/* Read on every render: the palette sets it, and App renders again as the palette closes. */}
      {!paletteSeen() && (
        <p className="m-0 hidden text-center text-xs text-muted md:block">
          Press {keysLabel("K")} for every action, or G then a letter to jump.
        </p>
      )}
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
            <span className="hud-label text-accent">{streaming ? "Transmitting" : "Thinking"}</span>
            {streaming && <span className="hud-label">Reply in progress</span>}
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
