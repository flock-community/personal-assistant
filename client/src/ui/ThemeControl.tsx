import { useId, useState } from "react";
import { THEMES, THEME_LABELS, type Theme } from "./theme";

/** An inline menu of the three themes, never a modal. It opens below or above its button. */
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
  const menuId = useId();

  return (
    <div
      className="relative"
      onKeyDown={(event) => {
        if (event.key === "Escape") setOpen(false);
      }}
    >
      <button
        type="button"
        aria-haspopup="menu"
        aria-expanded={open}
        aria-controls={menuId}
        onClick={() => setOpen((value) => !value)}
        className="min-h-11 rounded-full px-2 text-sm text-muted hover:text-ink sm:px-3"
      >
        Theme<span className="sr-only sm:not-sr-only">: {THEME_LABELS[theme]}</span>
      </button>
      {open && (
        <div
          id={menuId}
          role="menu"
          aria-label="Theme"
          className={`absolute right-0 z-30 flex w-48 flex-col rounded-lg border border-line bg-panel p-1 shadow-lg ${openUp ? "bottom-full mb-1" : "top-full mt-1"}`}
        >
          {THEMES.map((choice) => (
            <button
              key={choice}
              type="button"
              role="menuitemradio"
              aria-checked={choice === theme}
              onClick={() => {
                onChange(choice);
                setOpen(false);
              }}
              className="flex min-h-11 items-center gap-2 rounded-md px-3 text-left text-sm text-ink hover:bg-page aria-checked:font-semibold"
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
