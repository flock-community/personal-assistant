import type { PersistenceState } from "../capture/buffer";
import { ThemeControl } from "./ThemeControl";
import type { Theme } from "./theme";

/** Every button in the panel: the same frame, ground and hover. A pressed toggle keeps the hover ground. */
const BUTTON =
  "cursor-pointer rounded-md border border-line bg-page px-3 py-2 text-ink enabled:hover:bg-crust aria-pressed:bg-crust aria-pressed:font-semibold disabled:cursor-default disabled:opacity-50";

/**
 * The Sessions view. The client has no list-sessions contract yet, so it
 * lists the current session and says plainly that earlier ones are not.
 */
export function SessionsPanel({
  title,
  onShowSession,
  persistence,
  pendingCount,
  theme,
  onThemeChange,
  onCloseSession,
  onToggleNotebook,
  notebookOpen,
  onToggleAudit,
  auditOpen,
  viewError,
  onStartOnboarding,
  className = "",
}: {
  title: string;
  /** Shows the current session in place of the Notebook or Audit, so the next message goes to it without a page. */
  onShowSession: () => void;
  /** Absent while the session cannot be closed: nothing sent yet, or captures still pending. */
  onCloseSession?: () => void;
  onToggleNotebook: () => void;
  notebookOpen: boolean;
  onToggleAudit: () => void;
  auditOpen: boolean;
  /** Why the Notebook or Audit the user asked for did not open. */
  viewError?: string;
  onStartOnboarding: () => void;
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
        <li aria-current="true">
          <button
            type="button"
            onClick={onShowSession}
            className={`${BUTTON} w-full text-left`}
          >
            {title}
          </button>
        </li>
      </ul>
      <div className="flex gap-2">
        <button
          type="button"
          disabled={!onCloseSession}
          onClick={onCloseSession}
          className={BUTTON}
        >
          Close session
        </button>
        <button type="button" aria-pressed={notebookOpen} onClick={onToggleNotebook} className={BUTTON}>
          Notebook
        </button>
        <button type="button" aria-pressed={auditOpen} onClick={onToggleAudit} className={BUTTON}>
          Audit
        </button>
      </div>
      {viewError && (
        <p role="alert" className="m-0 break-words text-ink">
          {viewError}
        </p>
      )}
      <p className="m-0 text-muted">Earlier sessions are in the Notebook.</p>
      <button
        type="button"
        onClick={onStartOnboarding}
        className={`${BUTTON} text-left`}
      >
        Start onboarding
      </button>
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
