import { useEffect, useId, useState, type FormEvent } from "react";
import type { ErasableFact } from "../capture/port";
import {
  afterErase,
  chosen,
  confirmText,
  erasedText,
  foundFacts,
  initialEraseState,
  PROVENANCE_LABEL,
  toggle,
  validity,
  type EraseState,
} from "./erase";

import type { Outcome } from "./outcome";
export type { Outcome } from "./outcome";

/**
 * Erase (ADR 0013). The user says what they want gone, the find step proposes Facts, and nothing is erased until the
 * user selects Facts and confirms the exact list here. The model has no way to press these buttons.
 */
export function EraseView({
  initialRequest,
  onFind,
  onErase,
}: {
  initialRequest: string;
  onFind: (request: string) => Promise<Outcome<ErasableFact[]>>;
  onErase: (factIds: string[]) => Promise<Outcome<string[]>>;
}) {
  const [request, setRequest] = useState(initialRequest);
  const [state, setState] = useState<EraseState>(initialEraseState);
  const [busy, setBusy] = useState(false);
  const fieldId = useId();

  async function find(words: string) {
    if (!words.trim()) return;
    setBusy(true);
    const outcome = await onFind(words.trim());
    setBusy(false);
    setState(outcome.ok ? foundFacts(outcome.value) : { ...initialEraseState, problem: outcome.problem });
  }

  async function erase() {
    const ids = chosen(state).map((fact) => fact.factId);
    setBusy(true);
    const outcome = await onErase(ids);
    setBusy(false);
    setState((current) => (outcome.ok ? afterErase(current, outcome.value) : { ...current, confirming: false, problem: outcome.problem }));
  }

  useEffect(() => {
    void find(initialRequest);
    // The request the view opened with is found once; later finds come from the form.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  function onSubmit(event: FormEvent) {
    event.preventDefault();
    void find(request);
  }

  const selected = chosen(state);
  return (
    <article aria-labelledby="view-title-erase" className="page text-ink">
      <div className="view-head">
        <h2 id="view-title-erase" className="page-heading">
          Erase Facts
        </h2>
      </div>
      <p className="hud-label record-strip text-danger">Permanent</p>
      <form aria-label="Find Facts to erase" onSubmit={onSubmit} className="mb-4 flex flex-wrap items-end gap-2">
        <label htmlFor={fieldId} className="w-full text-sm text-muted">
          What should be gone? Say it in your own words, for example “what I said about Mary”.
        </label>
        <input
          id={fieldId}
          value={request}
          onChange={(event) => setRequest(event.target.value)}
          className="hud-input min-w-0 flex-1"
          autoComplete="off"
        />
        <button type="submit" disabled={busy} className="hud-button">
          Find
        </button>
      </form>
      {state.problem && (
        <p role="alert" className="m-0 mb-4 break-words text-danger">
          {state.problem}
        </p>
      )}
      {state.erased !== undefined && (
        <p role="status" className="m-0 mb-4 text-ink">
          {erasedText(state.erased)}
        </p>
      )}
      {state.found !== undefined &&
        (state.found.length === 0 ? (
          <p className="m-0 text-muted">No Fact matches. Try other words: only what the search finds can be erased.</p>
        ) : (
          <>
            <p className="m-0 mb-2 text-sm text-muted">
              Select each Fact to erase. Only the Facts shown here can be erased; one the search missed stays.
            </p>
            <ul aria-label="Found Facts" className="m-0 mb-4 list-none space-y-2 p-0">
              {state.found.map((fact) => (
                <li key={fact.factId} className="record">
                  <label className="flex cursor-pointer items-start gap-3">
                    <input
                      type="checkbox"
                      checked={state.selected.includes(fact.factId)}
                      onChange={() => setState((current) => toggle(current, fact.factId))}
                      className="mt-1 flex-none"
                    />
                    <span className="min-w-0 flex-1 break-words">
                      {fact.statement}
                      <span className="block font-mono text-xs text-muted">
                        {PROVENANCE_LABEL[fact.provenance]} · {validity(fact)}
                      </span>
                    </span>
                  </label>
                </li>
              ))}
            </ul>
            {state.confirming ? (
              <div role="group" aria-label="Confirm erase" className="danger-zone flex flex-col gap-2 text-ink">
                <span>{confirmText(selected.length)}</span>
                <ul className="m-0 list-disc pl-5 text-sm">
                  {selected.map((fact) => (
                    <li key={fact.factId} className="break-words">
                      {fact.statement}
                    </li>
                  ))}
                </ul>
                <div className="flex flex-wrap gap-2">
                  <button type="button" disabled={busy} onClick={() => void erase()} className="hud-button hud-button-danger">
                    Erase
                  </button>
                  <button type="button" onClick={() => setState((current) => ({ ...current, confirming: false }))} className="hud-button">
                    Cancel
                  </button>
                </div>
              </div>
            ) : (
              <button
                type="button"
                disabled={selected.length === 0}
                onClick={() => setState((current) => ({ ...current, confirming: true, erased: undefined, problem: undefined }))}
                className="hud-button hud-button-danger"
              >
                {selected.length === 0 ? "Erase selected" : `Erase ${selected.length} selected`}
              </button>
            )}
          </>
        ))}
    </article>
  );
}
