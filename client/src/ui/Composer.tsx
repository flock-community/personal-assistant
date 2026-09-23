import { useRef, useState } from "react";

export function Composer({
  onCapture,
  autoFocus,
  onHasTextChange,
}: {
  /** Resolves true once the text is captured; the field clears only then. */
  onCapture: (text: string) => Promise<boolean>;
  autoFocus: boolean;
  /** Emptiness, not content (DESIGN.md rule 3, amended) — the cat's posture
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

  return (
    <form
      className="flex flex-none items-center gap-2 p-3"
      onSubmit={(event) => {
        event.preventDefault();
        void capture();
      }}
    >
      <div className="min-w-0 flex-1 rounded-full border-2 border-chrome bg-ground transition-[border-width,box-shadow] focus-within:border-[3.5px] focus-within:ring-4 focus-within:ring-chrome/30">
        <textarea
          ref={fieldRef}
          className="max-h-32 w-full resize-none bg-transparent px-5 py-3 text-base text-ink outline-none placeholder:text-ink/70"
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
      {/*
        Bougainvillea, worded, per cyc-session-v2.png and DESIGN.md ("The
        Send control is labelled `Send`"). Its honesty condition: PENDING
        appears on the utterance the instant this is pressed (App.tsx sets
        the message's status synchronously, before the drain that follows), and
        is never suppressed. Always full bougainvillea — never dimmed for an
        empty field; capture() itself is the no-op guard.
      */}
      <button
        type="submit"
        className="flex-none rounded-full bg-commit px-6 py-3 text-base font-medium text-white"
      >
        Send
      </button>
    </form>
  );
}
