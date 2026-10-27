import { useId, useState } from "react";
import type { ModelList } from "../capture/port";
import { modelProblem } from "./models";

/**
 * The model switcher (ADR 0024): a disclosure button, like the theme control, that lists the chat models the model
 * server serves when it opens. Choosing the current model closes it and switches nothing.
 */
export function ModelControl({
  models,
  onList,
  onSwitch,
  openUp = false,
}: {
  /** Absent until the backend has listed the models once. */
  models?: ModelList;
  onList: () => Promise<unknown>;
  onSwitch: (name: string) => Promise<unknown>;
  openUp?: boolean;
}) {
  const [open, setOpen] = useState(false);
  const [switching, setSwitching] = useState<string | undefined>(undefined);
  const [problem, setProblem] = useState<string | undefined>(undefined);
  const listId = useId();

  async function toggle() {
    if (open) {
      setOpen(false);
      return;
    }
    setProblem(undefined);
    setOpen(true);
    try {
      await onList();
    } catch (error) {
      setProblem(modelProblem(error));
    }
  }

  async function choose(name: string) {
    if (switching !== undefined) return;
    if (name === models?.current) {
      setOpen(false);
      return;
    }
    setProblem(undefined);
    setSwitching(name);
    try {
      await onSwitch(name);
      setOpen(false);
    } catch (error) {
      setProblem(modelProblem(error));
    } finally {
      setSwitching(undefined);
    }
  }

  return (
    <div
      className="relative"
      onKeyDown={(event) => {
        if (event.key === "Escape") setOpen(false);
      }}
      onBlur={(event) => {
        if (!event.currentTarget.contains(event.relatedTarget)) setOpen(false);
      }}
    >
      <button
        type="button"
        aria-expanded={open}
        aria-controls={listId}
        onClick={() => void toggle()}
        className="flex min-h-11 max-w-full items-center rounded-full px-2 text-sm whitespace-nowrap text-muted hover:text-ink sm:px-3"
      >
        Model:&nbsp;
        <span className="truncate" title={models?.current}>
          {models?.current ?? "unknown"}
        </span>
      </button>
      {open && (
        <div
          id={listId}
          role="group"
          aria-label="Model"
          aria-busy={switching !== undefined}
          className={`absolute left-0 z-30 flex w-60 flex-col rounded-lg border border-line bg-panel p-1 shadow-lg ${openUp ? "bottom-full mb-1" : "top-full mt-1"}`}
        >
          {models?.available.map((name) => (
            <button
              key={name}
              type="button"
              aria-pressed={name === models.current}
              // aria-disabled, not disabled: a disabled button drops focus, and the blur would close the list before a failed switch can say why.
              aria-disabled={switching !== undefined}
              onClick={() => void choose(name)}
              className="flex min-h-11 items-center gap-2 rounded-md px-3 text-left text-sm text-ink hover:bg-page aria-disabled:cursor-default aria-disabled:opacity-50 aria-disabled:hover:bg-transparent aria-pressed:font-semibold"
            >
              <span aria-hidden="true" className="w-3 flex-none text-accent">
                {name === models.current ? "●" : ""}
              </span>
              <span className="truncate" title={name}>
                {name}
              </span>
            </button>
          ))}
          {!models && !problem && <p className="m-0 px-3 py-2 text-muted">Listing the models…</p>}
          {models?.available.length === 0 && <p className="m-0 px-3 py-2 text-muted">The model server serves no chat model.</p>}
          {switching && <p className="m-0 px-3 py-2 text-muted">Switching to {switching}…</p>}
          {problem && (
            <p role="alert" className="m-0 px-3 py-2 break-words text-ink">
              {problem}
            </p>
          )}
        </div>
      )}
    </div>
  );
}
