/**
 * Sends the buffer's pending captures to the backend, one batch per
 * session/clientGroupRef group (ADR-0011: the client drains one batch per
 * session anyway). Foundation.
 */

import type { CaptureBuffer } from "./buffer";
import { Unreachable, type Batch, type Capture, type ClientGroupRef, type Receipt, type Transport } from "./port";

export interface DrainResult {
  receipts: Receipt[];
  /** At least one group's postMessages hit Unreachable. Never rethrown — the
   * caller turns this into a status, per build-decisions.md §6 ("rethrows
   * nothing to the UI beyond a state"). */
  unreachable: boolean;
}

const inFlight = new WeakMap<CaptureBuffer, Promise<DrainResult>>();

/**
 * Single-flight per buffer: a call made while one is already running joins
 * it instead of sending a second copy of the same pending captures. Returns
 * the receipts of the groups actually sent, so a caller can learn a
 * server-minted sessionId without a second round trip.
 */
export async function drain(buffer: CaptureBuffer, transport: Transport): Promise<DrainResult> {
  const running = inFlight.get(buffer);
  if (running) return running;

  const run = runDrain(buffer, transport).finally(() => inFlight.delete(buffer));
  inFlight.set(buffer, run);
  return run;
}

async function runDrain(buffer: CaptureBuffer, transport: Transport): Promise<DrainResult> {
  const groups = groupBySessionOrRef(await buffer.pending());
  const receipts: Receipt[] = [];
  let unreachable = false;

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
        continue;
      }
      throw error;
    }
  }

  return { receipts, unreachable };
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
