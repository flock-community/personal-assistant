import { useId, useRef, useState, type FormEvent } from "react";
import { BackendRejected } from "../capture/port";
import { useAssistantName } from "./assistantName";

/** Renames the assistant (ADR 0055). The user can also ask the assistant itself in a Session. */
export function NameControl({ onRename }: { onRename: (name: string) => Promise<unknown> }) {
  const current = useAssistantName();
  const inputId = useId();
  const inputRef = useRef<HTMLInputElement>(null);
  const [draft, setDraft] = useState<string | undefined>(undefined);
  const [problem, setProblem] = useState<string | undefined>(undefined);
  const [busy, setBusy] = useState(false);
  const [saved, setSaved] = useState(false);
  const value = draft ?? current;
  const unchanged = value.trim() === current;

  async function submit(event: FormEvent) {
    event.preventDefault();
    if (busy || unchanged) return;
    setBusy(true);
    try {
      await onRename(value);
      setDraft(undefined);
      setProblem(undefined);
      setSaved(true);
      // Rename goes away with the change it saved: the focus stays in the field rather than drop to the page.
      inputRef.current?.focus();
    } catch (error) {
      setProblem(
        error instanceof BackendRejected ? "A name is 1 to 40 characters on one line." : "Backend unreachable. The name did not change.",
      );
    } finally {
      setBusy(false);
    }
  }

  return (
    <form onSubmit={(event) => void submit(event)} aria-busy={busy || undefined} className="settings-row">
      <div className="settings-label">
        <label className="text-ink" htmlFor={inputId}>
          Assistant name
        </label>
      </div>
      <div className="settings-control gap-2">
        <input
          ref={inputRef}
          id={inputId}
          value={value}
          maxLength={40}
          onChange={(event) => {
            setDraft(event.target.value);
            setSaved(false);
          }}
          className="hud-input min-w-0 flex-1 text-sm"
        />
        {/* Shown only once there is a new name to save, so it does not read as a pending action. */}
        {(!unchanged || busy) && (
          <button type="submit" disabled={busy} className="hud-button flex-none">
            {busy && <span aria-hidden="true" className="progress-edge" />}
            Rename
          </button>
        )}
      </div>
      <div className="settings-notes">
        <p role="status" className="m-0 text-sm empty:absolute">
          {saved && <span className="status-ok">Renamed.</span>}
        </p>
        {problem && (
          <p role="alert" className="m-0 text-sm text-danger">
            {problem}
          </p>
        )}
      </div>
    </form>
  );
}
