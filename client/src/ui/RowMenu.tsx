import { useId, useLayoutEffect, useRef, useState } from "react";
import { onListKeys, useDismiss } from "./dismiss";
import { Icon, type IconName } from "./Icon";

export type RowMenuItem = { label: string; icon: IconName; onSelect: () => void; danger?: boolean };

/**
 * The ⋯ button of a list row with three or more rare actions (rename, archive, erase): a disclosure list, as
 * ThemeControl has it. The list sits in the top layer (popover="manual"), so the row's cut-corner clip-path does not
 * cut it off; it stays in the row's DOM, so Tab order and the blur check still work. A danger item comes last, below a
 * rule, and only opens the row's own confirm.
 */
export function RowMenu({ label, items, disabled = false, className = "hud-button hud-button-quiet min-w-11" }: { label: string; items: RowMenuItem[]; disabled?: boolean; className?: string }) {
  const [open, setOpen] = useState(false);
  const listId = useId();
  const root = useRef<HTMLDivElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  useDismiss(open, [root], () => setOpen(false));

  useLayoutEffect(() => {
    const list = panel.current;
    const button = trigger.current;
    if (!open || !list || !button) return;
    list.showPopover?.();
    const at = button.getBoundingClientRect();
    const below = at.bottom + 4 + list.offsetHeight <= window.innerHeight;
    list.style.top = `${below ? at.bottom + 4 : at.top - 4 - list.offsetHeight}px`;
    list.style.right = `${Math.max(8, document.documentElement.clientWidth - at.right)}px`;
    // The list is placed once, from the button; a scroll or resize would leave it behind, so either closes it.
    const shut = () => setOpen(false);
    window.addEventListener("resize", shut);
    window.addEventListener("scroll", shut, true);
    return () => {
      window.removeEventListener("resize", shut);
      window.removeEventListener("scroll", shut, true);
    };
  }, [open]);

  if (items.length === 0) return null;
  const firstDanger = items.findIndex((item) => item.danger);
  return (
    <div
      ref={root}
      className="relative flex-none"
      onKeyDown={(event) => onListKeys(event, open, () => setOpen(false))}
      onBlur={(event) => {
        if (event.relatedTarget && !event.currentTarget.contains(event.relatedTarget)) setOpen(false);
      }}
    >
      <button
        ref={trigger}
        type="button"
        aria-expanded={open}
        aria-controls={listId}
        aria-label={label}
        title="Actions"
        disabled={disabled}
        onClick={() => setOpen((value) => !value)}
        className={className}
      >
        <Icon name="more" />
      </button>
      {open && (
        <div ref={panel} id={listId} role="group" aria-label={label} popover="manual" className="hud-popover row-menu">
          {items.map((item, index) => (
            <div key={item.label} className="contents">
              {index === firstDanger && index > 0 && <hr aria-hidden="true" className="row-menu-rule" />}
              <button
                type="button"
                onClick={() => {
                  setOpen(false);
                  // Focus goes back to the ⋯ button; a form or confirm the item opens takes it with its own autoFocus.
                  trigger.current?.focus();
                  item.onSelect();
                }}
                className={`hud-option${item.danger ? " hud-option-danger" : ""}`}
              >
                <Icon name={item.icon} />
                {item.label}
              </button>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
