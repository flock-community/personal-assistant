import { useId, useState } from "react";
import { THEMES, THEME_LABELS, type Theme } from "./theme";

/**
 * A disclosure button that shows the three themes inline, never a modal.
 * The list opens below the button, or above it when `openUp`. It closes on
 * Escape and when focus leaves the control.
 */
export function ThemeControl({
  theme,
  onChange,
  openUp = false,
}: {
  theme: Theme;
  onChange: (theme: Theme) => void;
  openUp?: boolean;
}) {
  const [open, setOpen] = useState(false);
  const listId = useId();

  return (
    <div
      className="relative"
      onKeyDown={(event) => {
        if (event.key === "Escape") setOpen(false);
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
        className="min-h-11 rounded-full px-2 text-sm whitespace-nowrap text-muted hover:text-ink sm:px-3"
      >
        <span className="sr-only sm:not-sr-only">Theme: </span>
        {/* Phone: the flavour name only, so the header keeps room for the title. */}
        <span className="sm:hidden">{THEME_LABELS[theme].replace("Terminal ", "")}</span>
        <span className="hidden sm:inline">{THEME_LABELS[theme]}</span>
      </button>
      {open && (
        <div
          id={listId}
          role="group"
          aria-label="Theme"
          className={`absolute right-0 z-30 flex w-48 flex-col rounded-lg border border-line bg-panel p-1 shadow-lg ${openUp ? "bottom-full mb-1" : "top-full mt-1"}`}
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
              className="flex min-h-11 items-center gap-2 rounded-md px-3 text-left text-sm text-ink hover:bg-page aria-pressed:font-semibold"
            >
              <span aria-hidden="true" className="w-3 text-accent">
                {choice === theme ? "●" : ""}
              </span>
              {THEME_LABELS[choice]}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
