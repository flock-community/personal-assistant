import { useCallback, useEffect, useState } from "react";
import type { RoundRunResult, RoundStatus, Suggestion, SuggestionAnswer } from "../capture/port";
import { kindLabel, refLabel, runMessage, statusLine } from "./suggestions";

export interface SuggestionsViewProps {
  onList: () => Promise<Suggestion[]>;
  onStatus: () => Promise<RoundStatus>;
  onAnswer: (id: string, answer: SuggestionAnswer, feedback?: string) => Promise<Suggestion>;
  onRun: () => Promise<RoundRunResult>;
  /** Called with the open count after each load, so the badge follows the list. */
  onCount: (open: number) => void;
}

const SNOOZE_HOURS = 24;

/**
 * The Suggestions of Rounds (ADR 0040): each with its reason and the notes and Tasks it rests on. The user marks one
 * done, not useful or later; nothing here acts on a Suggestion.
 */
export function SuggestionsView({ onList, onStatus, onAnswer, onRun, onCount }: SuggestionsViewProps) {
  const [suggestions, setSuggestions] = useState<Suggestion[] | undefined>(undefined);
  const [status, setStatus] = useState<RoundStatus | undefined>(undefined);
  const [failed, setFailed] = useState(false);
  const [running, setRunning] = useState(false);
  const [message, setMessage] = useState<string | undefined>(undefined);
  const [why, setWhy] = useState<{ id: string; text: string } | undefined>(undefined);

  const load = useCallback(async () => {
    try {
      const [list, rounds] = await Promise.all([onList(), onStatus()]);
      setSuggestions(list);
      setStatus(rounds);
      setFailed(false);
      onCount(list.length);
    } catch {
      setFailed(true);
    }
  }, [onList, onStatus, onCount]);

  useEffect(() => {
    void load();
  }, [load]);

  async function answer(id: string, choice: SuggestionAnswer, feedback?: string) {
    try {
      await onAnswer(id, choice, feedback);
      setWhy(undefined);
      await load();
    } catch {
      setMessage("The answer was not saved. Try again.");
    }
  }

  async function run() {
    setRunning(true);
    setMessage(undefined);
    try {
      setMessage(runMessage(await onRun()));
      await load();
    } catch {
      setMessage("The Round could not be started.");
    } finally {
      setRunning(false);
    }
  }

  return (
    <article aria-label="Suggestions" className="page hud-frame text-ink">
      <p aria-hidden="true" className="hud-label page-kicker">
        Suggestions <span className="text-accent">//</span> rounds
      </p>
      <div className="mb-4 flex flex-wrap items-center gap-3">
        <p className="m-0 min-w-0 flex-1 text-sm text-muted">{status ? statusLine(status) : "Loading…"}</p>
        <button type="button" onClick={() => void run()} disabled={running} className="hud-button">
          {running ? "Running…" : "Run now"}
        </button>
      </div>
      {message && (
        <p role="status" className="m-0 mb-4 text-sm break-words">
          {message}
        </p>
      )}
      {failed && (
        <p role="alert" className="m-0 mb-4 text-danger">
          The suggestions could not be read.
        </p>
      )}
      {suggestions?.length === 0 && <p className="m-0 text-muted">No open suggestions.</p>}
      {suggestions && suggestions.length > 0 && (
        <ul aria-label="Open suggestions" className="m-0 list-none space-y-3 p-0">
          {suggestions.map((s) => (
            <li key={s.id} className="record">
              <p className="hud-label m-0 mb-1 text-accent">{kindLabel(s.kind)}</p>
              <h2 className="page-heading m-0 mb-1">{s.title}</h2>
              {s.body && <p className="m-0 mb-2 break-words">{s.body}</p>}
              <p className="m-0 mb-2 text-sm break-words text-muted">
                <span className="font-semibold">Why: </span>
                {s.rationale}
              </p>
              {s.refs.length > 0 && (
                <ul aria-label="Based on" className="m-0 mb-2 flex list-none flex-wrap gap-2 p-0 text-xs">
                  {s.refs.map((ref) => (
                    <li key={`${ref.kind}:${ref.path}:${ref.text ?? ""}`} title={ref.path} className="hud-chip font-mono">
                      {refLabel(ref)}
                    </li>
                  ))}
                </ul>
              )}
              {why?.id === s.id ? (
                <div role="group" aria-label="Why not useful" className="mt-2 flex flex-wrap items-center gap-2">
                  <input
                    aria-label="Why it is not useful (optional)"
                    value={why.text}
                    maxLength={500}
                    onChange={(event) => setWhy({ id: s.id, text: event.target.value })}
                    className="hud-input min-w-0 flex-1"
                  />
                  <button type="button" onClick={() => void answer(s.id, "DISMISS", why.text)} className="hud-button">
                    Dismiss
                  </button>
                  <button type="button" onClick={() => setWhy(undefined)} className="hud-button">
                    Cancel
                  </button>
                </div>
              ) : (
                <div className="mt-2 flex flex-wrap gap-2">
                  <button type="button" onClick={() => void answer(s.id, "ACCEPT")} className="hud-button">
                    Done
                  </button>
                  <button type="button" onClick={() => setWhy({ id: s.id, text: "" })} className="hud-button">
                    Not useful
                  </button>
                  <button type="button" onClick={() => void answer(s.id, "SNOOZE")} className="hud-button" title={`Back in ${SNOOZE_HOURS} hours`}>
                    Later
                  </button>
                </div>
              )}
            </li>
          ))}
        </ul>
      )}
    </article>
  );
}
