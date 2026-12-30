/**
 * What the client says when the model server has no memory for the model (ADR 0052). Pure, like streaming.ts, so it
 * is testable without React.
 */

import type { MemoryShortfall } from "../capture/port";

function gb(value: number): string {
  return `${value.toFixed(1)} GB`;
}

/** "Not enough memory for gemma — needs 15.0 GB, 14.6 GB free." Sizes the server did not give are left out. */
export function shortfallSentence(shortfall: MemoryShortfall): string {
  const sizes = [
    shortfall.modelGb !== undefined ? `needs ${gb(shortfall.modelGb)}` : undefined,
    shortfall.ceilingGb !== undefined ? `${gb(shortfall.ceilingGb)} free` : undefined,
  ].filter((part): part is string => part !== undefined);
  return `Not enough memory for ${shortfall.model}${sizes.length > 0 ? ` — ${sizes.join(", ")}` : ""}.`;
}

export interface ModelOffer {
  name: string;
  label: string;
}

/** The models to offer instead: those known to fit, else those whose size nobody knows yet. */
export function modelOffers(shortfall: MemoryShortfall): ModelOffer[] {
  if (shortfall.fits.length > 0) return shortfall.fits.map((name) => ({ name, label: `Switch to ${name}` }));
  return shortfall.sizeUnknown.map((name) => ({ name, label: `Try ${name} (size unknown)` }));
}

/** The header light's words: "Memory" and, when background work waits, how much. */
export function memoryLightText(waiting: number): string {
  return waiting > 0 ? `Memory · ${waiting} waiting` : "Memory";
}
