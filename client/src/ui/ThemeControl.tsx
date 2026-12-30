import { useId, useRef, useState } from "react";
import { onListKeys, useDismiss } from "./dismiss";
import { THEMES, THEME_LABELS, type Theme } from "./theme";

/**
 * A disclosure button that shows the themes inline, never a modal.
 * The list opens below the button. It closes on Escape and when focus leaves
 * the control. The button is the swatch alone, at every width: the name is
 * its label, and shows in the list.
 */
export function ThemeControl({ theme, onChange }: { theme: Theme; onChange: (theme: Theme) => void }) {
  const [open, setOpen] = useState(false);
  const listId = useId();
  const root = useRef<HTMLDivElement>(null);
  useDismiss(open, [root], () => setOpen(false));

  return (
    <div
      ref={root}
      className="relative"
      onKeyDown={(event) => onListKeys(event, open, () => setOpen(false))}
      onBlur={(event) => {
        if (event.relatedTarget && !event.currentTarget.contains(event.relatedTarget)) setOpen(false);
      }}
    >
      <button
        type="button"
        aria-expanded={open}
        aria-controls={listId}
        aria-label={`Theme: ${THEME_LABELS[theme]}`}
        title={`Theme: ${THEME_LABELS[theme]}`}
        onClick={() => setOpen((value) => !value)}
        className="hud-button hud-button-quiet min-w-11"
      >
        <span aria-hidden="true" className="theme-swatch theme-swatch-button" />
      </button>
      {open && (
        <div
          id={listId}
          role="group"
          aria-label="Theme"
          className="hud-popover top-full right-0 mt-1 w-52"
        >
          {THEMES.map((choice) => (
            <button
              key={choice}
              type="button"
              aria-pressed={choice === theme}
              onClick={() => {
                onChange(choice);
                setOpen(false);
              }}
              className="hud-option"
            >
              <span aria-hidden="true" data-theme-swatch={choice} className="theme-swatch" />
              {THEME_LABELS[choice]}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
