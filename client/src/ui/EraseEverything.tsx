import { useId, useState, type FormEvent } from "react";
import type { ErasedEverything } from "../capture/port";
import type { Outcome } from "./EraseView";

/** What the user types before the button erases anything. The backend checks it again. */
export const ERASE_EVERYTHING_WORD = "ERASE";

function counted(count: number, one: string, many: string): string {
  return `${count} ${count === 1 ? one : many}`;
}

export function erasedEverythingText(erased: ErasedEverything): string {
  const parts = [
    counted(erased.sessions, "Session", "Sessions"),
    counted(erased.messages, "Message", "Messages"),
    counted(erased.facts, "Fact", "Facts"),
    counted(erased.relations, "person", "people"),
    counted(erased.disclosures, "Disclosure", "Disclosures"),
    counted(erased.notebookFiles, "Notebook file", "Notebook files"),
  ];
  return `Erased ${parts.slice(0, -1).join(", ")} and ${parts.at(-1)}. The assistant starts again as for a new user.`;
}

/**
 * Erase Everything (ADR 0041). Nothing is erased until the user types the word, and the button is one the model has no
 * way to press. The lists say exactly what goes and what stays.
 */
export function EraseEverything({ onErase }: { onErase: (confirmation: string) => Promise<Outcome<ErasedEverything>> }) {
  const [typed, setTyped] = useState("");
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<Outcome<ErasedEverything> | undefined>(undefined);
  const fieldId = useId();
  const confirmed = typed === ERASE_EVERYTHING_WORD;

  async function onSubmit(event: FormEvent) {
    event.preventDefault();
    if (!confirmed || busy) return;
    setBusy(true);
    let outcome: Outcome<ErasedEverything>;
    try {
      outcome = await onErase(typed);
    } catch {
      // The backend may have answered before this device failed, so say neither that it erased nor that it did not.
      outcome = { ok: false, problem: "Something went wrong on this device. Reload the page to see what is left; erasing again is safe." };
    } finally {
      setBusy(false);
    }
    setResult(outcome);
    if (outcome.ok) setTyped("");
  }

  return (
    <section aria-label="Erase everything" className="danger-zone mt-8">
      <h2 className="page-heading">Erase everything</h2>
      <p className="m-0 mb-3 text-sm text-muted">
        Destroys all you told the assistant and all it worked out from it. It cannot be undone, and it does not reach an
        export or a backup you made, or what a Connector already received.
      </p>
      <div className="mb-4 grid gap-4 text-sm sm:grid-cols-2">
        <div>
          <h3 className="hud-label m-0 mb-1">Goes</h3>
          <ul aria-label="Erased" className="m-0 list-disc pl-5">
            <li>Every Session and its Messages, the focus of each day included</li>
            <li>Every Fact, Thread, Thread summary and person</li>
            <li>Every Project and Task</li>
            <li>The mail summaries, verdicts and drafts, and the Latest developments that Rounds wrote</li>
            <li>Disclosures, Blocked Calls and Approvals asked or given for one Session</li>
            <li>The pages the assistant wrote in the Notebook folder</li>
            <li>Messages on this device that were not sent yet</li>
          </ul>
        </div>
        <div>
          <h3 className="hud-label m-0 mb-1">Stays</h3>
          <ul aria-label="Kept" className="m-0 list-disc pl-5">
            <li>The Connectors, such as Gmail and the calendar, and their credentials</li>
            <li>The tools you always allow</li>
            <li>The Harness Settings, the Vault and the assistant’s name</li>
            <li>Your own notes, in the Vault and in the Notebook folder</li>
          </ul>
        </div>
      </div>
      <form aria-label="Confirm erase everything" onSubmit={(event) => void onSubmit(event)} className="flex flex-wrap items-end gap-2">
        <label htmlFor={fieldId} className="w-full text-sm text-muted">
          Type {ERASE_EVERYTHING_WORD} to confirm.
        </label>
        <input
          id={fieldId}
          value={typed}
          onChange={(event) => setTyped(event.target.value)}
          className="hud-input min-w-0 flex-1"
          autoComplete="off"
          autoCapitalize="characters"
          spellCheck={false}
        />
        <button type="submit" disabled={!confirmed || busy} className="hud-button hud-button-danger">
          {busy ? "Erasing…" : "Erase everything"}
        </button>
      </form>
      {result?.ok && (
        <p role="status" className="m-0 mt-3 text-ink">
          {erasedEverythingText(result.value)}
        </p>
      )}
      {result && !result.ok && (
        <p role="alert" className="m-0 mt-3 break-words text-danger">
          {result.problem}
        </p>
      )}
    </section>
  );
}
