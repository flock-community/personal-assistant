import { useId, useRef, useState } from "react";
import type { ModelList } from "../capture/port";
import { onListKeys, useDismiss } from "./dismiss";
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
  const root = useRef<HTMLDivElement>(null);
  useDismiss(open, [root], () => setOpen(false));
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
      ref={root}
      className="relative max-w-full max-[520px]:w-full"
      onKeyDown={(event) => onListKeys(event, open, () => setOpen(false))}
      onBlur={(event) => {
        if (event.relatedTarget && !event.currentTarget.contains(event.relatedTarget)) setOpen(false);
      }}
    >
      <button
        type="button"
        aria-expanded={open}
        aria-controls={listId}
        onClick={() => void toggle()}
        className="hud-button w-44 max-w-full justify-between max-[520px]:w-full"
      >
        {/* The section's label says Model on screen; a screen reader hears it in the button's name. */}
        <span className="sr-only">Model: </span>
        <span className="truncate text-ink normal-case" title={models?.current}>
          {models?.current ?? "unknown"}
        </span>
        <span aria-hidden="true">▾</span>
      </button>
      {open && (
        <div
          id={listId}
          role="group"
          aria-label="Model"
          aria-busy={switching !== undefined}
          className={`hud-popover right-0 w-60 max-[520px]:right-auto max-[520px]:left-0 ${openUp ? "bottom-full mb-1" : "top-full mt-1"}`}
        >
          {models?.available.map((name) => (
            <button
              key={name}
              type="button"
              aria-pressed={name === models.current}
              // aria-disabled, not disabled: a disabled button drops focus, and the blur would close the list before a failed switch can say why.
              aria-disabled={switching !== undefined}
              onClick={() => void choose(name)}
              className="hud-option aria-disabled:cursor-default aria-disabled:opacity-50"
            >
              <span aria-hidden="true" className="option-pip" />
              <span className="truncate" title={name}>
                {name}
              </span>
            </button>
          ))}
          {!models && !problem && <p className="m-0 px-3 py-2 text-xs text-muted">Listing the models…</p>}
          {models?.available.length === 0 && <p className="m-0 px-3 py-2 text-xs text-muted">The model server serves no chat model.</p>}
          {switching && <p className="m-0 px-3 py-2 text-xs text-muted">Switching to {switching}…</p>}
          {problem && (
            <p role="alert" className="m-0 px-3 py-2 text-sm break-words text-danger">
              {problem}
            </p>
          )}
        </div>
      )}
    </div>
  );
}
