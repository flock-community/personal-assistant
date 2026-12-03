import { useId, useState } from "react";

/**
 * The (i) of the chat: a dot that opens a hint, such as the earlier Facts a reply was given. `count`, when given, shows
 * next to it. The hint is the element `controls` names.
 */
export function InfoDot({
  label,
  count,
  expanded,
  controls,
  onToggle,
}: {
  label: string;
  count?: number;
  expanded: boolean;
  controls: string;
  onToggle: () => void;
}) {
  return (
    <button type="button" aria-expanded={expanded} aria-controls={controls} aria-label={label} onClick={onToggle} className="hud-dot">
      <svg aria-hidden="true" viewBox="0 0 16 16" className="h-4 w-4">
        <circle cx="8" cy="8" r="6.5" fill="none" stroke="currentColor" strokeWidth="1.2" />
        <circle cx="8" cy="4.75" r="1" fill="currentColor" />
        <path d="M8 7v4.75" stroke="currentColor" strokeWidth="1.4" strokeLinecap="square" />
      </svg>
      {count !== undefined && (
        <span aria-hidden="true" className="tabular-nums">
          {count}
        </span>
      )}
    </button>
  );
}

/** An (i) with one line of text it opens, closed at first. */
export function InfoNote({ label, text }: { label: string; text: string }) {
  const id = useId();
  const [open, setOpen] = useState(false);
  return (
    <>
      <InfoDot label={label} expanded={open} controls={id} onToggle={() => setOpen(!open)} />
      <p id={id} hidden={!open} className="m-0 basis-full text-sm text-muted">
        {text}
      </p>
    </>
  );
}
