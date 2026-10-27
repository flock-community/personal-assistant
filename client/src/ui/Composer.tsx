import { useLayoutEffect, useRef, useState, type FormEvent } from "react";
import { StrayCat } from "./Mykonos";
import type { ThemeFamily } from "./theme";

export function Composer({
  family,
  onCapture,
  autoFocus,
  onHasTextChange,
}: {
  family: ThemeFamily;
  /** Resolves true once the text is captured; the field clears only then. */
  onCapture: (text: string, braindump: boolean) => Promise<boolean>;
  autoFocus: boolean;
  /** Emptiness, not content: the cat's posture
   * reads whether the field is blank, never what is in it. */
  onHasTextChange: (hasText: boolean) => void;
}) {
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

  const braindumpToggle = (
    <button
      type="button"
      aria-pressed={braindump}
      title="Braindump: Milo lists your thoughts back instead of sparring"
      onClick={() => setBraindump(!braindump)}
      className={`min-h-11 flex-none px-3 text-sm ${family === "terminal" ? "rounded-sm" : "rounded-full"} ${
        braindump ? "bg-accent text-on-send" : "text-muted"
      }`}
    >
      Braindump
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
        <div className="min-w-0 flex-1 rounded-sm focus-within:outline-2 focus-within:outline-offset-2 focus-within:outline-accent">{field}</div>
        <span aria-hidden="true" className="hidden py-3 text-xs whitespace-pre text-muted md:inline">
          ⏎ send  ⇧⏎ newline
        </span>
        {braindumpToggle}
        {send}
      </form>
    );
  }

  // The composer sits on a stone-coloured band. The stray cat sits on top of the band.
  return (
    <form aria-label="Composer" onSubmit={onSubmit} className="relative flex-none bg-crust px-3 pt-4 pb-3">
      <StrayCat className="absolute right-8 bottom-full h-9" />
      <div className="mx-auto flex max-w-[70ch] items-end gap-2 rounded-[1.75rem] border border-accent bg-page py-1.5 pr-1.5 pl-4 shadow-[0_1px_2px_rgba(27,29,33,0.06)] transition-shadow focus-within:shadow-[0_0_0_3px_color-mix(in_srgb,var(--color-accent)_28%,transparent)]">
        <div className="min-w-0 flex-1">{field}</div>
        {braindumpToggle}
        {send}
      </div>
    </form>
  );
}
