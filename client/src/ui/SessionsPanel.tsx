import { useContext, useId, useState } from "react";
import type { ModelList, SessionId } from "../capture/port";
import { Icon, type IconName } from "./Icon";
import { ModelControl } from "./ModelControl";
import { formatClock } from "./Transcript";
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

const RECORDS_OPEN_KEY = "records-open";
const SETTLED_OPEN_KEY = "settled-open";
const SETTLED_SHOWN = 3;

function loadOpen(key: string): boolean {
  try {
    return localStorage.getItem(key) === "true";
  } catch {
    return false;
  }
}

function saveOpen(key: string, open: boolean) {
  try {
    localStorage.setItem(key, String(open));
  } catch {
    // Storage throws in some private windows; the group then opens collapsed next time.
  }
}

/** A row of the view list: an icon, the name, and the pressed state of the view it toggles. */
function NavRow({
  icon,
  label,
  pressed,
  keys,
  onClick,
  className = "",
}: {
  icon?: IconName;
  label: string;
  pressed?: boolean;
  keys?: { key: string; shift?: boolean };
  onClick: () => void;
  className?: string;
}) {
  return (
    <button
      type="button"
      aria-pressed={pressed}
      aria-keyshortcuts={keys && ariaKeys(keys.key, keys.shift)}
      onClick={onClick}
      className={`nav-row ${className}`}
    >
      {icon && <Icon name={icon} />}
      <span className="min-w-0 flex-1 truncate">{label}</span>
      {keys && <Hint keys={keysLabel(keys.key, keys.shift)} />}
    </button>
  );
}

/** What a row shows after its label: the Session's state, or the time it opened. */
function RowState({ replying, waiting, openedAt, hinted }: { replying: boolean; waiting: boolean; openedAt?: string; hinted: boolean }) {
  // The ⌘ hint takes this spot while the user holds ⌘.
  const hintShown = useContext(ShortcutHints) && hinted;
  const text = waiting ? "approval" : replying ? "replying" : openedAt && formatClock(openedAt);
  if (!text || hintShown) return null;
  return (
    <span className={`session-meta ${waiting ? "text-warn" : replying ? "text-accent" : ""}`}>
      <span className="sr-only">, </span>
      {text}
    </span>
  );
}

