/**
 * Sends the buffer's pending captures to the backend, one batch per
 * session/clientGroupRef group (ADR-0011: the client drains one batch per
 * session anyway). Foundation.
 */

import type { CaptureBuffer } from "./buffer";
import { BackendRejected, Unreachable, type Batch, type Capture, type ClientGroupRef, type MessageId, type Receipt, type Transport } from "./port";

export interface DrainResult {
  receipts: Receipt[];
  /** At least one group's postMessages hit Unreachable. Never rethrown — the
   * caller turns this into a status, per build-decisions.md §6 ("rethrows
   * nothing to the UI beyond a state"). */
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
export async function drain(buffer: CaptureBuffer, transport: Transport): Promise<DrainResult> {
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

async function drainUntilSettled(buffer: CaptureBuffer, transport: Transport, run: Run): Promise<DrainResult> {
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

async function sendGroups(buffer: CaptureBuffer, transport: Transport, captures: Capture[]): Promise<DrainResult> {
  const groups = groupBySessionOrRef(captures);
  const receipts: Receipt[] = [];
  let unreachable = false;
  let rejected = false;

  for (const group of groups) {
    try {
      const receipt = await transport.postMessages(group.batch);
      await buffer.ack(receipt.accepted);
      if (group.clientGroupRef) {
        await buffer.assignSession(group.clientGroupRef, receipt.sessionId);
      }
      receipts.push(receipt);
    } catch (error) {
      if (error instanceof Unreachable) {
        unreachable = true;
      } else if (error instanceof BackendRejected) {
        // ponytail: a rejected group retries on every drain. An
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

interface Group {
  batch: Batch;
  clientGroupRef: ClientGroupRef | undefined;
}

function groupBySessionOrRef(captures: Capture[]): Group[] {
  const byKey = new Map<string, Group>();
  for (const capture of captures) {
    const key = capture.sessionId ?? capture.clientGroupRef ?? capture.messageId;
    let group = byKey.get(key);
    if (!group) {
      group = {
        batch: { sessionId: capture.sessionId, clientGroupRef: capture.clientGroupRef, messages: [] },
        clientGroupRef: capture.clientGroupRef,
      };
      byKey.set(key, group);
    }
    group.batch.messages.push({ messageId: capture.messageId, authoredAt: capture.authoredAt, text: capture.text });
  }
  return [...byKey.values()];
}
