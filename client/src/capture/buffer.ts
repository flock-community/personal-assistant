/**
 * The Capture Buffer (ADR-0010). Every utterance is written to IndexedDB
 * before the call that captured it returns; a capture leaves the buffer only
 * once `ack()` names its messageId. Foundation.
 */

import { openDB, type DBSchema, type IDBPDatabase } from "idb";
import type { Capture, ClientGroupRef, MessageId, SessionId } from "./port";

interface Schema extends DBSchema {
  pending: {
    key: MessageId;
    value: Capture;
    indexes: { authoredAt: string };
  };
  meta: {
    key: string;
    value: unknown;
  };
}

const PENDING_STORE = "pending";
const META_STORE = "meta";
const CURRENT_SESSION_KEY = "currentSession";

/** Threat model requirement 3: the buffer is bounded. */
export const BUFFER_LIMIT = 1000;

/** Thrown instead of writing a capture past BUFFER_LIMIT. Nothing held is dropped. */
export class BufferFull extends Error {}

export interface CaptureOptions {
  /** Injected so authoredAt is testable without a real clock. */
  now: () => string;
  /** Injected so the minted id is testable; defaults to crypto.randomUUID. */
  mintId?: () => MessageId;
  sessionId?: SessionId;
  clientGroupRef?: ClientGroupRef;
}

/** The `currentSession` pointer (build-decisions.md §11): the only other thing IndexedDB holds. */
export type SessionPointer = { sessionId: SessionId } | { clientGroupRef: ClientGroupRef };

export class CaptureBuffer {
  private constructor(private readonly db: IDBPDatabase<Schema>) {}

  static async open(name = "capture-buffer"): Promise<CaptureBuffer> {
    const db = await openDB<Schema>(name, 1, {
      upgrade(db) {
        const pending = db.createObjectStore(PENDING_STORE, { keyPath: "messageId" });
        pending.createIndex("authoredAt", "authoredAt");
        db.createObjectStore(META_STORE);
      },
    });
    return new CaptureBuffer(db);
  }

  async capture(text: string, options: CaptureOptions): Promise<Capture> {
    const mint = options.mintId ?? (() => crypto.randomUUID());
    const capture: Capture = {
      messageId: mint(),
      authoredAt: options.now(),
      text,
      sessionId: options.sessionId,
      clientGroupRef: options.clientGroupRef,
    };
    const tx = this.db.transaction(PENDING_STORE, "readwrite");
    if ((await tx.store.count()) >= BUFFER_LIMIT) {
      throw new BufferFull();
    }
    await tx.store.put(capture);
    await tx.done;
    return capture;
  }

  async pending(): Promise<Capture[]> {
    return this.db.getAllFromIndex(PENDING_STORE, "authoredAt");
  }

  async ack(messageIds: MessageId[]): Promise<void> {
    const tx = this.db.transaction(PENDING_STORE, "readwrite");
    await Promise.all(messageIds.map((id) => tx.store.delete(id)));
    await tx.done;
  }

  /** Rewrites every entry in a group from `clientGroupRef` to the server-minted `sessionId`. */
  async assignSession(clientGroupRef: ClientGroupRef, sessionId: SessionId): Promise<void> {
    const tx = this.db.transaction(PENDING_STORE, "readwrite");
    const all = await tx.store.getAll();
    await Promise.all(
      all
        .filter((entry) => entry.clientGroupRef === clientGroupRef)
        .map((entry) =>
          tx.store.put({ ...entry, sessionId, clientGroupRef: undefined }),
        ),
    );
    await tx.done;
  }

  async getCurrentSession(): Promise<SessionPointer | undefined> {
    return this.db.get(META_STORE, CURRENT_SESSION_KEY) as Promise<SessionPointer | undefined>;
  }

  async setCurrentSession(pointer: SessionPointer): Promise<void> {
    await this.db.put(META_STORE, pointer, CURRENT_SESSION_KEY);
  }
}

export type PersistenceState = "granted" | "denied" | "unavailable";

/**
 * Maps an injected `persist`/`persisted` pair to a tri-state result, so it is
 * testable without a browser (ADR-0010: iOS's standalone signals are not a
 * substitute for asking `persisted()` directly).
 */
export async function persistenceState(
  storage?: { persist: () => Promise<boolean>; persisted: () => Promise<boolean> },
): Promise<PersistenceState> {
  if (!storage) return "unavailable";
  if (await storage.persisted()) return "granted";
  return (await storage.persist()) ? "granted" : "denied";
}
