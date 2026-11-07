/**
 * Erase as the user asks for it (ADR 0013): the user says what they want gone in their own words, the backend's find
 * step proposes Facts, and the user confirms the exact Facts here, in a control the model cannot trigger. Pure, like
 * messages.ts, so it is testable without a DOM.
 */

import type { ErasableFact } from "../capture/port";

const COMMAND = /^\/erase(?:\s+([\s\S]*))?$/i;

/**
 * The request in a composer line that starts with "/erase", or undefined for any other line. Such a line is never
 * captured: it would be a Message, and Extraction would turn it into a Fact.
 */
export function eraseCommand(text: string): string | undefined {
  const match = COMMAND.exec(text.trim());
  return match ? (match[1] ?? "").trim() : undefined;
}

export const PROVENANCE_LABEL: Record<ErasableFact["provenance"], string> = {
  ASSERTED: "You said",
  INFERRED: "Inferred",
  CONFIRMED: "You confirmed",
};

/** When the Fact was true, by date. A superseded Fact says so: it is out of Recall but still held. */
export function validity(fact: ErasableFact): string {
  const from = fact.validFrom.slice(0, 10);
  return fact.validTo ? `${from} to ${fact.validTo.slice(0, 10)}, superseded` : `Since ${from}`;
}

export interface EraseState {
  /** What the last find step returned, best match first. Undefined before the first find. */
  found?: ErasableFact[];
  /** Nothing is selected until the user selects it: the find step can propose a Fact the user did not mean. */
  selected: string[];
  confirming: boolean;
  /** How many Facts the last erase destroyed. */
  erased?: number;
  problem?: string;
}

export const initialEraseState: EraseState = { selected: [], confirming: false };

export function foundFacts(found: ErasableFact[]): EraseState {
  return { found, selected: [], confirming: false };
}

export function toggle(state: EraseState, factId: string): EraseState {
  const selected = state.selected.includes(factId)
    ? state.selected.filter((id) => id !== factId)
    : [...state.selected, factId];
  return { ...state, selected, confirming: false, erased: undefined };
}

/** The Facts the confirmation lists, in the order the find step returned them. */
export function chosen(state: EraseState): ErasableFact[] {
  return (state.found ?? []).filter((fact) => state.selected.includes(fact.factId));
}

/** The erased Facts leave the list. A selected Fact the backend no longer held is gone too. */
export function afterErase(state: EraseState, erased: string[]): EraseState {
  const gone = new Set(state.selected);
  return {
    found: state.found?.filter((fact) => !gone.has(fact.factId)),
    selected: [],
    confirming: false,
    erased: erased.length,
  };
}

export function erasedText(count: number): string {
  if (count === 0) return "Nothing was erased: those Facts were already gone.";
  return `Erased ${count} ${count === 1 ? "Fact" : "Facts"}. ${count === 1 ? "It is" : "They are"} gone from Recall, the Audit and the Notebook.`;
}

export function confirmText(count: number): string {
  return `Erase ${count === 1 ? "this Fact" : `these ${count} Facts`}? This cannot be undone.`;
}
