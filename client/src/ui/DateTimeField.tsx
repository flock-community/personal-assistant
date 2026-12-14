import { useId, useLayoutEffect, useRef, useState, type KeyboardEvent } from "react";
import { useDismiss } from "./dismiss";
import { Icon } from "./Icon";
import { useMediaQuery } from "./motion";

/** A local date and time as the form keeps it: "2026-12-20T19:00". */
export type LocalTime = string;

const pad = (n: number) => String(n).padStart(2, "0");

const dayOf = (date: Date) => `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;

const localOf = (date: Date): LocalTime => `${dayOf(date)}T${pad(date.getHours())}:${pad(date.getMinutes())}`;

const at = (date: Date, hours: number, minutes: number) =>
  new Date(date.getFullYear(), date.getMonth(), date.getDate(), hours, minutes);

const addDays = (date: Date, days: number) =>
  new Date(date.getFullYear(), date.getMonth(), date.getDate() + days, date.getHours(), date.getMinutes());

const startOfDay = (date: Date) => at(date, 0, 0);

const WEEKDAYS = ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"];

/** A typed time, as "2026-12-20 19:00" or "2026-12-20T19:00", or a date alone at 09:00; undefined when it is neither. */
export function parseTyped(text: string): LocalTime | undefined {
  const match = /^\s*(\d{4})-(\d{1,2})-(\d{1,2})(?:[ T]+(\d{1,2}):(\d{2}))?\s*$/.exec(text);
  if (!match) return undefined;
  const [, year, month, day, hours = "9", minutes = "00"] = match;
  const date = new Date(Number(year), Number(month) - 1, Number(day), Number(hours), Number(minutes));
  const same =
    date.getFullYear() === Number(year) &&
    date.getMonth() === Number(month) - 1 &&
    date.getDate() === Number(day) &&
    date.getHours() === Number(hours);
  return same ? localOf(date) : undefined;
}

const toDate = (value: LocalTime) => {
  const parts = parseTyped(value)?.split(/[-T:]/).map(Number);
  return parts && new Date(parts[0] ?? 0, (parts[1] ?? 1) - 1, parts[2] ?? 1, parts[3] ?? 0, parts[4] ?? 0);
};

/** As the app writes a time: "Sun 20 Dec 19:00", with the year when it is not this one. */
export function shownTime(value: LocalTime, now: Date = new Date()): string | undefined {
  const date = toDate(value);
  if (!date) return undefined;
  const weekday = date.toLocaleDateString("en-GB", { weekday: "short" });
  const month = date.toLocaleDateString("en-GB", { month: "short" });
  const year = date.getFullYear() === now.getFullYear() ? "" : ` ${date.getFullYear()}`;
  return `${weekday} ${date.getDate()} ${month}${year} ${pad(date.getHours())}:${pad(date.getMinutes())}`;
}

/** The quick choices, from now: later today only while 18:00 is still ahead. */
export function quickPicks(now: Date): { label: string; value: LocalTime }[] {
  const nextMonday = addDays(now, (8 - now.getDay()) % 7 || 7);
  return [
    ...(now.getHours() < 18 ? [{ label: "Later today", value: localOf(at(now, 18, 0)) }] : []),
    { label: "Tomorrow", value: localOf(at(addDays(now, 1), 9, 0)) },
    { label: "Next Monday", value: localOf(at(nextMonday, 9, 0)) },
  ];
}

/** The days a month grid shows: whole weeks from Monday, covering the month of `month`. */
export function monthDays(month: Date): Date[] {
  const first = new Date(month.getFullYear(), month.getMonth(), 1);
  const start = addDays(first, -((first.getDay() + 6) % 7));
  const last = new Date(month.getFullYear(), month.getMonth() + 1, 0);
  const weeks = Math.ceil((((first.getDay() + 6) % 7) + last.getDate()) / 7);
  return Array.from({ length: weeks * 7 }, (_, index) => addDays(start, index));
}

/**
 * A date and time in the app's own frame, in place of the browser's datetime control, whose look no page can style.
 * The field shows the time as the app writes it and takes it typed as "2026-12-20 19:00"; its button opens quick
 * choices and a month grid. The popover sits in the top layer, so a card's cut-corner clip does not cut it off; on a
 * phone it is a modal bottom sheet instead, so it never covers the fields above it.
 */
export function DateTimeField({
  id,
  label,
  value,
  onChange,
  describedBy,
  invalid,
  now = () => new Date(),
}: {
  id: string;
  label: string;
  value: string;
  onChange: (value: string) => void;
  describedBy?: string;
  invalid?: boolean;
  now?: () => Date;
}) {
  const [typing, setTyping] = useState<string | undefined>(undefined);
  const [open, setOpen] = useState(false);
  const [grid, setGrid] = useState(false);
  const [focused, setFocused] = useState<Date>(() => startOfDay(toDate(value) ?? now()));
  const root = useRef<HTMLDivElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const field = useRef<HTMLInputElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const body = useRef<HTMLDivElement>(null);
  const sheetRef = useRef<HTMLDialogElement>(null);
  const sheet = useMediaQuery("(max-width: 639px)");
  const panelId = useId();
  const monthId = useId();
  useDismiss(open, [root], () => setOpen(false));

  const today = startOfDay(now());
  const shown = typing ?? shownTime(value, now()) ?? value;

  useLayoutEffect(() => {
    const list = panel.current;
    const anchor = root.current;
    if (!open || sheet || !list || !anchor) return;
    list.showPopover?.();
    const box = anchor.getBoundingClientRect();
    // Below the whole field, its hint and error included, or above its label: never over its own words.
    const around = (anchor.parentElement ?? anchor).getBoundingClientRect();
    const width = document.documentElement.clientWidth;
    const below = around.bottom + 4 + list.offsetHeight <= window.innerHeight;
    list.style.top = `${below ? around.bottom + 4 : Math.max(8, around.top - 4 - list.offsetHeight)}px`;
    list.style.left = `${Math.max(8, Math.min(box.left, width - list.offsetWidth - 8))}px`;
    const shut = () => setOpen(false);
    window.addEventListener("resize", shut);
    return () => window.removeEventListener("resize", shut);
  }, [open, grid, sheet]);

  useLayoutEffect(() => {
    if (open && sheet) sheetRef.current?.showModal();
  }, [open, sheet]);

  useLayoutEffect(() => {
    if (!open) return;
    const target = grid
      ? body.current?.querySelector<HTMLButtonElement>('[role="gridcell"][tabindex="0"]')
      : body.current?.querySelector<HTMLButtonElement>("button");
    target?.focus();
  }, [open, grid, focused]);

  function openPanel() {
    setFocused(startOfDay(toDate(value) ?? now()));
    setGrid(false);
    setOpen(true);
  }

  function close(focus: "trigger" | "field") {
    setOpen(false);
    requestAnimationFrame(() => (focus === "field" ? field.current : trigger.current)?.focus());
  }

  function choose(next: LocalTime) {
    onChange(next);
    close("field");
  }

  function pickDay(day: Date) {
    if (day < today) return;
    const time = toDate(value);
    choose(localOf(at(day, time?.getHours() ?? 9, time?.getMinutes() ?? 0)));
  }

  function onGridKeys(event: KeyboardEvent<HTMLDivElement>) {
    const moves: Record<string, () => Date> = {
      ArrowLeft: () => addDays(focused, -1),
      ArrowRight: () => addDays(focused, 1),
      ArrowUp: () => addDays(focused, -7),
      ArrowDown: () => addDays(focused, 7),
      Home: () => addDays(focused, -((focused.getDay() + 6) % 7)),
      End: () => addDays(focused, 6 - ((focused.getDay() + 6) % 7)),
      PageUp: () => new Date(focused.getFullYear(), focused.getMonth() - 1, Math.min(focused.getDate(), 28)),
      PageDown: () => new Date(focused.getFullYear(), focused.getMonth() + 1, Math.min(focused.getDate(), 28)),
    };
    const move = moves[event.key];
    if (!move) return;
    event.preventDefault();
    setFocused(move());
  }

  const days = monthDays(focused);
  const monthName = focused.toLocaleDateString("en-GB", {
    month: "long",
    year: "numeric",
  });

  const content = grid ? (
    <div className="datetime-month">
      <div className="datetime-month-head">
        <button
          type="button"
          aria-label="Previous month"
          onClick={() => setFocused(new Date(focused.getFullYear(), focused.getMonth() - 1, 1))}
          className="hud-button hud-button-quiet datetime-step"
        >
          <Icon name="chevron" className="h-4 w-4 rotate-90" />
        </button>
        <span id={monthId} aria-live="polite" className="datetime-month-name">
          {monthName}
        </span>
        <button
          type="button"
          aria-label="Next month"
          onClick={() => setFocused(new Date(focused.getFullYear(), focused.getMonth() + 1, 1))}
          className="hud-button hud-button-quiet datetime-step"
        >
          <Icon name="chevron" className="h-4 w-4 -rotate-90" />
        </button>
      </div>
      <div role="grid" aria-labelledby={monthId} onKeyDown={onGridKeys} className="datetime-grid">
        <div role="row" className="datetime-week">
          {WEEKDAYS.map((day) => (
            <span key={day} role="columnheader" className="datetime-weekday">
              {day}
            </span>
          ))}
        </div>
        {Array.from({ length: days.length / 7 }, (_, week) => (
          <div key={week} role="row" className="datetime-week">
            {days.slice(week * 7, week * 7 + 7).map((day) => {
              const key = dayOf(day);
              const past = day < today;
              const chosen = value.startsWith(key);
              return (
                <button
                  key={key}
                  type="button"
                  role="gridcell"
                  tabIndex={key === dayOf(focused) ? 0 : -1}
                  aria-selected={chosen}
                  aria-disabled={past || undefined}
                  aria-label={day.toLocaleDateString("en-GB", {
                    weekday: "long",
                    day: "numeric",
                    month: "long",
                  })}
                  data-outside={day.getMonth() !== focused.getMonth() || undefined}
                  data-today={key === dayOf(today) || undefined}
                  onClick={() => pickDay(day)}
                  onFocus={() => key !== dayOf(focused) && setFocused(day)}
                  className="datetime-day"
                >
                  {day.getDate()}
                </button>
              );
            })}
          </div>
        ))}
      </div>
      <p className="task-hint m-0">The time stays; change it in the field.</p>
    </div>
  ) : (
    <div
      className="datetime-picks"
      onKeyDown={(event) => {
        const options = [...event.currentTarget.querySelectorAll("button")];
        const at = options.indexOf(document.activeElement as HTMLButtonElement);
        const next =
          event.key === "ArrowDown"
            ? (at + 1) % options.length
            : event.key === "ArrowUp"
              ? (at - 1 + options.length) % options.length
              : undefined;
        if (next === undefined) return;
        event.preventDefault();
        options[next]?.focus();
      }}
    >
      {quickPicks(now()).map((pick) => (
        <button key={pick.label} type="button" onClick={() => choose(pick.value)} className="hud-option">
          <span className="flex-1">{pick.label}</span>
          <span className="datetime-pick-time font-mono">{shownTime(pick.value, now())}</span>
        </button>
      ))}
      <hr aria-hidden="true" className="row-menu-rule" />
      <button type="button" onClick={() => setGrid(true)} className="hud-option">
        <Icon name="calendar" />
        Pick a date…
      </button>
    </div>
  );

  return (
    <div
      ref={root}
      className="datetime-field"
      onKeyDown={(event) => {
        if (event.key === "Escape" && open) {
          event.preventDefault();
          event.stopPropagation();
          close("trigger");
        }
      }}
    >
      <input
        ref={field}
        id={id}
        type="text"
        autoComplete="off"
        spellCheck={false}
        value={shown}
        placeholder="2026-12-20 19:00"
        aria-describedby={describedBy}
        aria-invalid={invalid || undefined}
        onFocus={() => setTyping(value.replace("T", " "))}
        onBlur={() => setTyping(undefined)}
        onChange={(event) => {
          setTyping(event.target.value);
          onChange(parseTyped(event.target.value) ?? event.target.value);
        }}
        className="hud-input font-mono datetime-input"
      />
      <button
        ref={trigger}
        type="button"
        aria-label={`Choose: ${label}`}
        title="Choose a time"
        aria-haspopup="dialog"
        aria-expanded={open}
        aria-controls={open ? panelId : undefined}
        onClick={() => (open ? close("trigger") : openPanel())}
        className="hud-button datetime-trigger"
      >
        <Icon name="calendar" />
      </button>
      {open && !sheet && (
        <div
          ref={panel}
          id={panelId}
          role="dialog"
          aria-label={label}
          popover="manual"
          className="hud-popover datetime-panel"
        >
          <div ref={body}>{content}</div>
        </div>
      )}
      {open && sheet && (
        <dialog
          ref={sheetRef}
          id={panelId}
          aria-label={label}
          className="datetime-sheet hud-popover"
          onCancel={(event) => {
            event.preventDefault();
            close("trigger");
          }}
          onClick={(event) => event.target === event.currentTarget && close("trigger")}
        >
          <div className="datetime-sheet-head">
            <h2 className="datetime-sheet-title m-0">{label}</h2>
            <button type="button" onClick={() => close("trigger")} className="hud-button hud-button-quiet">
              <Icon name="close" />
              Close
            </button>
          </div>
          <div ref={body}>{content}</div>
        </dialog>
      )}
    </div>
  );
}
