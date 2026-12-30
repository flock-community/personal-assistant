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
  if (erased.vaultNotes > 0) parts.push(counted(erased.vaultNotes, "Vault note", "Vault notes"));
  const kept =
    erased.vaultNotesKept > 0
      ? ` ${counted(erased.vaultNotesKept, "note", "notes")} the assistant wrote in the Vault stayed, because ${erased.vaultNotesKept === 1 ? "it was" : "they were"} changed since or could not be removed.`
      : "";
  return `Erased ${parts.slice(0, -1).join(", ")} and ${parts.at(-1)}.${kept} The assistant starts again as for a new user.`;
}

/**
 * Erase Everything (ADR 0041). Nothing is erased until the user types the word, and the button is one the model has no
 * way to press. The lists say exactly what goes and what stays.
 */
export function EraseEverything({
  onErase,
}: {
  onErase: (confirmation: string, vaultNotes: boolean) => Promise<Outcome<ErasedEverything>>;
}) {
  const [typed, setTyped] = useState("");
  const [vaultNotes, setVaultNotes] = useState(false);
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<Outcome<ErasedEverything> | undefined>(undefined);
  const fieldId = useId();
  const vaultNotesId = useId();
  const confirmed = typed === ERASE_EVERYTHING_WORD;

  async function onSubmit(event: FormEvent) {
    event.preventDefault();
    if (!confirmed || busy) return;
    setBusy(true);
    let outcome: Outcome<ErasedEverything>;
    try {
      outcome = await onErase(typed, vaultNotes);
    } catch {
      // The backend may have answered before this device failed, so say neither that it erased nor that it did not.
      outcome = { ok: false, problem: "Something went wrong on this device. Reload the page to see what is left; erasing again is safe." };
    } finally {
      setBusy(false);
    }
    setResult(outcome);
    if (outcome.ok) {
      setTyped("");
      setVaultNotes(false);
    }
  }

  return (
    <section aria-label="Erase everything" className="page danger-page">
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
            <li>Every Project, Task and Subtask</li>
            <li>Every Event in your Calendars; those of a calendar address are read again from it</li>
            <li>The mail summaries, verdicts and drafts, the Latest developments, and your Scheduled tasks and their runs</li>
            <li>Disclosures, Blocked Calls and Approvals asked or given for one Session</li>
            <li>The pages the assistant wrote in the Notebook folder</li>
            <li>Messages on this device that were not sent yet</li>
          </ul>
        </div>
        <div>
          <h3 className="hud-label m-0 mb-1">Stays</h3>
          <ul aria-label="Kept" className="m-0 list-disc pl-5">
            <li>The Connectors, such as Gmail, and their credentials</li>
            <li>The Calendars, without their Events, and the calendar addresses</li>
            <li>The tools you always allow</li>
            <li>Your settings, the Modes, the Vault and the assistant’s name</li>
            <li>Your own notes, in the Vault and in the Notebook folder</li>
            <li>The notes the assistant wrote in the Vault, unless you tick the box below</li>
            <li>Text a Mail Inbox Run added to a note that was already there, also if you tick the box</li>
          </ul>
        </div>
      </div>
      <form aria-label="Confirm erase everything" onSubmit={(event) => void onSubmit(event)} className="flex flex-wrap items-end gap-2">
        <label htmlFor={vaultNotesId} className="flex w-full items-start gap-2 text-sm">
          <input
            id={vaultNotesId}
            type="checkbox"
            checked={vaultNotes}
            onChange={(event) => setVaultNotes(event.target.checked)}
            className="mt-1"
          />
          <span>Also erase the notes the assistant wrote in the Vault. A note changed since it wrote it stays. From a note a Mail Inbox Run made, the text it added is taken out; the note, and the copy Undo all left in .trash, are deleted; the note stays if your own text is in it.</span>
        </label>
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
