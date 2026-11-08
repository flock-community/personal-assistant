import { useId, useState } from "react";
import { THEMES, THEME_LABELS, type Theme } from "./theme";

/**
 * A disclosure button that shows the themes inline, never a modal.
 * The list opens below the button. It closes on Escape and when focus leaves
 * the control. On a phone the button is the swatch alone: the header has no
 * room for the name.
 */
export function ThemeControl({ theme, onChange }: { theme: Theme; onChange: (theme: Theme) => void }) {
  const [open, setOpen] = useState(false);
  const listId = useId();

  return (
    <div
      className="relative"
      onKeyDown={(event) => {
        if (event.key === "Escape") { setOpen(false); event.preventDefault(); }
      }}
      onBlur={(event) => {
        if (!event.currentTarget.contains(event.relatedTarget)) setOpen(false);
      }}
    >
      <button
        type="button"
        aria-expanded={open}
        aria-controls={listId}
        onClick={() => setOpen((value) => !value)}
        className="hud-button hud-button-quiet"
      >
        <span aria-hidden="true" className="theme-swatch" />
        <span className="sr-only sm:not-sr-only">Theme: {THEME_LABELS[theme]}</span>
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
