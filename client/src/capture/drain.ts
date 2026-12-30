/**
 * Sends the buffer's pending captures to the backend, one batch per
 * session/clientGroupRef group (ADR-0011: the client drains one batch per
 * session anyway). Foundation.
 */

import type { CaptureBuffer } from "./buffer";
import { BackendRejected, Unreachable, type Batch, type Capture, type MessageId, type Receipt, type Transport } from "./port";

export interface DrainResult {
  receipts: Receipt[];
  /** At least one group's postMessages hit Unreachable. Never rethrown — the
   * caller turns this into a status. */
  unreachable: boolean;
  /** At least one group's postMessages hit BackendRejected. Its captures stay
   * in the buffer: nothing leaves without an ack. */
  rejected: boolean;
}

interface Run {
  result: Promise<DrainResult>;
  /** A drain() call joined this run, so a capture may have arrived after its read. */
  joined: boolean;
}

const inFlight = new WeakMap<CaptureBuffer, Run>();

/**
 * Single-flight per buffer: a call made while one is already running joins
 * it instead of sending a second copy of the same pending captures. A joined
 * run makes one more pass over captures it has not yet tried, so a capture
 * made mid-drain leaves in the same call. Returns the receipts of the groups
 * actually sent, so a caller can learn a server-minted sessionId without a
 * second round trip.
 */
/**
 * Resolves when the drain under way, if any, has finished, without starting one or joining it: nothing more is sent
 * because of this call. Erase Everything waits on it, so no capture already on its way lands after the erase.
 */
export async function settled(buffer: CaptureBuffer): Promise<void> {
  await inFlight.get(buffer)?.result;
}

/** The part of the Transport a drain uses. A transport without uploads can drain captures without attachments. */
export type DrainTransport = Pick<Transport, "postMessages"> & Partial<Pick<Transport, "uploadAttachment">>;

export async function drain(buffer: CaptureBuffer, transport: DrainTransport): Promise<DrainResult> {
  const running = inFlight.get(buffer);
  if (running) {
    running.joined = true;
    return running.result;
  }

  const run = { joined: false } as Run;
  run.result = drainUntilSettled(buffer, transport, run).finally(() => inFlight.delete(buffer));
  inFlight.set(buffer, run);
  return run.result;
}

async function drainUntilSettled(buffer: CaptureBuffer, transport: DrainTransport, run: Run): Promise<DrainResult> {
  const tried = new Set<MessageId>();
  const total: DrainResult = { receipts: [], unreachable: false, rejected: false };
  do {
    run.joined = false;
    const fresh = (await buffer.pending()).filter((capture) => !tried.has(capture.messageId));
    fresh.forEach((capture) => tried.add(capture.messageId));
    const result = await sendGroups(buffer, transport, fresh);
    total.receipts.push(...result.receipts);
    total.unreachable ||= result.unreachable;
    total.rejected ||= result.rejected;
  } while (run.joined);
  return total;
}

async function sendGroups(buffer: CaptureBuffer, transport: DrainTransport, captures: Capture[]): Promise<DrainResult> {
  const receipts: Receipt[] = [];
  let unreachable = false;
  let rejected = false;

  for (const batch of groupBySessionOrRef(captures)) {
    try {
      // A Message whose file the backend refused stays pending; the rest of its Session still goes.
      const refused = await uploadEach(batch, transport);
      rejected ||= refused.size > 0;
      const messages = batch.messages.filter((message) => !refused.has(message.messageId));
      if (messages.length === 0) continue;
      const sendable = { ...batch, messages };
      try {
        receipts.push(await post(buffer, transport, sendable));
      } catch (error) {
        if (!(error instanceof BackendRejected && error.code === "invalid-attachments" && messages.length > 1)) throw error;
        // The backend does not say which Message it refused for its files: each goes on its own.
        rejected = true;
        for (const message of messages) {
          try {
            receipts.push(await post(buffer, transport, { ...batch, messages: [message] }));
          } catch (single) {
            if (!(single instanceof BackendRejected)) throw single;
          }
        }
      }
    } catch (error) {
      if (error instanceof Unreachable) {
        unreachable = true;
      } else if (error instanceof BackendRejected) {
        // A rejected group retries on every drain. An
        // unknown-session batch stays stuck until the session exists; re-home
        // it to a fresh clientGroupRef if the real backend can lose sessions.
        rejected = true;
      } else {
        throw error;
      }
    }
  }

  return { receipts, unreachable, rejected };
}

/**
 * Uploads come first and are idempotent: one sent before a lost answer is stored once (ADR 0059). Returns the Messages
 * with a file the backend refused; Unreachable ends the batch.
 */
async function uploadEach(batch: Batch, transport: DrainTransport): Promise<Set<MessageId>> {
  const refused = new Set<MessageId>();
  for (const message of batch.messages) {
    try {
      for (const attachment of message.attachments ?? []) {
        if (!transport.uploadAttachment) throw new BackendRejected("no-uploads", "This transport cannot upload files");
        await transport.uploadAttachment(attachment);
      }
    } catch (error) {
      if (!(error instanceof BackendRejected)) throw error;
      refused.add(message.messageId);
    }
  }
  return refused;
}

async function post(buffer: CaptureBuffer, transport: DrainTransport, batch: Batch): Promise<Receipt> {
  const receipt = await transport.postMessages(batch);
  await buffer.ack(receipt.accepted);
  if (batch.clientGroupRef) {
    await buffer.assignSession(batch.clientGroupRef, receipt.sessionId);
  }
  return receipt;
}

/** The Mode a capture is sent in; one buffered with the old braindump flag is Braindump (ADR 0042). */
function captureMode(capture: Capture): Capture["mode"] {
  return capture.mode ?? (capture.braindump ? "BRAINDUMP" : undefined);
}

function groupBySessionOrRef(captures: Capture[]): Batch[] {
  const byKey = new Map<string, Batch>();
  for (const capture of captures) {
    const key = capture.sessionId ?? capture.clientGroupRef ?? capture.messageId;
    let batch = byKey.get(key);
    if (!batch) {
      batch = { sessionId: capture.sessionId, clientGroupRef: capture.clientGroupRef, messages: [] };
      byKey.set(key, batch);
    }
    batch.messages.push({
      messageId: capture.messageId,
      authoredAt: capture.authoredAt,
      text: capture.text,
      mode: captureMode(capture),
      ...(capture.attachments?.length ? { attachments: capture.attachments } : {}),
    });
  }
  return [...byKey.values()];
}
