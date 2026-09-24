import { useRef, useState, type FormEvent } from "react";
import { Caustics, StrayCat } from "./Mykonos";

export function Composer({
  family,
  onCapture,
  autoFocus,
  onHasTextChange,
}: {
  family: "mykonos" | "terminal";
  /** Resolves true once the text is captured; the field clears only then. */
  onCapture: (text: string) => Promise<boolean>;
  autoFocus: boolean;
  /** Emptiness, not content: the cat's posture
   * reads whether the field is blank, never what is in it. */
  onHasTextChange: (hasText: boolean) => void;
}) {
  const [text, setText] = useState("");
  const fieldRef = useRef<HTMLTextAreaElement>(null);

  function setTextAndReportEmptiness(value: string) {
    setText(value);
    onHasTextChange(value.length > 0);
  }

  async function capture() {
    const trimmed = text.trim();
    if (!trimmed) return;
    if (await onCapture(trimmed)) setTextAndReportEmptiness("");
    fieldRef.current?.focus();
  }

  const field = (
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
  );

  // The honesty condition on Send: PENDING appears on the utterance as soon
  // as the capture is written (App.tsx sets it before the drain that
  // follows), and is never suppressed. Send is never dimmed for an empty
  // field; capture() itself is the no-op guard.
  const send = (
    <button
      type="submit"
      className={
        family === "terminal"
          ? "min-h-11 flex-none rounded-sm bg-send px-4 text-sm text-on-send"
          : "min-h-11 flex-none rounded-full bg-send px-5 text-base font-semibold text-on-send"
      }
    >
      Send
    </button>
  );

  function onSubmit(event: FormEvent) {
    event.preventDefault();
    void capture();
  }

  if (family === "terminal") {
    return (
      <form aria-label="Composer" onSubmit={onSubmit} className="flex flex-none items-start gap-2 border-t border-line px-3 py-2">
        <span aria-hidden="true" className="py-2.5 text-accent">
          ❯
        </span>
        <div className="min-w-0 flex-1">{field}</div>
        <span aria-hidden="true" className="hidden py-3 text-xs whitespace-pre text-muted md:inline">
          ⏎ send  ⇧⏎ newline
        </span>
        {send}
      </form>
    );
  }

  // The pool edge: stone coping with the stray asleep on it, a row of
  // mosaic tiles, then water, where the composer floats.
  return (
    <form aria-label="Composer" onSubmit={onSubmit} className="relative flex flex-none flex-col">
      <div aria-hidden="true" className="relative h-3 bg-crust">
        <StrayCat className="absolute right-8 bottom-1 h-9" />
      </div>
      <div aria-hidden="true" className="pool-tiles h-2" />
      <div className="relative bg-pool px-3 pt-3 pb-4">
        <Caustics />
        <div className="relative mx-auto flex max-w-[70ch] items-end gap-2 rounded-3xl bg-page py-1 pr-1 pl-4 shadow-md focus-within:outline-2 focus-within:outline-accent">
          <div className="min-w-0 flex-1">{field}</div>
          {send}
        </div>
      </div>
    </form>
  );
}
