import { useEffect, useState, type FormEvent } from "react";
import { LoadError } from "./FeaturesView";
import type { ErasableFact, RelationSummary } from "../capture/port";
import type { Outcome } from "./EraseView";
import { InfoNote } from "./InfoDot";
import { mailSearchHref } from "./route";
import { RowMenu } from "./RowMenu";
import {
  cancel,
  eraseConfirmText,
  erasedRelationText,
  factCount,
  failed,
  finished,
  initialRelationsState,
  linkedNames,
  listed,
  open,
  unlinkConfirmText,
  type RelationsState,
} from "./relations";

export interface RelationsActions {
  onList: () => Promise<Outcome<RelationSummary[]>>;
  onHeld: (relationId: string) => Promise<Outcome<ErasableFact[]>>;
  onEraseRelation: (relationId: string, factIds: string[]) => Promise<Outcome<string[]>>;
  onUnlink: (factId: string) => Promise<Outcome<string[]>>;
  onRename: (relationId: string, name: string) => Promise<Outcome<void>>;
  onAddAddress: (relationId: string, address: string) => Promise<Outcome<unknown>>;
  onRemoveAddress: (relationId: string, address: string) => Promise<Outcome<unknown>>;
}

/**
 * The people the assistant holds Facts about (ADR 0033). A misheard name is renamed, a wrong link undone, and a person
 * erased only after the user confirms the exact Facts listed here. The user gives a person their mail addresses and
 * opens their mail in the Mail tab (ADR 0072). The model has no way to press these buttons.
 */
