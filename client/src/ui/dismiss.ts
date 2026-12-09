import { useEffect, useRef, type KeyboardEvent as ReactKeyboardEvent, type RefObject } from "react";

/**
 * Closes an open popover on Escape or a press outside `parts`, wherever the focus is. WebKit (Safari, the desktop app)
 * does not focus a button on click, so a popover that closes only on its own blur and keydown stays open there.
 */
export function useDismiss(open: boolean, parts: RefObject<HTMLElement | null>[], close: () => void) {
  const latest = useRef({ parts, close });
  useEffect(() => {
    latest.current = { parts, close };
  });
  useEffect(() => {
    if (!open) return;
    const onPointer = (event: PointerEvent) => {
      if (!latest.current.parts.some((part) => part.current?.contains(event.target as Node))) latest.current.close();
    };
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.defaultPrevented) return;
      event.preventDefault();
      latest.current.close();
    };
    document.addEventListener("pointerdown", onPointer);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("pointerdown", onPointer);
      document.removeEventListener("keydown", onKey);
    };
  }, [open]);
}

/**
 * The keys of a disclosure list of option buttons (ThemeControl, ModelControl), as the Composer's mode menu has them:
 * the arrows and Home/End move among the options, and Escape closes the list and gives the focus back to the trigger,
 * the control's first button.
 */
export function onListKeys(event: ReactKeyboardEvent<HTMLElement>, open: boolean, close: () => void) {
  if (!open) return;
  const control = event.currentTarget;
  if (event.key === "Escape") {
    event.preventDefault();
    close();
    control.querySelector<HTMLButtonElement>("button")?.focus();
    return;
  }
  const options = [...control.querySelectorAll<HTMLButtonElement>('[role="group"] button')];
  const at = options.indexOf(document.activeElement as HTMLButtonElement);
  const next =
    event.key === "ArrowDown" ? (at + 1) % options.length
    : event.key === "ArrowUp" ? (at - 1 + options.length) % options.length
    : event.key === "Home" ? 0
    : event.key === "End" ? options.length - 1
    : undefined;
  if (next === undefined || options.length === 0) return;
  event.preventDefault();
  options[next]?.focus();
}
