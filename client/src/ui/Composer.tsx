import { useRef, useState } from "react";

export function Composer({
  onCapture,
  onFocusChange,
  autoFocus,
}: {
  onCapture: (text: string) => void;
  onFocusChange: (focused: boolean) => void;
  autoFocus: boolean;
}) {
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
      <textarea
        ref={fieldRef}
        className="composer__field"
        placeholder="Say the thing"
        rows={1}
        autoFocus={autoFocus}
        value={text}
        onChange={(event) => setText(event.target.value)}
        onFocus={() => onFocusChange(true)}
        onBlur={() => onFocusChange(false)}
        onKeyDown={(event) => {
          if (event.key === "Enter" && !event.shiftKey) {
            event.preventDefault();
            capture();
          }
        }}
      />
      <button type="submit" className="composer__send" disabled={!text.trim()}>
        CAPTURE
      </button>
    </form>
  );
}
