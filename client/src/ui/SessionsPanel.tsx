import { useContext } from "react";
import type { PersistenceState } from "../capture/buffer";
import type { ModelList, SessionId } from "../capture/port";
import { ModelControl } from "./ModelControl";
import { NameControl } from "./NameControl";
import type { SessionListItem } from "./sessions";
import { ariaKeys, keysLabel, ShortcutHints } from "./shortcuts";

/** The keys of a control, while the user holds ⌘ (useModifierHints). */
function Hint({ keys, inline = false }: { keys: string; inline?: boolean }) {
  if (!useContext(ShortcutHints)) return null;
  return (
    <kbd aria-hidden="true" className={`shortcut-hint${inline ? " shortcut-hint-inline" : ""}`}>
      {keys}
    </kbd>
  );
}

/** Mod+1…9 for the first nine rows. */
function rowKeys(index: number) {
  return index < 9 ? String(index + 1) : undefined;
}

/** The Sessions view: the open Sessions, the current one marked. Closed ones are in the Audit. */
export function SessionsPanel({
  sessions,
  onShowSession,
  onSelectSession,
  onNewSession,
  persistence,
  pendingCount,
  models,
  onListModels,
  onSwitchModel,
  onRenameAssistant,
  onCloseSession,
  onToggleMail,
  mailOpen,
  onToggleCalendar,
  calendarOpen,
  onToggleNotebook,
  notebookOpen,
  onToggleAudit,
  auditOpen,
  onTogglePrivacy,
  privacyOpen,
  onToggleErase,
  eraseOpen,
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
  onToggleMail: () => void;
  mailOpen: boolean;
  onToggleCalendar: () => void;
  calendarOpen: boolean;
  onToggleNotebook: () => void;
  notebookOpen: boolean;
  onToggleAudit: () => void;
  auditOpen: boolean;
  onTogglePrivacy: () => void;
  privacyOpen: boolean;
  onToggleErase: () => void;
  eraseOpen: boolean;
  /** Why the Notebook or Audit the user asked for did not open. */
  viewError?: string;
  onStartOnboarding: () => void;
  persistence: PersistenceState;
  pendingCount: number;
  models?: ModelList;
  onListModels: () => Promise<unknown>;
  onSwitchModel: (name: string) => Promise<unknown>;
  onRenameAssistant: (name: string) => Promise<unknown>;
  className?: string;
}) {
  return (
    <nav aria-label="Sessions" className={`hud-rail flex-col gap-4 p-4 text-sm ${className}`}>
      <div className="flex flex-none items-baseline justify-between gap-2">
        <h2 className="hud-label m-0 text-accent">
          Sessions <Hint keys={keysLabel("K")} inline />
        </h2>
        <span aria-hidden="true" className="hud-label tabular-nums">
          {String(sessions.length).padStart(2, "0")} open
        </span>
      </div>
      {/* The list scrolls on its own, so a long one never pushes the controls below out of reach. */}
      <ul className="session-list m-0 flex min-h-0 shrink list-none flex-col gap-1 overflow-y-auto p-0">
        {sessions.map(({ sessionId, label, current }, index) => {
          const keys = rowKeys(index);
          const hint = keys && <Hint keys={keysLabel(keys)} />;
          return current || !sessionId ? (
            <li key={sessionId ?? "new"} aria-current="true">
              <button
                type="button"
                aria-keyshortcuts={keys && ariaKeys(keys)}
                onClick={onShowSession}
                className="session-item w-full truncate"
              >
                {label}
                {hint}
              </button>
            </li>
          ) : (
            <li key={sessionId}>
              <button
                type="button"
                disabled={!onSelectSession}
                aria-keyshortcuts={keys && ariaKeys(keys)}
                onClick={() => onSelectSession?.(sessionId)}
                className="session-item w-full truncate"
              >
                {label}
                {hint}
              </button>
            </li>
          );
        })}
      </ul>
      <div className="grid flex-none grid-cols-2 gap-2">
        <button
          type="button"
          disabled={!onNewSession}
          aria-keyshortcuts={ariaKeys("N")}
          onClick={onNewSession}
          className="hud-button"
        >
          New session
          <Hint keys={keysLabel("N")} />
        </button>
        <button type="button" disabled={!onCloseSession} onClick={onCloseSession} className="hud-button">
          Close session
        </button>
      </div>
      <p className="m-0 flex-none text-xs text-muted">Closed sessions are in the Audit.</p>
      <div className="grid flex-none grid-cols-2 gap-2">
        <button
          type="button"
          aria-pressed={mailOpen}
          aria-keyshortcuts={ariaKeys("M", true)}
          onClick={onToggleMail}
          className="hud-button"
        >
          Mail
          <Hint keys={keysLabel("M", true)} />
        </button>
        <button
          type="button"
          aria-pressed={calendarOpen}
          aria-keyshortcuts={ariaKeys("C", true)}
          onClick={onToggleCalendar}
          className="hud-button"
        >
          Calendar
          <Hint keys={keysLabel("C", true)} />
        </button>
      </div>
      <div className="flex flex-none flex-col gap-2">
        <h2 className="hud-label m-0">Records</h2>
        <div className="grid grid-cols-2 gap-2">
          <button
            type="button"
            aria-pressed={notebookOpen}
            aria-keyshortcuts={ariaKeys("N", true)}
            onClick={onToggleNotebook}
            className="hud-button"
          >
            Notebook
            <Hint keys={keysLabel("N", true)} />
          </button>
          <button type="button" aria-pressed={auditOpen} onClick={onToggleAudit} className="hud-button">
            Audit
          </button>
          <button type="button" aria-pressed={privacyOpen} onClick={onTogglePrivacy} className="hud-button">
            Privacy Status
          </button>
          <button type="button" aria-pressed={eraseOpen} onClick={onToggleErase} className="hud-button">
            Erase
          </button>
        </div>
      </div>
      {viewError && (
        <p role="alert" className="m-0 flex-none text-sm break-words text-danger">
          {viewError}
        </p>
      )}
      <button type="button" onClick={onStartOnboarding} className="hud-button flex-none">
        Start onboarding
      </button>
      <dl className="readout m-0 mt-auto grid flex-none grid-cols-[auto_1fr] gap-x-3 gap-y-1">
        <dt>Storage</dt>
        <dd className={persistence === "granted" ? "" : "text-pending"}>{persistence === "granted" ? "Persisted" : "Not persisted"}</dd>
        <dt>Pending</dt>
        <dd className={pendingCount > 0 ? "text-pending" : ""}>{pendingCount}</dd>
      </dl>
      <div className="flex flex-none flex-col items-start gap-1 border-t border-line-soft pt-2">
        <NameControl onRename={onRenameAssistant} />
        <ModelControl models={models} onList={onListModels} onSwitch={onSwitchModel} openUp />
      </div>
    </nav>
  );
}
