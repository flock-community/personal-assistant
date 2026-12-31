import { useEffect, useRef, useState } from "react";
import { BackendRejected, Unreachable, type Chore, type SessionId, type Transport } from "../capture/port";
import { pollWhile } from "./runView";

/** Where a Chore stands, as its card says it (ADR 0100). */
export function choreStatus(chore: Pick<Chore, "state" | "read" | "toRead" | "now" | "waiting">): string {
  const read = `Read ${chore.read} of ${chore.toRead}.`;
  switch (chore.state) {
    case "WAITING":
    case "WORKING":
      return [chore.toRead > 0 && read, chore.waiting ? `${chore.waiting}.` : chore.now && `Now: ${chore.now}.`]
        .filter(Boolean)
        .join(" ");
    case "FINISHED":
      return `Finished. ${read}`;
    case "STOPPED":
      return `Stopped. ${read}`;
    case "LIMIT":
      return `Stopped reading after 30 minutes of work. ${read}`;
    case "FAILED":
      return `Could not finish. ${read}`;
  }
}

const REFUSED: Record<string, string> = {
  "chore-off": "Look into this is switched off on the Features page.",
  "invalid-fields": "It did not start. Keep the question under 1000 characters and tick places that are still connected.",
  "session-closed": "This Session is closed. Ask it in a new one.",
};

/** Why the backend did not start or stop a Chore, by the code of its answer. */
export function choreRefusal(error: BackendRejected): string {
  return REFUSED[error.code] ?? error.message;
}

/** Whether a Chore goes on, or ended with an answer that is not on screen yet. */
export function unsettled(chores: Chore[], shown: ReadonlySet<string>): boolean {
  return chores.some((chore) => !chore.endedAt || !shown.has(chore.replyId));
}

/**
 * The Chores of the Session on screen, read again while one goes on. [refreshSession] fetches the answer of one that
 * ended, until it is among the Messages [shown].
 */
export function useChores(
  transport: Pick<Transport, "listChores">,
  sessionId: SessionId | undefined,
  shown: ReadonlySet<string>,
  refreshSession: () => Promise<void>,
) {
  const [held, setHeld] = useState<{ sessionId: SessionId; chores: Chore[] }>();
  const chores = held && held.sessionId === sessionId ? held.chores : [];
  const latest = useRef({ shown, refreshSession });
  useEffect(() => {
    latest.current = { shown, refreshSession };
  });

  async function read(id: SessionId, current: () => boolean): Promise<void> {
    try {
      const found = await transport.listChores(id);
      if (!current()) return;
      setHeld({ sessionId: id, chores: found });
      const { shown, refreshSession } = latest.current;
      if (found.some((chore) => chore.endedAt && !shown.has(chore.replyId))) await refreshSession();
    } catch (error) {
      // A backend from before Chores rejects the request; the Session then shows none.
      if (!(error instanceof Unreachable || error instanceof BackendRejected)) throw error;
    }
  }

  useEffect(() => {
    if (!sessionId) return;
    let current = true;
    void read(sessionId, () => current);
    return () => {
      current = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [sessionId]);

  const polling = unsettled(chores, shown);
  useEffect(() => {
    if (!sessionId || !polling) return;
    let current = true;
    const stop = pollWhile(async () => {
      if (document.visibilityState === "visible") await read(sessionId, () => current);
      return true;
    });
    return () => {
      current = false;
      stop();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [sessionId, polling]);

  /** Puts a Chore that was started or stopped in the list, in place of the one with its id. */
  function put(chore: Chore) {
    setHeld((current) => {
      const before = current?.sessionId === chore.sessionId ? current.chores : [];
      const known = before.some((each) => each.id === chore.id);
      return { sessionId: chore.sessionId, chores: known ? before.map((each) => (each.id === chore.id ? chore : each)) : [...before, chore] };
    });
  }
  return { chores, put };
}
