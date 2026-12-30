/**
 * What the Sessions panel lists, pulled out of SessionsPanel.tsx so it is
 * testable without rendering React.
 */

import type { SessionId, SessionSummary } from "../capture/port";
import { formatClock } from "./Transcript";

export interface SessionListItem {
  /** Absent for a new session the backend has not minted yet. */
  sessionId?: SessionId;
  label: string;
  current: boolean;
  /** When the Session opened; absent for a new one, and for an untitled one, whose label already holds the time. */
  openedAt?: string;
  /** Quiet for a day, or settled by the user: listed below the active ones. */
  settled: boolean;
  /** The current Session before the backend lists it (nothing said in it yet): there is nothing to settle. */
  fresh?: true;
}

export const SETTLE_AFTER_MS = 24 * 60 * 60 * 1000;

/** The user's Settle or Unsettle of a Session. It holds until the Session's last activity moves on. */
export interface SettleChoice {
  lastActivityAt: string;
  settled: boolean;
}

export type SettleChoices = Record<SessionId, SettleChoice>;

export interface Settling {
  now: number;
  /** Sessions that are replying or have an Approval waiting: never settled. */
  busy: ReadonlySet<SessionId>;
  choices: SettleChoices;
}

function isSettled(session: SessionSummary, { now, busy, choices }: Settling): boolean {
  if (busy.has(session.sessionId)) return false;
  const choice = choices[session.sessionId];
  if (choice?.lastActivityAt === session.lastActivityAt) return choice.settled;
  return now - Date.parse(session.lastActivityAt) >= SETTLE_AFTER_MS;
}

/** The title Extraction gave the Session; until it has one, the Thread (or "Session") and the time [at]. */
export function sessionLabel(session: { title?: string; thread?: string }, at: string): string {
  return session.title ?? `${session.thread ?? "Session"} ${formatClock(at)}`;
}

/**
 * The open Sessions, the active ones before the settled ones, each in the
 * backend's order (newest first). Closed ones are in the Audit. The current
 * Session is always listed: one the backend leaves out, because the user has
 * not said anything in it yet, comes first as new.
 */
export function sessionList(sessions: SessionSummary[], current: SessionId | undefined, settling: Settling): SessionListItem[] {
  const open = sessions
    .filter((session) => session.closedAt === undefined)
    .map((session) => ({
      sessionId: session.sessionId,
      label: sessionLabel(session, session.openedAt),
      current: session.sessionId === current,
      openedAt: session.title === undefined ? undefined : session.openedAt,
      settled: isSettled(session, settling),
    }));
  const listed = [...open.filter((item) => !item.settled), ...open.filter((item) => item.settled)];
  return open.some((item) => item.current)
    ? listed
    : [{ sessionId: current, label: "New session", current: true, settled: false, fresh: true }, ...listed];
}

const SETTLE_CHOICES_KEY = "settled-sessions";

// ponytail: choices for closed or long-revived Sessions stay behind; prune when the map outgrows a glance.
export function loadSettleChoices(): SettleChoices {
  try {
    const choices: unknown = JSON.parse(localStorage.getItem(SETTLE_CHOICES_KEY) ?? "{}");
    return choices && typeof choices === "object" ? (choices as SettleChoices) : {};
  } catch {
    return {};
  }
}

export function saveSettleChoices(choices: SettleChoices) {
  try {
    localStorage.setItem(SETTLE_CHOICES_KEY, JSON.stringify(choices));
  } catch {
    // Storage throws in some private windows; the choice then lasts until a reload.
  }
}

const LAST_SESSION_KEY = "last-session";

/**
 * The Session on screen when the app last showed one, so a cold open (a home
 * screen PWA relaunch) returns to it. Only the id is kept on the device.
 */
export function loadLastSession(): SessionId | undefined {
  try {
    return localStorage.getItem(LAST_SESSION_KEY) ?? undefined;
  } catch {
    return undefined;
  }
}

/** After Erase Everything (ADR 0041): the Session it named is gone, so a cold open starts a new one. */
export function forgetLastSession() {
  try {
    localStorage.removeItem(LAST_SESSION_KEY);
  } catch {
    // Storage throws in some private windows; nothing was kept there then.
  }
}

export function saveLastSession(id: SessionId) {
  try {
    localStorage.setItem(LAST_SESSION_KEY, id);
  } catch {
    // Storage throws in some private windows; a cold open then starts a new Session.
  }
}
