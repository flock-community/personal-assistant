/**
 * Relations as the user manages them (ADR 0033): the people the assistant holds Facts about, by name. A misheard name
 * is renamed, a wrong link is undone by erasing its link Fact, and a person is erased with the exact Facts the
 * confirmation lists, in a control the model cannot trigger. Pure, like erase.ts, so it is testable without a DOM.
 */

import type { ErasableFact, RelationLink, RelationSummary } from "../capture/port";

/** What the user is doing to one Relation. Only one action is open at a time. */
export type RelationAction =
  | { kind: "rename"; relationId: string; draft: string }
  | { kind: "erase"; relationId: string; facts: ErasableFact[] }
  | { kind: "unlink"; relationId: string; link: RelationLink };

export interface RelationsState {
  /** Undefined until the list is read. */
  relations?: RelationSummary[];
  action?: RelationAction;
  /** What the last action did, in words. */
  done?: string;
  problem?: string;
}

export const initialRelationsState: RelationsState = {};

export function listed(state: RelationsState, relations: RelationSummary[]): RelationsState {
  const action = state.action && relations.some((r) => r.relationId === state.action?.relationId) ? state.action : undefined;
  return { ...state, relations, action };
}

export function open(state: RelationsState, action: RelationAction): RelationsState {
  return { ...state, action, done: undefined, problem: undefined };
}

export function cancel(state: RelationsState): RelationsState {
  return { ...state, action: undefined, problem: undefined };
}

export function failed(state: RelationsState, problem: string): RelationsState {
  return { ...state, problem };
}

export function finished(state: RelationsState, done: string): RelationsState {
  return { ...state, action: undefined, done, problem: undefined };
}

export function factCount(count: number): string {
  if (count === 0) return "No Facts";
  return `${count} ${count === 1 ? "Fact" : "Facts"}`;
}

/** The names a Relation is linked to, as one line. */
export function linkedNames(relation: RelationSummary): string | undefined {
  if (relation.links.length === 0) return undefined;
  return `Same person as ${relation.links.map((link) => link.name).join(", ")}`;
}

export function eraseConfirmText(name: string, facts: ErasableFact[]): string {
  const what = facts.length === 0 ? "" : facts.length === 1 ? " and this Fact" : ` and these ${facts.length} Facts`;
  return `Erase ${name}${what}? This cannot be undone. What you said about yourself that mentions ${name} stays.`;
}

export function unlinkConfirmText(name: string, link: RelationLink): string {
  return `Undo the link between ${name} and ${link.name}? This erases the Fact below. Both names stay, each with their own Facts.`;
}

export function erasedRelationText(name: string, erased: number): string {
  return `Erased ${name} and ${factCount(erased).toLowerCase()}. ${name} is gone from Recall, the Audit and the Notebook.`;
}

/** The Problem codes the Relations routes answer with, in words. */
export function relationProblem(code: string, description?: string): string {
  switch (code) {
    case "relation-changed":
      return "The assistant learned more about this person since the list was shown. Nothing was erased; check the new list.";
    case "name-taken":
      return `${description ?? "Another Relation has that name"}.`;
    case "relation-not-found":
      return "That person is no longer held.";
    default:
      return description ?? code;
  }
}
