import { useId, useState } from "react";
import { THEMES, THEME_LABELS, type Theme } from "./theme";

/**
 * A disclosure button that shows the themes inline, never a modal.
 * The list opens below the button, or above it when `openUp`. It closes on
 * Escape and when focus leaves the control.
 */
export function ThemeControl({
  theme,
  onChange,
  openUp = false,
  align = "right",
  compact = false,
}: {
  theme: Theme;
  onChange: (theme: Theme) => void;
  openUp?: boolean;
  /** The edge the list lines up with: the one away from the screen's edge. */
  align?: "left" | "right";
  /** On a phone, the swatch alone: the header has no room for the name. */
  compact?: boolean;
}) {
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
        <span className={compact ? "sr-only sm:not-sr-only" : ""}>Theme: {THEME_LABELS[theme]}</span>
      </button>
      {open && (
        <div
          id={listId}
          role="group"
          aria-label="Theme"
          className={`hud-popover w-44 ${align === "left" ? "left-0" : "right-0"} ${openUp ? "bottom-full mb-1" : "top-full mt-1"}`}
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
