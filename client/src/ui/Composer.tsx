import { useRef, useState } from "react";

export function Composer({ onCapture, autoFocus }: { onCapture: (text: string) => void; autoFocus: boolean }) {
  const [text, setText] = useState("");
  const fieldRef = useRef<HTMLTextAreaElement>(null);

  function capture() {
    const trimmed = text.trim();
    if (!trimmed) return;
    onCapture(trimmed);
    setText("");
    fieldRef.current?.focus();
  }

  return (
    <form
      className="composer"
      onSubmit={(event) => {
        event.preventDefault();
        capture();
      }}
    >
      <div className="composer__field-wrap">
        <textarea
          ref={fieldRef}
          className="composer__field"
          placeholder="Say the thing"
          rows={1}
          autoFocus={autoFocus}
          value={text}
          onChange={(event) => setText(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter" && !event.shiftKey) {
              event.preventDefault();
              capture();
            }
          }}
        />
      </div>
      {/* Always the gold foil, the only saturated element on screen — never
          dimmed for an empty field. capture() itself is the no-op guard. */}
      <button type="submit" className="composer__send">
        CAPTURE
      </button>
    </form>
  );
}
