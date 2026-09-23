/**
 * Sends the buffer's pending captures to the backend, one batch per
 * session/clientGroupRef group (ADR-0011: the client drains one batch per
 * session anyway). Foundation.
 */

import type { CaptureBuffer } from "./buffer";
import { Unreachable, type Batch, type Capture, type ClientGroupRef, type Transport } from "./port";

const inFlight = new WeakMap<CaptureBuffer, Promise<void>>();

/**
 * Single-flight per buffer: a call made while one is already running joins
 * it instead of sending a second copy of the same pending captures.
 */
export async function drain(buffer: CaptureBuffer, transport: Transport): Promise<void> {
  const running = inFlight.get(buffer);
  if (running) return running;

  const run = runDrain(buffer, transport).finally(() => inFlight.delete(buffer));
  inFlight.set(buffer, run);
  return run;
}

async function runDrain(buffer: CaptureBuffer, transport: Transport): Promise<void> {
  const groups = groupBySessionOrRef(await buffer.pending());

  for (const group of groups) {
    try {
      const receipt = await transport.postMessages(group.batch);
      await buffer.ack(receipt.accepted);
      if (group.clientGroupRef) {
        await buffer.assignSession(group.clientGroupRef, receipt.sessionId);
      }
    } catch (error) {
      if (error instanceof Unreachable) continue;
      throw error;
    }
  }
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
