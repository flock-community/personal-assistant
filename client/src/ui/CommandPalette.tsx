import { useEffect, useId, useRef, useState } from "react";
import { filterCommands, type Command } from "./shortcuts";

/** The ⌘K palette: the open Sessions and the panel's actions, filtered as the user types. Esc or ⌘K closes it. */
export function CommandPalette({ commands, onClose }: { commands: Command[]; onClose: () => void }) {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(0);
  const listId = useId();
  const shown = filterCommands(commands, query);
  const current = Math.min(active, shown.length - 1);

  useEffect(() => {
    dialogRef.current?.showModal();
  }, []);

  function run(command: Command | undefined) {
    if (!command || command.disabled) return;
    onClose();
    command.run();
  }

  function step(by: number) {
    if (shown.length > 0) setActive((current + by + shown.length) % shown.length);
  }

  return (
    <dialog
      ref={dialogRef}
      aria-label="Command palette"
      className="palette hud-popover"
      onClose={onClose}
      onClick={(event) => event.target === dialogRef.current && onClose()}
    >
      <input
        autoFocus
        role="combobox"
        aria-expanded="true"
        aria-controls={listId}
        aria-activedescendant={current >= 0 ? `${listId}-${current}` : undefined}
        className="hud-input w-full flex-none text-base"
        placeholder="Search sessions and actions"
        value={query}
        onChange={(event) => {
          setQuery(event.target.value);
          setActive(0);
        }}
        onKeyDown={(event) => {
          if (event.key === "ArrowDown" || event.key === "ArrowUp") {
            event.preventDefault();
            step(event.key === "ArrowDown" ? 1 : -1);
          } else if (event.key === "Enter") {
            event.preventDefault();
            run(shown[current]);
          }
        }}
      />
      <ul id={listId} role="listbox" aria-label="Sessions and actions" className="m-0 mt-1 min-h-0 list-none overflow-y-auto p-0">
        {shown.map((command, index) => (
          <li key={command.id} role="presentation">
            {command.group !== shown[index - 1]?.group && <p className="hud-label m-0 px-3 pt-2 pb-1">{command.group}</p>}
            <div
              id={`${listId}-${index}`}
              role="option"
              aria-selected={index === current}
              aria-disabled={command.disabled}
              onMouseMove={() => setActive(index)}
              onClick={() => run(command)}
              className="hud-option palette-option"
            >
              <span className="min-w-0 flex-1 truncate">{command.label}</span>
              {command.shortcut && <kbd className="palette-keys">{command.shortcut}</kbd>}
            </div>
          </li>
        ))}
      </ul>
      {shown.length === 0 && <p className="m-0 px-3 py-2 text-sm text-muted">Nothing matches.</p>}
    </dialog>
  );
}
