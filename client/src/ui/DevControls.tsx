import { useState } from "react";

/**
 * Dev-only strip toggling the fake backend's asleep/reachable state
 * (build-decisions.md §5), plus two capture aids: seeding a long session so
 * the stage overflows (for the scrollbar theme) and selecting a message's text
 * (for the ::selection theme). Compiled out of the production build — App
 * only renders this behind import.meta.env.DEV.
 *
 * Fixed and collapsed by default: it must never be able to push the
 * composer off the true bottom of the visual viewport (build-decisions §8
 * pins the composer there), and a real product capture should be able to
 * ignore it at a glance without it being removed from the page.
 */
export function DevControls({ onSeedLongSession }: { onSeedLongSession: () => void }) {
  const [open, setOpen] = useState(false);

  function selectSampleText() {
    const el = document.querySelector("[data-message-text]");
    if (!el) return;
    const range = document.createRange();
    range.selectNodeContents(el);
    const selection = window.getSelection();
    selection?.removeAllRanges();
    selection?.addRange(range);
  }

  const buttonClass = "border border-chrome/40 bg-ground px-2 py-1 font-mono text-[0.65rem] text-ink/70";

  return (
    <div className="fixed top-1/2 right-2 z-20 flex -translate-y-1/2 flex-col items-end gap-1">
      <button type="button" className={buttonClass} onClick={() => setOpen((value) => !value)}>
        DEV
      </button>
      {open && (
        <div className="flex flex-col items-end gap-1">
          <button type="button" className={buttonClass} onClick={() => void fetch("/__dev/backend/asleep", { method: "POST" })}>
            BACKEND: ASLEEP
          </button>
          <button
            type="button"
            className={buttonClass}
            onClick={() => void fetch("/__dev/backend/reachable", { method: "POST" })}
          >
            BACKEND: REACHABLE
          </button>
          <button type="button" className={buttonClass} onClick={onSeedLongSession}>
            SEED LONG SESSION
          </button>
          <button type="button" className={buttonClass} onClick={selectSampleText}>
            SELECT SAMPLE TEXT
          </button>
        </div>
      )}
    </div>
  );
}
