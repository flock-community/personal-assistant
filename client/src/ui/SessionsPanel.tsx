import type { PersistenceState } from "../capture/buffer";
import { ThemeControl } from "./ThemeControl";
import type { Theme } from "./theme";

/**
 * The Sessions view. The client has no list-sessions contract yet, so it
 * lists the current session and says plainly that earlier ones are not.
 */
export function SessionsPanel({
  title,
  persistence,
  pendingCount,
  theme,
  onThemeChange,
  className = "",
}: {
  title: string;
  persistence: PersistenceState;
  pendingCount: number;
  theme: Theme;
  onThemeChange: (theme: Theme) => void;
  className?: string;
}) {
  return (
    <nav aria-label="Sessions" className={`flex flex-col gap-4 bg-panel p-4 text-sm ${className}`}>
      <h2 className="m-0 text-xs font-semibold tracking-wide text-muted uppercase">Sessions</h2>
      <ul className="m-0 list-none p-0">
        <li aria-current="true" className="rounded-md border border-line bg-page px-3 py-2 text-ink">
          {title}
        </li>
      </ul>
      <p className="m-0 text-muted">Earlier sessions are kept by the backend. Listing them here is not built yet.</p>
      <dl className="m-0 mt-auto grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 text-muted">
        <dt>Storage</dt>
        <dd className="m-0 text-ink">{persistence === "granted" ? "Persisted" : "Not persisted"}</dd>
        <dt>Pending</dt>
        <dd className="m-0 text-ink">{pendingCount}</dd>
      </dl>
      <div className="border-t border-line pt-2">
        <ThemeControl theme={theme} onChange={onThemeChange} openUp />
      </div>
    </nav>
  );
}
