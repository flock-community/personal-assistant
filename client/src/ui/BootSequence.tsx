import { useEffect, useState } from "react";
import { useAssistantName } from "./assistantName";
import { prefersReducedMotion } from "./motion";

const SEEN_KEY = "booted";
const LINES = ["Core ignition", "Capture buffer", "Session link", "Recall index", "Interface online"];
const BOOT_MS = 900;

// Once on this device, at the first launch: not per tab, nor on reload. Storage that throws counts as seen, so a private window never waits.
function seen(): boolean {
  try {
    return localStorage.getItem(SEEN_KEY) !== null;
  } catch {
    return true;
  }
}

function markSeen() {
  try {
    localStorage.setItem(SEEN_KEY, "1");
  } catch {
  }
}

/**
 * The short boot readout over the first load. Decoration: it takes no pointer events and no focus, so the composer
 * underneath is usable from the first frame, and any key or tap dismisses it. Skipped under reduced motion.
 */
export function BootSequence() {
  const name = useAssistantName();
  const [shown, setShown] = useState(() => !prefersReducedMotion() && !seen());

  useEffect(() => {
    if (!shown) return;
    markSeen();
    const done = () => setShown(false);
    const handle = setTimeout(done, BOOT_MS);
    window.addEventListener("keydown", done);
    window.addEventListener("pointerdown", done);
    return () => {
      clearTimeout(handle);
      window.removeEventListener("keydown", done);
      window.removeEventListener("pointerdown", done);
    };
  }, [shown]);

  if (!shown) return null;
  return (
    <div aria-hidden="true" className="boot">
      <div className="boot-panel">
        <p className="boot-title">
          {name} <span className="text-accent">//</span> personal assistant
        </p>
        <ol className="boot-lines">
          {LINES.map((line, i) => (
            <li key={line} style={{ animationDelay: `${60 + i * 90}ms` }}>
              <span>{line}</span>
              <span className="boot-ok">ok</span>
            </li>
          ))}
        </ol>
        <div className="boot-bar">
          <span />
        </div>
        <p className="boot-skip">Any key to skip</p>
      </div>
    </div>
  );
}