export function RelationsView({ onList, onHeld, onEraseRelation, onUnlink, onRename, onAddAddress, onRemoveAddress }: RelationsActions) {
  const [state, setState] = useState<RelationsState>(initialRelationsState);
  const [busy, setBusy] = useState(false);

  async function refresh(after?: (current: RelationsState) => RelationsState) {
    const outcome = await onList();
    setState((current) => {
      const next = after ? after(current) : current;
      return outcome.ok ? listed(next, outcome.value) : failed(next, outcome.problem);
    });
  }

  useEffect(() => {
    void refresh();
    // The list is read once when the view opens, and again after each action.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  async function run<T>(work: () => Promise<Outcome<T>>, done: (value: T) => string) {
    setBusy(true);
    const outcome = await work();
    setBusy(false);
    if (outcome.ok) await refresh((current) => finished(current, done(outcome.value)));
    else setState((current) => failed(current, outcome.problem));
  }

  async function askErase(relation: RelationSummary) {
    setBusy(true);
    const outcome = await onHeld(relation.relationId);
    setBusy(false);
    setState((current) =>
      outcome.ok ? open(current, { kind: "erase", relationId: relation.relationId, facts: outcome.value }) : failed(current, outcome.problem),
    );
  }

  async function eraseRelation(relation: RelationSummary, facts: ErasableFact[]) {
    setBusy(true);
    const outcome = await onEraseRelation(relation.relationId, facts.map((fact) => fact.factId));
    setBusy(false);
    if (outcome.ok) {
      await refresh((current) => finished(current, erasedRelationText(relation.name, outcome.value.length)));
      return;
    }
    // The confirmation must list what the erase would destroy now, so it is read again.
    const held = await onHeld(relation.relationId);
    setState((current) => {
      const shown = held.ok ? open(current, { kind: "erase", relationId: relation.relationId, facts: held.value }) : cancel(current);
      return failed(shown, outcome.problem);
    });
  }

  function onRenameSubmit(event: FormEvent, relation: RelationSummary, draft: string) {
    event.preventDefault();
    if (!draft.trim() || draft.trim() === relation.name) {
      setState(cancel);
      return;
    }
    void run(() => onRename(relation.relationId, draft.trim()), () => `Renamed ${relation.name} to ${draft.trim()}.`);
  }

  function onAddressSubmit(event: FormEvent, relation: RelationSummary, draft: string) {
    event.preventDefault();
    const address = draft.trim();
    if (!address) {
      setState(cancel);
      return;
    }
    void run(() => onAddAddress(relation.relationId, address), () => `Added ${address.toLowerCase()} to ${relation.name}.`);
  }

  const action = state.action;
  return (
    <article aria-labelledby="view-title-people" className="page text-ink">
      <div className="view-head">
        <h2 id="view-title-people" className="page-heading">
          People
        </h2>
      </div>
      <p className="m-0 mb-4 text-sm text-muted">
        The people the assistant holds Facts about, by the name you said. Rename a misheard name, undo a link you did not mean, or
        erase everything held about a person.
      </p>
      {state.problem && state.relations === undefined && (
        <LoadError text={state.problem} onRetry={() => refresh()} />
      )}
      {state.problem && state.relations !== undefined && (
        <p role="alert" className="m-0 mb-4 break-words text-danger">
          {state.problem}
        </p>
      )}
      {state.done && (
        <p role="status" className="m-0 mb-4 break-words text-ink">
          {state.done}
        </p>
      )}
      {state.relations !== undefined && state.relations.length === 0 && <p className="m-0 text-muted">No people yet. They appear here once you tell the assistant something about someone by name.</p>}
      {state.relations !== undefined && state.relations.length > 0 && (
        <ul aria-label="People" className="m-0 list-none space-y-2 p-0">
          {state.relations.map((relation) => {
            const mine = action?.relationId === relation.relationId ? action : undefined;
            const linked = linkedNames(relation);
            return (
              <li key={relation.relationId} className="record">
                {mine?.kind === "rename" ? (
                  <form aria-label={`Rename ${relation.name}`} onSubmit={(event) => onRenameSubmit(event, relation, mine.draft)} className="flex flex-wrap items-end gap-2">
                    <input
                      aria-label="New name"
                      value={mine.draft}
                      onChange={(event) => setState((current) => open(current, { ...mine, draft: event.target.value }))}
                      className="hud-input min-w-0 flex-1"
                      autoComplete="off"
                      autoFocus
                    />
                    <button type="submit" disabled={busy} className="hud-button">
                      Save
                    </button>
                    <button type="button" onClick={() => setState(cancel)} className="hud-button">
                      Cancel
                    </button>
                  </form>
                ) : (
                  <div className="flex flex-wrap items-start gap-2">
                    <span className="min-w-0 flex-1 basis-40 break-words">
                      {relation.name}
                      <span className="block font-mono text-xs text-muted">
                        {factCount(relation.facts)}
                        {linked && ` · ${linked}`}
                      </span>
                    </span>
                    <RowMenu
                      label={`Actions for ${relation.name}`}
                      disabled={busy}
                      items={[
                        { label: "Rename", icon: "pencil", onSelect: () => setState((current) => open(current, { kind: "rename", relationId: relation.relationId, draft: relation.name })) },
                        { label: "Add address", icon: "mail", onSelect: () => setState((current) => open(current, { kind: "address", relationId: relation.relationId, draft: "" })) },
                        { label: "Erase", icon: "trash", danger: true, onSelect: () => void askErase(relation) },
                      ]}
                    />
                  </div>
                )}
                {mine?.kind === "address" && (
                  <form
                    aria-label={`Add a mail address for ${relation.name}`}
                    onSubmit={(event) => onAddressSubmit(event, relation, mine.draft)}
                    className="mt-2 flex flex-wrap items-end gap-2"
                  >
                    <input
                      type="email"
                      aria-label="Mail address"
                      value={mine.draft}
                      onChange={(event) => setState((current) => open(current, { ...mine, draft: event.target.value }))}
                      className="hud-input min-w-0 flex-1"
                      autoComplete="off"
                      autoFocus
                    />
                    <button type="submit" disabled={busy} className="hud-button">
                      Add
                    </button>
                    <button type="button" onClick={() => setState(cancel)} className="hud-button">
                      Cancel
                    </button>
                  </form>
                )}
                {(relation.addresses.length > 0 || relation.mailQuery !== undefined) && (
                  <div className="mt-2 flex flex-wrap items-center gap-2 text-sm">
                    {relation.addresses.length > 0 && (
                      <ul aria-label={`Mail addresses of ${relation.name}`} className="m-0 flex list-none flex-wrap gap-2 p-0">
                        {relation.addresses.map((address) => (
                          <li key={address} className="flex items-center gap-1">
                            <span className="font-mono text-xs break-all">{address}</span>
                            <button
                              type="button"
                              disabled={busy}
                              aria-label={`Remove address ${address} from ${relation.name}`}
                              onClick={() =>
                                void run(() => onRemoveAddress(relation.relationId, address), () => `Removed ${address} from ${relation.name}.`)
                              }
                              className="hud-button hud-button-quiet"
                            >
                              Remove
                            </button>
                          </li>
                        ))}
                      </ul>
                    )}
                    {relation.mailQuery !== undefined && <MailSearchLink name={relation.name} query={relation.mailQuery} />}
                  </div>
                )}
                {relation.links.length > 0 && (
                  <ul aria-label={`Links of ${relation.name}`} className="m-0 mt-2 list-none space-y-1 p-0 text-sm">
                    {relation.links.map((link) => (
                      <li key={link.factId} className="flex flex-wrap items-center gap-2">
                        <span className="min-w-0 flex-1 break-words text-muted">“{link.statement}”</span>
                        <button type="button" disabled={busy} onClick={() => setState((current) => open(current, { kind: "unlink", relationId: relation.relationId, link }))} className="hud-button hud-button-quiet">
                          Undo link
                        </button>
                      </li>
                    ))}
                  </ul>
                )}
                {mine?.kind === "erase" && (
                  <div role="group" aria-label={`Confirm erase of ${relation.name}`} className="danger-zone mt-2 flex flex-col gap-2 text-ink">
                    <span>{eraseConfirmText(relation.name, mine.facts, relation.addresses)}</span>
                    {mine.facts.length > 0 && (
                      <ul className="m-0 list-disc pl-5 text-sm">
                        {mine.facts.map((fact) => (
                          <li key={fact.factId} className="break-words">
                            {fact.statement}
                          </li>
                        ))}
                      </ul>
                    )}
                    <div className="flex flex-wrap gap-2">
                      <button type="button" disabled={busy} onClick={() => void eraseRelation(relation, mine.facts)} className="hud-button hud-button-danger">
                        Erase {relation.name}
                      </button>
                      <button type="button" onClick={() => setState(cancel)} className="hud-button" autoFocus>
                        Cancel
                      </button>
                    </div>
                  </div>
                )}
                {mine?.kind === "unlink" && (
                  <div role="group" aria-label={`Confirm undo of the link to ${mine.link.name}`} className="danger-zone mt-2 flex flex-col gap-2 text-ink">
                    <span>{unlinkConfirmText(relation.name, mine.link)}</span>
                    <ul className="m-0 list-disc pl-5 text-sm">
                      <li className="break-words">{mine.link.statement}</li>
                    </ul>
                    <div className="flex flex-wrap gap-2">
                      <button
                        type="button"
                        disabled={busy}
                        onClick={() => void run(() => onUnlink(mine.link.factId), () => `${relation.name} and ${mine.link.name} are two people again.`)}
                        className="hud-button hud-button-danger"
                      >
                        Undo link
                      </button>
                      <button type="button" onClick={() => setState(cancel)} className="hud-button" autoFocus>
                        Cancel
                      </button>
                    </div>
                  </div>
                )}
              </li>
            );
          })}
        </ul>
      )}
    </article>
  );
}

/** A person's mail in the Mail tab: the search by their addresses, with an (i) on what it lists (ADR 0072). */
export function MailSearchLink({ name, query }: { name: string; query: string }) {
  return (
    <span className="flex flex-wrap items-center gap-1">
      <a href={mailSearchHref(query)} aria-label={`Mail with ${name}`} className="hud-button">
        Mail
      </a>
      <InfoNote
        label={`About the mail with ${name}`}
        text="The search finds mail from or to this address in the mail account the Mail tab shows, also mail whose sender was not confirmed. Opening a mail shows whether its sender was confirmed."
      />
    </span>
  );
}
