import { useRef, type KeyboardEvent, type ReactNode } from "react";

export interface SegmentedTab<T extends string> {
  id: T;
  label: ReactNode;
}

/**
 * One segmented control for the app: a row (or column) of quiet HUD buttons as an ARIA tablist. The selected tab is
 * the only one in the tab order; the arrow keys, Home and End move between the tabs and select the one they reach.
 * With `manual` they only move focus, and Enter or Space selects: for tabs whose selection loads something.
 * With `idPrefix` every tab gets the id `tabId(idPrefix, tab)`; with `panelId` every tab controls the element with
 * that id, which the caller renders as a tabpanel labelled by the selected tab's id. The `underline` variant marks the selected tab with an accent rule instead of a box: only for the
 * sections inside a detail (a Feature's), below the view's own boxed tabs. A view's top-level tabs are boxed, in its
 * .view-head row.
 */
/** The id of a tab of a `SegmentedTabs` with this `idPrefix`: what its tabpanel's `aria-labelledby` names. */
export function tabId(idPrefix: string, tab: string): string {
  // A folder query can hold spaces, which an id cannot.
  return `${idPrefix}-tab-${encodeURIComponent(tab)}`;
}

export function SegmentedTabs<T extends string>({
  label,
  tabs,
  selected,
  onSelect,
  vertical = false,
  manual = false,
  rows = false,
  variant = "box",
  panelId,
  idPrefix,
  className = "",
}: {
  label: string;
  tabs: readonly SegmentedTab<T>[];
  selected: T | undefined;
  onSelect: (id: T) => void;
  vertical?: boolean;
  manual?: boolean;
  /** Drawn as the Sessions rail's rows, the selected one as its current row: for a vertical list of places. */
  rows?: boolean;
  variant?: "box" | "underline";
  panelId?: string;
  idPrefix?: string;
  className?: string;
}) {
  const listRef = useRef<HTMLDivElement>(null);
  const current = Math.max(
    0,
    tabs.findIndex((tab) => tab.id === selected),
  );

  function onKeyDown(event: KeyboardEvent) {
    const back = vertical ? "ArrowUp" : "ArrowLeft";
    const forward = vertical ? "ArrowDown" : "ArrowRight";
    const at = tabs.findIndex((tab) => tab.id === (event.target as HTMLElement).dataset.tab);
    if (at < 0) return;
    let to: number;
    if (event.key === back) to = (at - 1 + tabs.length) % tabs.length;
    else if (event.key === forward) to = (at + 1) % tabs.length;
    else if (event.key === "Home") to = 0;
    else if (event.key === "End") to = tabs.length - 1;
    else return;
    event.preventDefault();
    if (!manual) onSelect(tabs[to]!.id);
    listRef.current?.querySelectorAll<HTMLButtonElement>('[role="tab"]')[to]?.focus();
  }

  return (
    <div
      ref={listRef}
      role="tablist"
      aria-label={label}
      aria-orientation={vertical ? "vertical" : "horizontal"}
      onKeyDown={onKeyDown}
      data-variant={variant === "box" ? undefined : variant}
      className={`segmented-tabs ${vertical ? "segmented-tabs-vertical" : ""} ${className}`}
    >
      {tabs.map((tab, index) => (
        <button
          key={tab.id}
          type="button"
          role="tab"
          id={idPrefix ? tabId(idPrefix, tab.id) : undefined}
          data-tab={tab.id}
          aria-controls={panelId}
          aria-selected={tab.id === selected}
          tabIndex={index === current ? 0 : -1}
          onClick={() => onSelect(tab.id)}
          className={rows ? "nav-row" : "hud-button hud-button-quiet"}
        >
          {tab.label}
        </button>
      ))}
    </div>
  );
}
