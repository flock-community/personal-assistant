import { useId, useRef, useState, type RefObject } from "react";
import type { ChorePlaces } from "../capture/port";
import { useDismiss } from "./dismiss";

/** The places to tick for a Chore with the typed question (ADR 0100), opened by the button next to Send. */
export function LookInto({
  id,
  button,
  question,
  places,
  onStart,
  onClose,
}: {
  id: string;
  /** The button that opened it: it takes the focus back. */
  button: RefObject<HTMLButtonElement | null>;
  question: string;
  places: ChorePlaces;
  /** Resolves to why it did not start, or to nothing once it did. */
  onStart: (question: string, notes: boolean, accounts: string[]) => Promise<string | undefined>;
  onClose: () => void;
}) {
  const [notes, setNotes] = useState(true);
  // Ticking a mail account is the Approval for this one question, so none is ticked ahead of the user.
  const [ticked, setTicked] = useState<string[]>([]);
  const [starting, setStarting] = useState(false);
  const [problem, setProblem] = useState<string>();
  const panelRef = useRef<HTMLDivElement>(null);
  const titleId = useId();
  const asked = question.trim();
  const inNotes = notes && places.notes;
  const accounts = places.accounts.map((account) => account.id).filter((id) => ticked.includes(id));

  function close() {
    onClose();
    button.current?.focus();
  }
  useDismiss(true, [panelRef, button], close);

  async function start() {
    setStarting(true);
    const refused = await onStart(asked, inNotes, accounts);
    setStarting(false);
    if (refused === undefined) close();
    else setProblem(refused);
  }

  return (
    <div
      ref={panelRef}
      id={id}
      role="dialog"
      aria-labelledby={titleId}
      className="look-into hud-popover right-0 bottom-full mb-2 w-[25rem] max-w-full"
    >
      <div className="flex max-h-[40dvh] flex-col gap-2 overflow-y-auto p-3 sm:max-h-96">
        <p id={titleId} className="m-0 font-semibold">
          Look into this
        </p>
        <p className="m-0 text-sm text-muted max-sm:hidden">
          Searches the places you tick for the question you typed, in the background, and answers here with quotes.
        </p>
        <fieldset className="m-0 flex min-w-0 flex-col gap-1 border-0 p-0">
          <legend className="sr-only">Where to look</legend>
          {places.notes && (
            <label className="flex min-h-9 items-center gap-2">
              <input type="checkbox" autoFocus checked={notes} onChange={(event) => setNotes(event.target.checked)} />
              Notes
            </label>
          )}
          {places.accounts.map((account, index) => (
            <label key={account.id} className="flex min-h-9 items-center gap-2 break-words">
              <input
                type="checkbox"
                autoFocus={!places.notes && index === 0}
                checked={ticked.includes(account.id)}
                onChange={(event) =>
                  setTicked((current) =>
                    event.target.checked ? [...current, account.id] : current.filter((id) => id !== account.id),
                  )
                }
              />
              Mail: {account.name}
            </label>
          ))}
        </fieldset>
        {places.accounts.length > 0 && (
          <p className="m-0 text-sm text-muted">
            Ticking a mail account lets the assistant search and read it for this question without asking again. A
            search can hold words from your notes.
          </p>
        )}
        {(asked === "" || problem) && (
          <p role={problem ? "alert" : undefined} className={`m-0 text-sm ${problem ? "text-danger" : "text-muted"}`}>
            {problem ?? "Type your question in the message field first."}
          </p>
        )}
        <button
          type="button"
          className="hud-button hud-button-primary self-start"
          disabled={starting || asked === "" || (!inNotes && accounts.length === 0)}
          onClick={() => void start()}
        >
          Start
        </button>
      </div>
    </div>
  );
}
