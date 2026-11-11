import { useLayoutEffect, useRef, useState, type FormEvent } from "react";
import { useAssistantName } from "./assistantName";

export function Composer({
  onCapture,
  autoFocus,
  onHasTextChange,
}: {
  /** Resolves true once the text is captured; the field clears only then. */
  onCapture: (text: string, braindump: boolean) => Promise<boolean>;
  autoFocus: boolean;
  /** Emptiness, not content: the reactor's listening state
   * reads whether the field is blank, never what is in it. */
  onHasTextChange: (hasText: boolean) => void;
}) {
  const name = useAssistantName();
  const [text, setText] = useState("");
  // Stays on for every utterance until the user switches it off.
  const [braindump, setBraindump] = useState(false);
  const fieldRef = useRef<HTMLTextAreaElement>(null);

  /*
   * A one-row field scrolls the moment an utterance wraps, and what
   * scrolls out of sight is the line the user just spoke. The field grows
   * to its own content instead, up to the max height CSS caps it at, after
   * which it scrolls with the caret still in view.
   */
  useLayoutEffect(() => {
    const field = fieldRef.current;
    if (!field) return;
    field.style.height = "auto";
    field.style.height = `${field.scrollHeight}px`;
  }, [text]);

  function setTextAndReportEmptiness(value: string) {
    setText(value);
    onHasTextChange(value.length > 0);
  }

  async function capture() {
    const trimmed = text.trim();
    if (!trimmed) return;
    if (await onCapture(trimmed, braindump)) setTextAndReportEmptiness("");
    fieldRef.current?.focus();
  }

  function onSubmit(event: FormEvent) {
    event.preventDefault();
    void capture();
  }

  // The honesty condition on Send: PENDING appears on the utterance as soon
  // as the capture is written (App.tsx sets it before the drain that
  // follows), and is never suppressed. Send is never dimmed for an empty
  // field; capture() itself is the no-op guard.
  return (
    <form aria-label="Composer" onSubmit={onSubmit} className="composer flex-none px-4 pt-2">
      <div className="command-bar hud-frame mx-auto flex max-w-[76ch] items-end gap-2 py-1.5 pr-1.5 pl-3" data-braindump={braindump || undefined}>
        <span aria-hidden="true" className="command-prompt flex-none self-center font-mono text-ok">
          ›
        </span>
        <div className="min-w-0 flex-1">
          <textarea
            ref={fieldRef}
            className="max-h-32 min-h-11 w-full resize-none bg-transparent py-2.5 text-base text-ink outline-none placeholder:text-muted"
            placeholder="Say the thing"
            rows={1}
            autoFocus={autoFocus}
            value={text}
            onChange={(event) => setTextAndReportEmptiness(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter" && !event.shiftKey) {
                event.preventDefault();
                void capture();
              }
            }}
          />
        </div>
        <button
          type="button"
          aria-pressed={braindump}
          title={`Braindump: ${name} lists your thoughts back instead of sparring`}
          onClick={() => setBraindump(!braindump)}
          className="hud-button braindump-toggle flex-none"
        >
          Braindump
        </button>
        <button type="submit" className="hud-button hud-button-primary send-button flex-none">
          Send
        </button>
      </div>
      <p aria-hidden="true" className="composer-hint mx-auto hidden max-w-[76ch] justify-between gap-4 pt-1 font-mono text-[0.625rem] tracking-[0.14em] text-muted uppercase md:flex">
        <span>⏎ send · ⇧⏎ newline · /erase what to forget</span>
        <span>{braindump ? "Braindump: listed back, no sparring" : "Mode: sparring"}</span>
      </p>
    </form>
  );
}
