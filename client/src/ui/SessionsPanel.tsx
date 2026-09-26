import type { SessionId } from "../capture/port";
import type { SessionListItem } from "./sessions";
import { ThemeControl } from "./ThemeControl";
import type { Theme } from "./theme";

/** Every button in the panel: the same frame, ground and hover. A pressed toggle keeps the hover ground. */
const BUTTON =
  "w-full cursor-pointer truncate rounded-md px-3 py-2 text-left text-ink enabled:hover:bg-crust aria-pressed:bg-crust aria-pressed:font-semibold disabled:cursor-default disabled:opacity-50";

/** The Sessions view: the open Sessions, the current one marked. Closed ones are in the Notebook. */
export function SessionsPanel({
  sessions,
  onShowSession,
  onSelectSession,
  onNewSession,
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
  sessions: SessionListItem[];
  /** Shows the current session in place of the Notebook or Audit, so the next message goes to it without a page. */
  onShowSession: () => void;
  /** Absent while captures are pending: they belong to the Session on screen. */
  onSelectSession?: (sessionId: SessionId) => void;
  /** Absent while captures are pending, as [onSelectSession]. */
  onNewSession?: () => void;
  /** Absent while the session cannot be closed: nothing sent yet, or captures still pending. */
  onCloseSession?: () => void;
  onToggleNotebook: () => void;
  notebookOpen: boolean;
  onToggleAudit: () => void;
  auditOpen: boolean;
  /** Why the Notebook or Audit the user asked for did not open. */
  viewError?: string;
  onStartOnboarding: () => void;
  theme: Theme;
  onThemeChange: (theme: Theme) => void;
  className?: string;
}) {
  return (
    <nav aria-label="Sessions" className={`flex flex-col gap-4 bg-panel p-4 text-sm ${className}`}>
      <h2 className="m-0 flex-none text-xs font-semibold tracking-wide text-muted uppercase">Sessions</h2>
      {/* The list scrolls on its own, so a long one never pushes the controls below out of reach. */}
      <ul className="m-0 flex min-h-0 shrink list-none flex-col gap-1 overflow-y-auto p-0">
        {sessions.map(({ sessionId, label, current }) =>
          current || !sessionId ? (
            <li key={sessionId ?? "new"} aria-current="true">
              <button type="button" onClick={onShowSession} className={`${BUTTON} bg-crust font-semibold`}>
                {label}
              </button>
            </li>
          ) : (
            <li key={sessionId}>
              <button
                type="button"
                disabled={!onSelectSession}
                onClick={() => onSelectSession?.(sessionId)}
                className={BUTTON}
              >
                {label}
              </button>
            </li>
          ),
        )}
      </ul>
      <div className="flex flex-none flex-col border-t border-line pt-2">
        <button
          type="button"
          disabled={!onNewSession}
          onClick={onNewSession}
          className={BUTTON}
        >
          New session
        </button>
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
      <p className="m-0 px-3 text-muted">Closed sessions are in the Notebook.</p>
      <button type="button" onClick={onStartOnboarding} className={BUTTON}>
        Start onboarding
      </button>
      {/* Storage and pending live in the notices above the composer (Mykonos) or the status line (Terminal). */}
      <div className="mt-auto border-t border-line pt-2">
        <ThemeControl theme={theme} onChange={onThemeChange} openUp />
      </div>
    </nav>
  );
}
