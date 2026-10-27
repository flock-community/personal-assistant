import { useId, useState } from "react";
import type { PersistenceState } from "../capture/buffer";
import type { ModelList, SessionId } from "../capture/port";
import { loadArchitectureOpen, saveArchitectureOpen } from "./architecture";
import { ArchitectureMini } from "./ArchitectureMini";
import { ModelControl } from "./ModelControl";
import type { SessionListItem } from "./sessions";
import { ThemeControl } from "./ThemeControl";
import type { Theme } from "./theme";

/** Every button in the panel: the same frame, ground and hover. A pressed toggle keeps the hover ground. */
const BUTTON =
  "cursor-pointer rounded-md border border-line bg-page px-3 py-2 text-ink enabled:hover:bg-crust aria-pressed:bg-crust aria-pressed:font-semibold disabled:cursor-default disabled:opacity-50";

/** The Sessions view: the open Sessions, the current one marked. Closed ones are in the Audit. */
export function SessionsPanel({
  sessions,
  onShowSession,
  onSelectSession,
  onNewSession,
  persistence,
  pendingCount,
  theme,
  onThemeChange,
  models,
  onListModels,
  onSwitchModel,
  onCloseSession,
  onToggleNotebook,
  notebookOpen,
  onToggleAudit,
  auditOpen,
  onTogglePrivacy,
  privacyOpen,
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
  onTogglePrivacy: () => void;
  privacyOpen: boolean;
  /** Why the Notebook or Audit the user asked for did not open. */
  viewError?: string;
  onStartOnboarding: () => void;
  persistence: PersistenceState;
  pendingCount: number;
  theme: Theme;
  onThemeChange: (theme: Theme) => void;
  models?: ModelList;
  onListModels: () => Promise<unknown>;
  onSwitchModel: (name: string) => Promise<unknown>;
  className?: string;
}) {
  const [architectureOpen, setArchitectureOpen] = useState(loadArchitectureOpen);
  const architectureId = useId();

  function toggleArchitecture() {
    setArchitectureOpen(!architectureOpen);
    saveArchitectureOpen(!architectureOpen);
  }

  return (
    <nav aria-label="Sessions" className={`flex flex-col gap-4 bg-panel p-4 text-sm md:relative ${className}`}>
      <h2 className="m-0 flex-none text-xs font-semibold tracking-wide text-muted uppercase">Sessions</h2>
      {/* The list scrolls on its own, so a long one never pushes the controls below out of reach. */}
      <ul className="m-0 flex min-h-0 shrink list-none flex-col gap-1 overflow-y-auto p-0">
        {sessions.map(({ sessionId, label, current }) =>
          current || !sessionId ? (
            <li key={sessionId ?? "new"} aria-current="true">
              <button type="button" onClick={onShowSession} className={`${BUTTON} w-full truncate text-left`}>
                {label}
              </button>
            </li>
          ) : (
            <li key={sessionId}>
              <button
                type="button"
                disabled={!onSelectSession}
                onClick={() => onSelectSession?.(sessionId)}
                className="w-full cursor-pointer truncate rounded-md border border-transparent px-3 py-2 text-left text-ink enabled:hover:bg-crust disabled:cursor-default disabled:opacity-50"
              >
                {label}
              </button>
            </li>
          ),
        )}
      </ul>
      <div className="flex flex-none flex-wrap gap-2">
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
        <button type="button" aria-pressed={privacyOpen} onClick={onTogglePrivacy} className={BUTTON}>
          Privacy Status
        </button>
        <button type="button" aria-expanded={architectureOpen} aria-controls={architectureId} onClick={toggleArchitecture} className={BUTTON}>
          Architecture
        </button>
      </div>
      <ArchitectureMini id={architectureId} open={architectureOpen} />
      {viewError && (
        <p role="alert" className="m-0 break-words text-ink">
          {viewError}
        </p>
      )}
      <p className="m-0 text-muted">Closed sessions are in the Audit.</p>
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
        <ModelControl models={models} onList={onListModels} onSwitch={onSwitchModel} openUp />
        <ThemeControl theme={theme} onChange={onThemeChange} openUp />
      </div>
    </nav>
  );
}