/** The Sessions view: the views, the open Sessions with the current one marked, and the model. Closed ones are in the Audit. */
export function SessionsPanel({
  sessions,
  replyingSession,
  waitingSessions,
  onShowSession,
  onSelectSession,
  onNewSession,
  onRecordVoiceNote,
  voiceNotesNeedUser = 0,
  onOpenPalette,
  models,
  onListModels,
  onSwitchModel,
  onCloseSession,
  onSettleSession,
  onToggleMail,
  mailOpen,
  onToggleTasks,
  tasksOpen,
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
  /** The Session a reply is being written in. */
  replyingSession?: SessionId;
  /** Sessions with an Approval that waits for the user. */
  waitingSessions: ReadonlySet<SessionId>;
  /** Shows the current session in place of the Notebook or Audit, so the next message goes to it without a page. */
  onShowSession: () => void;
  /** Absent while captures are pending: they belong to the Session on screen. */
  onSelectSession?: (sessionId: SessionId) => void;
  /** Absent while captures are pending, as [onSelectSession]. */
  onNewSession?: () => void;
  /** In the Android app only (ADR 0044): a voice note, which the backend answers in a Session of its own. */
  onRecordVoiceNote?: () => void;
  /** How many voice notes wait on the phone for the user: refused by the laptop, or not transcribed by the phone. */
  voiceNotesNeedUser?: number;
  /** Opens the ⌘K palette, which searches the Sessions and the actions. */
  onOpenPalette: () => void;
  /** Absent while the session cannot be closed: nothing sent yet, or captures still pending. */
  onCloseSession?: () => void;
  /** Moves a Session that is not on screen into the Settled group, or back out of it. */
  onSettleSession: (sessionId: SessionId, settled: boolean) => void;
  onToggleMail: () => void;
  mailOpen: boolean;
  onToggleTasks: () => void;
  tasksOpen: boolean;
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
  models?: ModelList;
  onListModels: () => Promise<unknown>;
  onSwitchModel: (name: string) => Promise<unknown>;
  className?: string;
}) {
  const [recordsOpen, setRecordsOpen] = useState(() => loadOpen(RECORDS_OPEN_KEY));
  const recordsId = useId();
  // An open Audit, Privacy Status or Erase keeps the group expanded, so its toggle stays in reach.
  const recordsShown = recordsOpen || auditOpen || privacyOpen || eraseOpen;
  const [settledOpen, setSettledOpen] = useState(() => loadOpen(SETTLED_OPEN_KEY));
  const [allSettledShown, setAllSettledShown] = useState(false);
  const settledId = useId();

  function toggleRecords() {
    setRecordsOpen(!recordsOpen);
    saveOpen(RECORDS_OPEN_KEY, !recordsOpen);
  }

  function toggleSettled() {
    setSettledOpen(!settledOpen);
    setAllSettledShown(false);
    saveOpen(SETTLED_OPEN_KEY, !settledOpen);
  }

  const active = sessions.filter((item) => !item.settled);
  const settled = sessions.filter((item) => item.settled);
  // The current Session is listed even while the group is collapsed.
  const settledShown = settled.filter(
    (item, index) => item.current || (settledOpen && (allSettledShown || index < SETTLED_SHOWN)),
  );
  const settledHidden = settledOpen ? settled.length - settledShown.length : 0;

  function row({ sessionId, label, current, openedAt, settled }: SessionListItem, keys?: string) {
    const replying = sessionId !== undefined && sessionId === replyingSession;
    const waiting = sessionId !== undefined && waitingSessions.has(sessionId);
    const state = (
      <RowState
        replying={replying}
        waiting={waiting}
        openedAt={openedAt}
        hinted={keys !== undefined}
      />
    );
    const hint = keys && <Hint keys={keysLabel(keys)} />;
    return current || !sessionId ? (
      <li key={sessionId ?? "new"} aria-current="true" className="relative">
        <button type="button" aria-keyshortcuts={keys && ariaKeys(keys)} onClick={onShowSession} className="session-item w-full">
          <span className="min-w-0 flex-1 truncate">{label}</span>
          {state}
          {hint}
        </button>
        <button
          type="button"
          aria-label="Close session"
          title="Close session"
          disabled={!onCloseSession}
          onClick={onCloseSession}
          className="session-close"
        >
          <Icon name="close" />
        </button>
      </li>
    ) : (
      <li key={sessionId} className="relative">
        <button
          type="button"
          disabled={!onSelectSession}
          aria-keyshortcuts={keys && ariaKeys(keys)}
          onClick={() => onSelectSession?.(sessionId)}
          className="session-item w-full"
        >
          <span className="min-w-0 flex-1 truncate">{label}</span>
          {state}
          {hint}
        </button>
        {!replying && !waiting && (
          <button
            type="button"
            aria-label={settled ? "Unsettle" : "Settle"}
            title={settled ? "Move back to active" : "Settle"}
            onClick={() => onSettleSession(sessionId, !settled)}
            className="session-close session-settle"
          >
            <Icon name={settled ? "unsettle" : "settle"} />
          </button>
        )}
      </li>
    );
  }

  return (
    <nav aria-label="Sessions" className={`hud-rail flex-col px-2 pt-2 text-sm ${className}`}>
      <div className="flex flex-none flex-col">
        <button
          type="button"
          disabled={!onNewSession}
          aria-keyshortcuts={ariaKeys("N")}
          onClick={onNewSession}
          className="nav-row nav-row-accent"
        >
          <Icon name="plus" />
          <span className="min-w-0 flex-1 truncate">New session</span>
          <Hint keys={keysLabel("N")} />
        </button>
        {onRecordVoiceNote && (
          <button type="button" aria-label="New session from a voice note" onClick={onRecordVoiceNote} className="nav-row">
            <Icon name="microphone" />
            <span className="min-w-0 flex-1 truncate">Voice note</span>
            {voiceNotesNeedUser > 0 && (
              <span className="session-meta text-danger" title="On the Voice notes tab">
                {voiceNotesNeedUser} {voiceNotesNeedUser === 1 ? "needs" : "need"} you
              </span>
            )}
          </button>
        )}
        <NavRow icon="search" label="Search" keys={{ key: "K" }} onClick={onOpenPalette} />
        <NavRow icon="mail" label="Mail" pressed={mailOpen} keys={{ key: "M", shift: true }} onClick={onToggleMail} />
        <NavRow icon="tasks" label="Tasks" pressed={tasksOpen} onClick={onToggleTasks} />
        <NavRow icon="calendar" label="Calendar" pressed={calendarOpen} keys={{ key: "C", shift: true }} onClick={onToggleCalendar} />
        <NavRow icon="notebook" label="Notebook" pressed={notebookOpen} keys={{ key: "N", shift: true }} onClick={onToggleNotebook} />
        <button type="button" aria-expanded={recordsShown} aria-controls={recordsId} onClick={toggleRecords} className="nav-row">
          <Icon name="records" />
          <span className="min-w-0 flex-1 truncate">Records</span>
          <Icon name="chevron" className={`h-4 w-4 text-muted transition-transform ${recordsShown ? "" : "-rotate-90"}`} />
        </button>
        {recordsShown && (
          <div id={recordsId} className="flex flex-col">
            <NavRow label="Audit" pressed={auditOpen} onClick={onToggleAudit} className="nav-row-sub" />
            <NavRow label="Privacy Status" pressed={privacyOpen} onClick={onTogglePrivacy} className="nav-row-sub" />
            <NavRow label="Erase" pressed={eraseOpen} onClick={onToggleErase} className="nav-row-sub" />
          </div>
        )}
        {viewError && (
          <p role="alert" className="m-0 px-2.5 py-1 text-sm break-words text-danger">
            {viewError}
          </p>
        )}
      </div>
      <div className="mt-2 flex flex-none items-baseline justify-between gap-2 border-t border-line-soft px-2.5 pt-3 pb-1.5">
        <h2 className="hud-label m-0 text-accent">Sessions</h2>
        <span aria-hidden="true" className="hud-label tabular-nums">
          {String(active.length).padStart(2, "0")} open
        </span>
      </div>
      {/* The list scrolls on its own, so a long one never pushes the controls below out of reach. */}
      <ul className="session-list m-0 flex list-none flex-col gap-0.5 p-0">
        {active.map((item, index) => row(item, rowKeys(index)))}
        {settled.length > 0 && (
          <li className="mt-2 flex flex-col gap-0.5">
            <button type="button" aria-expanded={settledOpen} aria-controls={settledId} onClick={toggleSettled} className="nav-row">
              <span className="min-w-0 flex-1 truncate">Settled</span>
              <span className="session-meta text-muted">{settled.length}</span>
              <Icon name="chevron" className={`h-4 w-4 text-muted transition-transform ${settledOpen ? "" : "-rotate-90"}`} />
            </button>
            <ul id={settledId} className="m-0 flex list-none flex-col gap-0.5 p-0">
              {settledShown.map((item) => row(item))}
            </ul>
            {settledHidden > 0 && (
              <button type="button" onClick={() => setAllSettledShown(true)} className="nav-link self-start px-2.5 py-1 text-xs">
                Show {settledHidden} more
              </button>
            )}
          </li>
        )}
      </ul>
      <div className="flex flex-none flex-col items-start px-2.5 pt-2 pb-3 text-xs text-muted">
        <p className="m-0 py-1">Closed sessions are in the Audit.</p>
        <button type="button" onClick={onStartOnboarding} className="nav-link">
          Start onboarding
        </button>
      </div>
      <div className="mt-auto flex flex-none items-center border-t border-line-soft py-1">
        <ModelControl models={models} onList={onListModels} onSwitch={onSwitchModel} openUp />
      </div>
    </nav>
  );
}
