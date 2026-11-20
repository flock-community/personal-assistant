import { useId, useState, type FormEvent } from "react";
import { BackendRejected } from "../capture/port";
import { useAssistantName } from "./assistantName";

/** Renames the assistant (ADR 0055). The user can also ask the assistant itself in a Session. */
export function NameControl({ onRename }: { onRename: (name: string) => Promise<unknown> }) {
  const current = useAssistantName();
  const inputId = useId();
  const [draft, setDraft] = useState<string | undefined>(undefined);
  const [problem, setProblem] = useState<string | undefined>(undefined);
  const value = draft ?? current;

  async function submit(event: FormEvent) {
    event.preventDefault();
    try {
      await onRename(value);
      setDraft(undefined);
      setProblem(undefined);
    } catch (error) {
      setProblem(
        error instanceof BackendRejected ? "A name is 1 to 40 characters on one line." : "Backend unreachable. The name did not change.",
      );
    }
  }

  return (
    <form onSubmit={(event) => void submit(event)} className="flex w-full flex-col gap-1">
      <label className="hud-label" htmlFor={inputId}>
        Assistant name
      </label>
      <div className="flex gap-2">
        <input
          id={inputId}
          value={value}
          maxLength={40}
          onChange={(event) => setDraft(event.target.value)}
          className="min-w-0 flex-1 rounded border border-line-soft bg-transparent px-2 py-1 text-sm"
        />
        <button type="submit" disabled={value.trim() === current} className="hud-button flex-none">
          Rename
        </button>
      </div>
      {problem && (
        <p role="alert" className="m-0 text-sm text-danger">
          {problem}
        </p>
      )}
    </form>
  );
}
