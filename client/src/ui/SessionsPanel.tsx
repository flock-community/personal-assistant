import { useContext, useId, useState } from "react";
import type { SessionId } from "../capture/port";
import { Icon, type IconName } from "./Icon";
import { formatClock } from "./Transcript";
import type { SessionListItem } from "./sessions";
import { ariaKeys, goLabel, keysLabel, ShortcutHints, useDesktop, type GoView } from "./shortcuts";

/** The keys of a control, while the user holds ⌘ (useModifierHints). */
function Hint({ keys, inline = false }: { keys: string; inline?: boolean }) {
  if (!useContext(ShortcutHints)) return null;
  return (
    <kbd aria-hidden="true" className={`shortcut-hint${inline ? " shortcut-hint-inline" : ""}`}>
      {keys}
    </kbd>
  );
}

/**
 * The keys of a view row: from md up always, quiet, as the palette shows them; while the user holds ⌘ in the desktop
 * app, the accent hint of every control. The browser keeps most ⌘ keys to itself, so there a row shows its G sequence.
 */
function NavKeys({ keys }: { keys: string }) {
  if (useContext(ShortcutHints)) return <Hint keys={keys} />;
  return (
    <kbd aria-hidden="true" className="palette-keys nav-keys hidden md:inline">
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

/**
 * A row of the view list: an icon and the name of the view it opens. On the open view it does nothing. [keys] is its
 * Mod shortcut, given where the page receives it; [go] its G sequence, shown when it has no [keys].
 */
function NavRow({
  icon,
  label,
  count = 0,
  current,
  keys,
  go,
  closes,
  onClick,
  className = "",
}: {
  icon?: IconName;
  label: string;
  /** How many things wait in the view, shown after its name. */
  count?: number;
  current?: boolean;
  keys?: { key: string; shift?: boolean };
  go?: GoView;
  /** A click while the view is open closes it. */
  closes?: boolean;
  onClick: () => void;
  className?: string;
}) {
  const shown = keys ? keysLabel(keys.key, keys.shift) : go && goLabel(go);
  return (
    <button
      type="button"
      aria-current={current ? "page" : undefined}
      aria-keyshortcuts={keys && ariaKeys(keys.key, keys.shift)}
      onClick={() => (closes || !current) && onClick()}
      className={`nav-row ${className}`}
    >
      {icon && <Icon name={icon} />}
      <span className="min-w-0 flex-1 truncate">{label}</span>
      {count > 0 && <span className="session-meta text-accent">{count} open</span>}
      {shown && <NavKeys keys={shown} />}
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

/** The Sessions view: the views and the open Sessions with the current one marked. Closed ones are in the Audit; the model is on the Settings page. */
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
  onDeleteSession,
  onSettleSession,
  onToggleMail,
  mailOpen,
  onToggleTasks,
  tasksOpen,
  onToggleCalendar,
  calendarOpen,
  onToggleScheduled,
  scheduledOpen = false,
  onToggleDecisions,
  decisionsOpen = false,
  decisionsWaiting = 0,
  onToggleAgents,
  agentsOpen = false,
  onToggleNotebook,
  notebookOpen,
  onToggleAudit,
  auditOpen,
  onTogglePrivacy,
  privacyOpen,
  onToggleErase,
  eraseOpen,
  onToggleFeatures,
  featuresOpen,
  onToggleSettings,
  settingsOpen,
  chatShown = true,
  closingSession,
  id,
  viewError,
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
  onDeleteSession?: (sessionId: SessionId) => void;
  /** Moves a Session into the Settled group, or back out of it. */
  onSettleSession: (sessionId: SessionId, settled: boolean) => void;
  onToggleMail: () => void;
  mailOpen: boolean;
  onToggleTasks: () => void;
  tasksOpen: boolean;
  onToggleCalendar: () => void;
  calendarOpen: boolean;
  /** Only while the Scheduled tasks Feature is on (ADR 0080): off, the menu has no row for it. */
  onToggleScheduled?: () => void;
  scheduledOpen?: boolean;
  /** Only while the chief of staff is on (ADR 0102): off, the menu has no row for it. */
  onToggleDecisions?: () => void;
  decisionsOpen?: boolean;
  /** How many decisions wait for the user. */
  decisionsWaiting?: number;
  /** Only while the Agents Feature is on (ADR 0103). */
  onToggleAgents?: () => void;
  agentsOpen?: boolean;
  onToggleNotebook: () => void;
  notebookOpen: boolean;
  onToggleAudit: () => void;
  auditOpen: boolean;
  onTogglePrivacy: () => void;
  privacyOpen: boolean;
  onToggleErase: () => void;
  eraseOpen: boolean;
  onToggleFeatures: () => void;
  featuresOpen: boolean;
  onToggleSettings: () => void;
  settingsOpen: boolean;
  /** Whether the transcript is on screen: the current Session's row is marked only then, and leads back to it otherwise. */
  chatShown?: boolean;
  /** A Session the user closed, while its Undo stands: its row leaves. */
  closingSession?: SessionId;
  id?: string;
  /** Why the Notebook or Audit the user asked for did not open. */
  viewError?: string;
  className?: string;
}) {
  const desktop = useDesktop();
  const [recordsOpen, setRecordsOpen] = useState(() => loadOpen(RECORDS_OPEN_KEY));
  const recordsId = useId();
  // An open Audit, Privacy or Erase keeps the group expanded, so its toggle stays in reach.
  const recordsShown = recordsOpen || auditOpen || privacyOpen || eraseOpen;
  /** The settled row whose Delete was pressed once and waits for the second press. */
  const [deleting, setDeleting] = useState<SessionId | undefined>(undefined);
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

  function row({ sessionId, label, current, openedAt, settled, fresh }: SessionListItem, keys?: string) {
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
    // Any listed Session settles, the one on screen too; not while it replies or waits on an Approval, which keeps it active.
    const settle = sessionId && !fresh && !replying && !waiting && (
      <button
        type="button"
        onClick={() => onSettleSession(sessionId, !settled)}
        aria-label={`${settled ? "Move out of Settled" : "Move to Settled"}: ${label}`}
        title={settled ? "Move out of Settled" : "Move to Settled"}
        className={`session-close session-settle${settled ? " text-accent" : ""}`}
      >
        <Icon name="check" />
        <span aria-hidden="true" className="session-action-label">
          {settled ? "Unsettle" : "Settle"}
        </span>
      </button>
    );
    // Only a settled Session is deleted, and only on a second press.
    const armed = sessionId !== undefined && sessionId === deleting;
    const remove = settle && settled && (
      <button
        type="button"
        aria-label={`${armed ? "Confirm delete" : "Delete"}: ${label}`}
        title={armed ? "Press again to delete" : "Delete"}
        disabled={!onDeleteSession}
        data-armed={armed || undefined}
        onBlur={() => setDeleting(undefined)}
        onClick={() => {
          if (!armed) return setDeleting(sessionId);
          setDeleting(undefined);
          onDeleteSession?.(sessionId);
        }}
        className="session-close"
      >
        {armed ? "Delete?" : <Icon name="trash" />}
        {!armed && (
          <span aria-hidden="true" className="session-action-label">
            Delete
          </span>
        )}
      </button>
    );
    return current || !sessionId ? (
      <li key={sessionId ?? "new"} aria-current="true" data-behind={chatShown ? undefined : ""} className="relative">
        <button type="button" aria-keyshortcuts={keys && desktop ? ariaKeys(keys) : undefined} onClick={onShowSession} className="session-item w-full">
          <span className="min-w-0 flex-1 truncate">{label}</span>
          {state}
          {hint}
        </button>
        {settle}
        {remove}
      </li>
    ) : (
      <li
        key={sessionId}
        data-closing={sessionId === closingSession || undefined}
        inert={sessionId === closingSession}
        className="relative"
      >
        <button
          type="button"
          disabled={!onSelectSession}
          aria-keyshortcuts={keys && desktop ? ariaKeys(keys) : undefined}
          onClick={() => onSelectSession?.(sessionId)}
          className="session-item w-full"
        >
          <span className="min-w-0 flex-1 truncate">{label}</span>
          {state}
          {hint}
        </button>
        {settle}
        {remove}
      </li>
    );
  }

  return (
    <nav id={id} aria-label="Sessions" className={`hud-rail flex-col px-2 pt-2 text-sm ${className}`}>
      <div className="flex flex-none flex-col">
        <button
          type="button"
          disabled={!onNewSession}
          aria-keyshortcuts={desktop ? ariaKeys("N") : undefined}
          onClick={onNewSession}
          className="nav-row nav-row-accent"
        >
          <Icon name="plus" />
          <span className="min-w-0 flex-1 truncate">New session</span>
          {desktop && <NavKeys keys={keysLabel("N")} />}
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
        <NavRow icon="mail" label="Mail" current={mailOpen} keys={desktop ? { key: "M", shift: true } : undefined} go="mail" onClick={onToggleMail} />
        <NavRow icon="tasks" label="Tasks" current={tasksOpen} keys={desktop ? { key: "T", shift: true } : undefined} go="tasks" onClick={onToggleTasks} />
        <NavRow icon="calendar" label="Calendar" current={calendarOpen} keys={desktop ? { key: "C", shift: true } : undefined} go="calendar" onClick={onToggleCalendar} />
        {onToggleDecisions && (
          <NavRow icon="decide" label="Decisions" count={decisionsWaiting} current={decisionsOpen} go="decisions" onClick={onToggleDecisions} />
        )}
        {onToggleScheduled && (
          <NavRow icon="alarm" label="Scheduled tasks" current={scheduledOpen} go="scheduled" onClick={onToggleScheduled} />
        )}
        {onToggleAgents && <NavRow icon="agents" label="Agents" current={agentsOpen} go="agents" onClick={onToggleAgents} />}
        <NavRow icon="notebook" label="Notebook" current={notebookOpen} keys={desktop ? { key: "N", shift: true } : undefined} go="notebook" onClick={onToggleNotebook} />
        <button type="button" aria-expanded={recordsShown} aria-controls={recordsId} onClick={toggleRecords} className="nav-row">
          <Icon name="records" />
          <span className="min-w-0 flex-1 truncate">Records</span>
          <Icon name="chevron" className={`nav-chevron h-4 w-4 text-muted ${recordsShown ? "" : "-rotate-90"}`} />
        </button>
        {recordsShown && (
          <div id={recordsId} className="flex flex-col">
            <NavRow label="Audit" current={auditOpen} go="audit" onClick={onToggleAudit} className="nav-row-sub" />
            <NavRow label="Privacy" current={privacyOpen} go="privacy" onClick={onTogglePrivacy} className="nav-row-sub" />
            <NavRow label="Erase" current={eraseOpen} onClick={onToggleErase} className="nav-row-sub" />
          </div>
        )}
        {viewError && (
          <p role="alert" className="m-0 px-2.5 py-1 text-sm break-words text-danger">
            {viewError}
          </p>
        )}
      </div>
      <div className="mt-2 flex flex-none items-baseline justify-between gap-2 border-t border-line px-2.5 pt-3 pb-1.5">
        <h2 className="hud-label m-0 text-accent">Sessions</h2>
        <span aria-hidden="true" className="text-xs text-muted tabular-nums">
          {active.length} open
        </span>
      </div>
      <ul className="session-list m-0 flex grow list-none flex-col gap-0.5 p-0">
        {active.map((item, index) => row(item, rowKeys(index)))}
      </ul>
      {settled.length > 0 && (
        <div className="settled-group flex flex-col gap-0.5 border-t border-line pt-1">
          <button type="button" aria-expanded={settledOpen} aria-controls={settledId} onClick={toggleSettled} className="nav-row">
            <span className="min-w-0 flex-1 truncate">Settled</span>
            <span className="session-meta text-muted">{settled.length}</span>
            <Icon name="chevron" className={`nav-chevron h-4 w-4 text-muted ${settledOpen ? "" : "-rotate-90"}`} />
          </button>
          <ul id={settledId} className="m-0 flex list-none flex-col gap-0.5 p-0">
            {settledShown.map((item) => row(item))}
          </ul>
          {settledHidden > 0 && (
            <button type="button" onClick={() => setAllSettledShown(true)} className="nav-link self-start px-2.5 py-1 text-xs">
              Show {settledHidden} more
            </button>
          )}
        </div>
      )}
      <p className="m-0 flex-none px-2.5 pt-3 pb-3 text-xs text-muted">Deleted sessions stay in the Audit.</p>
      <div className="flex flex-none flex-col border-t border-line py-1">
        <NavRow icon="features" label="Features" current={featuresOpen} go="features" onClick={onToggleFeatures} />
        <NavRow
          icon="settings"
          label="Settings"
          current={settingsOpen}
          keys={desktop ? { key: "," } : undefined}
          go="settings"
          closes
          onClick={onToggleSettings}
        />
      </div>
    </nav>
  );
}
