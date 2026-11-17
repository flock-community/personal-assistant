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
}

/** The title Extraction gave the Session; until it has one, the Thread (or "Session") and the time [at]. */
export function sessionLabel(session: { title?: string; thread?: string }, at: string): string {
  return session.title ?? `${session.thread ?? "Session"} ${formatClock(at)}`;
}

/**
 * The open Sessions, in the backend's order (newest first). Closed ones are in
 * the Audit. The current Session is always listed: one the backend leaves
 * out, because the user has not said anything in it yet, comes first as new.
 */
export function sessionList(sessions: SessionSummary[], current: SessionId | undefined): SessionListItem[] {
  const open = sessions
    .filter((session) => session.closedAt === undefined)
    .map((session) => ({
      sessionId: session.sessionId,
      label: sessionLabel(session, session.openedAt),
      current: session.sessionId === current,
      openedAt: session.title === undefined ? undefined : session.openedAt,
    }));
  return open.some((item) => item.current) ? open : [{ sessionId: current, label: "New session", current: true }, ...open];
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
