import { useEffect, useId, useRef, useState } from "react";
import { ariaKeys, filterCommands, nextRunnable, runnable, type Command } from "./shortcuts";

/** localStorage: set once the palette opened, which ends the cold open's "Press ⌘K" line (ColdOpen). */
const PALETTE_SEEN_KEY = "palette-seen";

/** Whether the user ever opened the palette; false when storage is unavailable. */
export function paletteSeen(): boolean {
  try {
    return localStorage.getItem(PALETTE_SEEN_KEY) === "true";
  } catch {
    return false;
  }
}

/**
 * The ⌘K palette: the open Sessions and the panel's actions, filtered as the user types. Esc or ⌘K closes it. While
 * `closing`, it plays its exit and calls `onClosed` at the end; the focus then goes back where it was before it opened.
 */
export function CommandPalette({
  commands,
  onClose,
  closing = false,
  onClosed,
}: {
  commands: Command[];
  onClose: () => void;
  closing?: boolean;
  onClosed?: () => void;
}) {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(0);
  const listId = useId();
  const shown = filterCommands(commands, query);
  // A disabled or current row is never active, so Enter always runs something; -1 when nothing can run.
  const current = runnable(shown[active]) ? active : nextRunnable(shown, -1, 1, false);
  // Runs of the same group, each a labelled group of options; an option keeps its index in [shown].
  const groups: { group: string; first: number; items: Command[] }[] = [];
  shown.forEach((command, index) => {
    const last = groups.at(-1);
    if (last && last.group === command.group) last.items.push(command);
    else groups.push({ group: command.group, first: index, items: [command] });
  });

  // Read before the first commit, where autoFocus moves the focus into the palette.
  const [opener] = useState(() => document.activeElement);
  useEffect(() => {
    return () => {
      // Only when nothing else took the focus, such as the heading of the page a command opened.
      const focus = document.activeElement;
      if (opener instanceof HTMLElement && opener.isConnected && (!focus || focus === document.body)) opener.focus();
    };
  }, [opener]);

  useEffect(() => {
    try {
      localStorage.setItem(PALETTE_SEEN_KEY, "true");
    } catch {
      // Without storage the line stays; nothing else depends on it.
    }
  }, []);

  // Opened, or opened again during its exit after a command closed it at once.
  useEffect(() => {
    const dialog = dialogRef.current;
    if (!closing && dialog && !dialog.open) dialog.showModal();
  }, [closing]);

  // The active option stays in sight as the arrows, Home and End move it.
  useEffect(() => {
    document.getElementById(`${listId}-${current}`)?.scrollIntoView?.({ block: "nearest" });
  }, [listId, current]);

  function run(command: Command | undefined) {
    if (!command || command.disabled || command.current) return;
    // At once, without the exit: the page behind must take the focus the command may move there.
    dialogRef.current?.close();
    onClose();
    command.run();
  }

  function step(by: 1 | -1) {
    const next = nextRunnable(shown, current, by);
    if (next >= 0) setActive(next);
  }

  return (
    <dialog
      aria-modal="true"
      ref={dialogRef}
      aria-label="Command palette"
      className="palette hud-popover"
      data-closing={closing || undefined}
      onCancel={(event) => {
        // Esc: the exit plays before the dialog leaves.
        event.preventDefault();
        onClose();
      }}
      onClose={onClose}
      onClick={(event) => event.target === dialogRef.current && onClose()}
      onAnimationEnd={(event) => closing && event.target === event.currentTarget && onClosed?.()}
    >
      <input
        autoFocus
        role="combobox"
        aria-expanded="true"
        aria-controls={listId}
        aria-activedescendant={current >= 0 ? `${listId}-${current}` : undefined}
        aria-keyshortcuts={ariaKeys("K")}
        aria-label="Search sessions and actions"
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
          } else if (event.key === "Home" || event.key === "End") {
            event.preventDefault();
            const next = event.key === "Home" ? nextRunnable(shown, -1, 1, false) : nextRunnable(shown, shown.length, -1, false);
            if (next >= 0) setActive(next);
          } else if (event.key === "Enter") {
            event.preventDefault();
            run(shown[current]);
          }
        }}
      />
      <ul id={listId} role="listbox" aria-label="Sessions and actions" className="m-0 mt-1 min-h-0 list-none overflow-y-auto p-0">
        {groups.map(({ group, first, items }) => (
          <li key={first} role="group" aria-labelledby={`${listId}-g${first}`}>
            <p id={`${listId}-g${first}`} className="hud-label m-0 px-3 pt-2 pb-1">
              {group}
            </p>
            <ul role="none" className="m-0 list-none p-0">
              {items.map((command, offset) => {
                const index = first + offset;
                return (
                  <li
                    key={command.id}
                    id={`${listId}-${index}`}
                    role="option"
                    aria-selected={index === current}
                    aria-disabled={command.disabled || command.current}
                    data-current={command.current || undefined}
                    onMouseMove={() => runnable(command) && setActive(index)}
                    onClick={() => run(command)}
                    className="hud-option palette-option"
                  >
                    {/* A mode, theme or model: a pip as in the model menu, filled on the one in use. */}
                    {command.current !== undefined && <span aria-hidden="true" className="option-pip" />}
                    <span className="min-w-0 flex-1 truncate">{command.label}</span>
                    {command.current && <span className="sr-only">, Current</span>}
                    {command.shortcut && <kbd className="palette-keys pointer-coarse:hidden">{command.shortcut}</kbd>}
                  </li>
                );
              })}
            </ul>
          </li>
        ))}
      </ul>
      {/* In the page from the start, so a screen reader announces the line when the last match goes. */}
      <p role="status" className={shown.length === 0 ? "m-0 px-3 py-2 text-sm text-muted" : "sr-only"}>
        {shown.length === 0 && "No matching commands"}
      </p>
      {/* The keys, for a keyboard; a touch screen has none. */}
      <p aria-hidden="true" className="m-0 mt-1 flex-none border-t border-line-soft px-3 pt-2 pb-1 text-xs text-muted pointer-coarse:hidden">
        ↑↓ to move · Enter to run · Esc to close
      </p>
    </dialog>
  );
}
