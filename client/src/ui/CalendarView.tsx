import { useCallback, useEffect, useRef, useState, type CSSProperties, type FormEvent } from "react";
import FullCalendar, { type CalendarRef, type EventChangeInfo, type EventSourceFuncInfo } from "@fullcalendar/react";
import themePlugin from "@fullcalendar/react/themes/classic";
import dayGridPlugin from "@fullcalendar/react/daygrid";
import timeGridPlugin from "@fullcalendar/react/timegrid";
import listPlugin from "@fullcalendar/react/list";
import interactionPlugin from "@fullcalendar/react/interaction";
import enGb from "@fullcalendar/react/locales/en-gb";
import "@fullcalendar/react/skeleton.css";
import "@fullcalendar/react/themes/classic/theme.css";
import "@fullcalendar/react/themes/classic/palette.css";
import type { CalendarDraft, CalendarEvent, CalendarInfo, CalendarListing, EventDraft } from "../capture/port";
import {
  CALENDAR_COLOURS,
  addDays,
  calendarColour,
  calendarInput,
  eventDraft,
  hiddenCalendars,
  rangeDay,
  saveHiddenCalendars,
  wallNow,
  wallTime,
} from "./calendar";
import { ConfirmDialog } from "./ConfirmDialog";
import type { Outcome } from "./EraseView";
import { Icon } from "./Icon";
import { useMediaQuery } from "./motion";
import { LoadError } from "./FeaturesView";
import { SegmentedTabs, tabId } from "./SegmentedTabs";
import { ConfirmDelete } from "./TasksView";

/** What the Calendar tab asks of the backend (ADR 0077). */
export interface CalendarActions {
  /** The Events of the days `from` up to, not including, `to`. */
  onRange: (from: string, to: string) => Promise<CalendarListing>;
  onCreateCalendar: (draft: CalendarDraft) => Promise<Outcome<CalendarInfo>>;
  onEditCalendar: (id: string, draft: CalendarDraft) => Promise<Outcome<CalendarInfo>>;
  onDeleteCalendar: (id: string) => Promise<Outcome<void>>;
  onCreateEvent: (draft: EventDraft) => Promise<Outcome<CalendarEvent>>;
  onEditEvent: (id: string, draft: EventDraft) => Promise<Outcome<CalendarEvent>>;
  onDeleteEvent: (id: string) => Promise<Outcome<void>>;
}

type Editing = { kind: "new"; draft: EventDraft } | { kind: "edit"; event: CalendarEvent };

/**
 * The Calendar tab (ADR 0077): the Calendars by day, week, month or as a list, beside the list of Calendars. The user
 * creates an Event by selecting a slot, drags or resizes one, and opens one to change or delete it. An Event of a
 * read-only Calendar only opens.
 */
export function CalendarView({ calendars, actions }: { calendars: CalendarInfo[]; actions: CalendarActions }) {
  const { onRange, onEditEvent } = actions;
  const calendarRef = useRef<CalendarRef>(null);
  const [hidden, setHidden] = useState(hiddenCalendars);
  const [loaded, setLoaded] = useState(false);
  const [failed, setFailed] = useState(false);
  const [unread, setUnread] = useState(false);
  const [problem, setProblem] = useState<string | undefined>(undefined);
  const [editing, setEditing] = useState<Editing | undefined>(undefined);
  const writable = calendars.filter((calendar) => calendar.writable);
  /** A phone has no room for a week of columns: it opens on the week as a list. */
  const phone = useMediaQuery("(max-width: 639px)");
  const listView = phone ? "listWeek" : "listMonth";
  const [view, setView] = useState({ type: phone ? "listWeek" : "timeGridWeek", title: "" });
  const api = () => calendarRef.current?.getApi();
  // FullCalendar asks for events while it renders, also in a render React then throws away: only a mounted view keeps
  // what comes back, or React warns of an update on a component that never mounted. FullCalendar keeps the empty
  // answer such a render got for its range, so the mounted view asks once more.
  const mounted = useRef(false);
  useEffect(() => {
    mounted.current = true;
    calendarRef.current?.getApi().refetchEvents();
    return () => {
      mounted.current = false;
    };
  }, []);

  const events = useCallback(
    async (info: EventSourceFuncInfo) => {
      try {
        const listing = await onRange(rangeDay(info.start), rangeDay(info.end));
        if (!mounted.current) return [];
        setLoaded(true);
        setFailed(false);
        setUnread(listing.events === undefined);
        return (listing.events ?? [])
          .filter((event) => !hidden.has(event.calendarId))
          .map((event) => calendarInput(event, calendarColour(calendars.find((calendar) => calendar.id === event.calendarId))));
      } catch {
        if (mounted.current) setFailed(true);
        return [];
      }
    },
    [onRange, calendars, hidden],
  );

  const refetch = () => api()?.refetchEvents();

  function toggleShown(id: string, shown: boolean) {
    const next = new Set(hidden);
    if (shown) next.delete(id);
    else next.add(id);
    saveHiddenCalendars(next);
    setHidden(next);
  }

  /** A new Event in the first writable Calendar that shows. */
  function create(start: string, end: string, allDay: boolean) {
    const calendar = writable.find((each) => !hidden.has(each.id)) ?? writable[0];
    if (calendar) setEditing({ kind: "new", draft: { calendarId: calendar.id, title: "", start, end, allDay, location: undefined, notes: undefined } });
  }

  async function moved({ event, revert }: EventChangeInfo) {
    const stored = event.extendedProps.event as CalendarEvent;
    const start = event.start!;
    const end = event.end ?? new Date(start.getTime() + (event.allDay ? 86_400_000 : 3_600_000));
    const outcome = await onEditEvent(stored.id, { ...eventDraft(stored), start: wallTime(start, event.allDay), end: wallTime(end, event.allDay), allDay: event.allDay });
    if (outcome.ok) {
      setProblem(undefined);
      refetch();
    } else {
      revert();
      setProblem(outcome.problem);
    }
  }

  // A list on a phone is as tall as its events, not a bordered box down to the bottom of the screen.
  const shortList = phone && view.type.startsWith("list");
  const loading = !loaded && !failed;
  return (
    <section aria-label="Calendar" aria-busy={loading} className="calendar page-wide mt-4 flex min-h-0 flex-1 flex-col gap-2 px-5 pt-5 pb-3">
      {/*
        The page title is the range on show, with the moves through time beside it and the view tabs at the end. On a
        phone: the title with Previous and Next at its end, then Today and the view tabs on one row.
      */}
      <div className="view-head flex-none">
        <h2 id="view-title-calendar" aria-live="polite" className="page-heading min-w-0 max-sm:flex-1">
          {view.title || "Calendar"}
        </h2>
        <div className="flex items-center gap-1">
          <button type="button" aria-label="Previous" onClick={() => api()?.prev()} className="hud-button hud-button-quiet min-h-9 pointer-coarse:min-h-11">
            <Icon name="chevron" className="h-4 w-4 rotate-90" />
          </button>
          <button type="button" aria-label="Next" onClick={() => api()?.next()} className="hud-button hud-button-quiet min-h-9 pointer-coarse:min-h-11">
            <Icon name="chevron" className="h-4 w-4 -rotate-90" />
          </button>
        </div>
        <div className="flex basis-full items-center gap-2 sm:contents">
          <button type="button" onClick={() => api()?.today()} className="hud-button hud-button-quiet min-h-9 pointer-coarse:min-h-11 text-sm sm:-ml-2">
            Today
          </button>
          <SegmentedTabs
            className="ml-auto"
            label="Calendar view"
            panelId="calendar-panel"
            idPrefix="calendar"
            tabs={[
              { id: "timeGridDay", label: "Day" },
              { id: "timeGridWeek", label: "Week" },
              { id: "dayGridMonth", label: "Month" },
              { id: listView, label: "List" },
            ]}
            selected={view.type}
            onSelect={(type) => api()?.changeView(type)}
          />
        </div>
      </div>
      <div className="flex min-h-0 flex-1 flex-col gap-4 sm:flex-row">
        <CalendarList
          calendars={calendars}
          hidden={hidden}
          actions={actions}
          onShown={toggleShown}
          onNewEvent={
            writable.length > 0
              ? () => {
                  const start = new Date(wallNow(new Date()).setUTCMinutes(0, 0, 0));
                  create(wallTime(start, false), wallTime(new Date(start.getTime() + 3_600_000), false), false);
                }
              : undefined
          }
        />
        <div className="flex min-h-0 min-w-0 flex-1 flex-col gap-2">
          {loading && (
            <p role="status" className="m-0 flex items-center gap-2 text-sm text-muted">
              <span aria-hidden="true" className="skeleton h-2 w-16" />
              Loading the calendar…
            </p>
          )}
          {failed && (
            <LoadError text="The calendar could not be read. Check that the backend is running." onRetry={async () => refetch()} />
          )}
          {problem && (
            <p role="alert" className="m-0 text-sm break-words text-danger">
              {problem}
            </p>
          )}
          {unread && !failed && (
            <p role="status" className="m-0 text-sm text-muted">
              The calendar has not been read yet. Its events show here once the backend has fetched it.
            </p>
          )}
          <div
            id="calendar-panel"
            role="tabpanel"
            aria-labelledby={tabId("calendar", view.type)}
            className={`calendar-grid min-h-0 ${shortList ? "" : "min-h-[24rem] flex-1"}`}
            data-view={view.type}
          >
            <FullCalendar
              ref={calendarRef}
              plugins={[themePlugin, dayGridPlugin, timeGridPlugin, listPlugin, interactionPlugin]}
              initialView={view.type}
              headerToolbar={false}
              // FullCalendar reports its first range while it renders, before this view has mounted: set it just after.
              datesSet={({ view: shown }) => queueMicrotask(() => setView({ type: shown.type, title: shown.title }))}
              timeZone="UTC"
              now={() => wallNow(new Date())}
              // Day first ("7–13 December 2026"), as Mail and the Audit write dates.
              locale={enGb}
              firstDay={1}
              nowIndicator
              navLinks
              dayMaxEvents
              scrollTime="07:00:00"
              height={shortList ? "auto" : "100%"}
              views={{ listWeek: { titleFormat: { year: "numeric", month: "short", day: "numeric" } } }}
              eventTimeFormat={{ hour: "2-digit", minute: "2-digit", hour12: false }}
              slotHeaderFormat={{ hour: "2-digit", minute: "2-digit", hour12: false }}
              events={events}
              noEventsClass="fc-list-empty"
              noEventsContent={loaded ? <p className="m-0 text-sm text-muted">Nothing on the calendar in this range.</p> : <></>}
              selectable={writable.length > 0}
              selectMirror
              select={(info) => {
                api()?.unselect();
                create(wallTime(info.start, info.allDay), wallTime(info.end, info.allDay), info.allDay);
              }}
              editable
              eventDrop={(info) => void moved(info)}
              eventResize={(info) => void moved(info)}
              eventClick={({ event }) => setEditing({ kind: "edit", event: event.extendedProps.event as CalendarEvent })}
              eventDidMount={({ el, event }) => {
                // The mirror of a selection has no Event behind it.
                const location = (event.extendedProps.event as CalendarEvent | undefined)?.location;
                el.title = location ? `${event.title} · ${location}` : event.title;
              }}
            />
          </div>
        </div>
      </div>
      {editing && (
        <EventDialog
          key={editing.kind === "edit" ? editing.event.id : "new"}
          editing={editing}
          calendars={calendars}
          actions={actions}
          onDone={() => {
            setEditing(undefined);
            setProblem(undefined);
            refetch();
          }}
          onClose={() => setEditing(undefined)}
        />
      )}
    </section>
  );
}

/** The Calendars beside the views: show or hide each, its colour, whether the assistant reads it. Only a Local
 * Calendar is renamed or removed here; a Linked one is removed in its Extension's settings. */
function CalendarList({
  calendars,
  hidden,
  actions,
  onShown,
  onNewEvent,
}: {
  calendars: CalendarInfo[];
  hidden: Set<string>;
  actions: CalendarActions;
  onShown: (id: string, shown: boolean) => void;
  onNewEvent?: () => void;
}) {
  const { onCreateCalendar, onEditCalendar, onDeleteCalendar } = actions;
  const [unfolded, setUnfolded] = useState(false);
  const [adding, setAdding] = useState(false);
  const [renaming, setRenaming] = useState<string | undefined>(undefined);
  const [removing, setRemoving] = useState<CalendarInfo | undefined>(undefined);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | undefined>(undefined);

  async function run<T>(work: () => Promise<Outcome<T>>): Promise<boolean> {
    setBusy(true);
    const outcome = await work();
    setBusy(false);
    setProblem(outcome.ok ? undefined : outcome.problem);
    return outcome.ok;
  }

  const edit = (calendar: CalendarInfo, change: Partial<CalendarDraft>) =>
    run(() => onEditCalendar(calendar.id, { name: calendar.name, colour: calendar.colour, assistantReads: calendar.assistantReads, ...change }));

  return (
    <nav aria-label="Calendars" className="flex max-h-56 flex-none flex-col gap-2 overflow-y-auto sm:max-h-none sm:w-60">
      {onNewEvent && (
        <button type="button" onClick={onNewEvent} className="hud-button hud-button-primary flex items-center justify-center gap-2">
          <Icon name="plus" />
          New event
        </button>
      )}
      <h3 className="hud-label m-0 mt-2 text-accent max-sm:sr-only">Calendars</h3>
      <button type="button" aria-expanded={unfolded} onClick={() => setUnfolded(!unfolded)} className="hud-button hud-button-quiet sm:hidden">
        Calendars ({calendars.length})
        <Icon name="chevron" className={`h-4 w-4 ${unfolded ? "" : "-rotate-90"}`} />
      </button>
      <ul className={`m-0 flex list-none flex-col gap-1 p-0 ${unfolded ? "" : "max-sm:hidden"}`}>
        {calendars.map((calendar) => {
          const colour = calendarColour(calendar);
          const local = calendar.extension === undefined;
          return (
            <li key={calendar.id} className="flex flex-col gap-1 border-b border-line-soft py-2">
              {renaming === calendar.id ? (
                <NameForm
                  label={`Rename ${calendar.name}`}
                  initial={calendar.name}
                  busy={busy}
                  onSubmit={async (name) => (await edit(calendar, { name })) && setRenaming(undefined)}
                  onClose={() => setRenaming(undefined)}
                />
              ) : (
                <div className="flex items-center gap-2">
                  <input
                    type="checkbox"
                    aria-label={`Show ${calendar.name}`}
                    checked={!hidden.has(calendar.id)}
                    onChange={(event) => onShown(calendar.id, event.target.checked)}
                    className="task-done"
                    style={{ accentColor: colour, "--check": colour } as CSSProperties}
                  />
                  <span className="min-w-0 flex-1 truncate" title={calendar.name}>
                    {calendar.name}
                  </span>
                  <ColourInput label={`Colour of ${calendar.name}`} value={colour} disabled={busy} onChange={(next) => void edit(calendar, { colour: next })} />
                  {local && (
                    <>
                      <button type="button" aria-label={`Rename ${calendar.name}`} title="Rename" disabled={busy} onClick={() => setRenaming(calendar.id)} className="task-action">
                        <Icon name="pencil" />
                      </button>
                      <button type="button" aria-label={`Remove ${calendar.name}`} title="Remove" disabled={busy} onClick={() => setRemoving(calendar)} className="task-action task-action-danger">
                        <Icon name="trash" />
                      </button>
                    </>
                  )}
                </div>
              )}
              <label className="flex items-center gap-2 pl-6 text-xs text-muted">
                <input
                  type="checkbox"
                  role="switch"
                  aria-label={`The assistant reads ${calendar.name}`}
                  checked={calendar.assistantReads}
                  aria-checked={calendar.assistantReads}
                  disabled={busy}
                  onChange={(event) => void edit(calendar, { assistantReads: event.target.checked })}
                  className="settings-switch"
                />
                The assistant reads it
              </label>
              {!calendar.writable && <span className="pl-6 text-xs text-muted">Read only</span>}
            </li>
          );
        })}
      </ul>
      {adding ? (
        <NameForm
          label="New calendar"
          busy={busy}
          onSubmit={async (name) =>
            (await run(() => onCreateCalendar({ name, colour: CALENDAR_COLOURS[calendars.length % CALENDAR_COLOURS.length], assistantReads: true }))) && setAdding(false)
          }
          onClose={() => setAdding(false)}
        />
      ) : (
        <button type="button" disabled={busy} onClick={() => setAdding(true)} className={`hud-button flex items-center justify-center gap-2 ${unfolded ? "" : "max-sm:hidden"}`}>
          <Icon name="plus" />
          Add calendar
        </button>
      )}
      {problem && (
        <p role="alert" className="m-0 text-sm break-words text-danger">
          {problem}
        </p>
      )}
      {removing && (
        <ConfirmDialog label={`Remove ${removing.name}`} onClose={() => setRemoving(undefined)}>
          <p className="m-0">Its Events are deleted with it. This cannot be undone.</p>
          <div className="flex gap-2">
            <button
              type="button"
              onClick={() => {
                const id = removing.id;
                setRemoving(undefined);
                void run(() => onDeleteCalendar(id));
              }}
              className="hud-button hud-button-danger"
            >
              Remove
            </button>
            <button type="button" onClick={() => setRemoving(undefined)} className="hud-button" autoFocus>
              Cancel
            </button>
          </div>
        </ConfirmDialog>
      )}
    </nav>
  );
}

/** A name to add or rename a Calendar. */
function NameForm({ label, initial = "", busy, onSubmit, onClose }: { label: string; initial?: string; busy: boolean; onSubmit: (name: string) => void; onClose: () => void }) {
  const [name, setName] = useState(initial);
  return (
    <form
      aria-label={label}
      onSubmit={(event) => {
        event.preventDefault();
        if (name.trim()) onSubmit(name.trim());
      }}
      onKeyDown={(event) => event.key === "Escape" && onClose()}
      className="flex flex-col gap-2"
    >
      <input aria-label="Calendar name" placeholder="Calendar name" value={name} onChange={(event) => setName(event.target.value)} className="hud-input" autoComplete="off" autoFocus />
      <div className="flex gap-2">
        <button type="submit" disabled={busy || !name.trim()} className="hud-button">
          {initial ? "Save" : "Add"}
        </button>
        <button type="button" onClick={onClose} className="hud-button">
          Cancel
        </button>
      </div>
    </form>
  );
}

/** The colour picker saves once the user has picked: the native change event, not each input while they drag. */
function ColourInput({ label, value, disabled, onChange }: { label: string; value: string; disabled: boolean; onChange: (colour: string) => void }) {
  const ref = useRef<HTMLInputElement>(null);
  const changed = useRef(onChange);
  changed.current = onChange;
  useEffect(() => {
    const input = ref.current;
    const listener = () => input && changed.current(input.value);
    input?.addEventListener("change", listener);
    return () => input?.removeEventListener("change", listener);
  }, []);
  useEffect(() => {
    if (ref.current) ref.current.value = value;
  }, [value]);
  return <input ref={ref} type="color" aria-label={label} title="Colour" defaultValue={value} disabled={disabled} className="calendar-swatch" />;
}

/** A new Event, or one to change or delete; an Event that cannot be written only shows. */
function EventDialog({
  editing,
  calendars,
  actions,
  onDone,
  onClose,
}: {
  editing: Editing;
  calendars: CalendarInfo[];
  actions: CalendarActions;
  onDone: () => void;
  onClose: () => void;
}) {
  const writable = calendars.filter((each) => each.writable);
  if (editing.kind === "new") return <EventForm initial={editing.draft} calendars={writable} actions={actions} onDone={onDone} onClose={onClose} />;
  if (!editing.event.writable) return <EventDetails event={editing.event} calendars={calendars} onClose={onClose} />;
  return <EventForm event={editing.event} initial={eventDraft(editing.event)} calendars={writable} actions={actions} onDone={onDone} onClose={onClose} />;
}

function EventForm({
  event,
  initial,
  calendars,
  actions,
  onDone,
  onClose,
}: {
  event?: CalendarEvent;
  initial: EventDraft;
  calendars: CalendarInfo[];
  actions: CalendarActions;
  onDone: () => void;
  onClose: () => void;
}) {
  const [title, setTitle] = useState(initial.title);
  const [allDay, setAllDay] = useState(initial.allDay);
  const [start, setStart] = useState(initial.start);
  // An all-day Event shows its last day; the draft's end is the day after.
  const [end, setEnd] = useState(initial.allDay ? max(initial.start, addDays(initial.end, -1)) : initial.end);
  const [location, setLocation] = useState(initial.location ?? "");
  const [notes, setNotes] = useState(initial.notes ?? "");
  const [calendarId, setCalendarId] = useState(initial.calendarId);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | undefined>(undefined);
  const [deleting, setDeleting] = useState(false);
  const inOrder = allDay ? end >= start : end > start;

  // The times a switch to all day drops, to put back when it is switched off again.
  const [times, setTimes] = useState(initial.allDay ? ["09:00", "10:00"] : [initial.start.slice(11), initial.end.slice(11)]);

  function switchAllDay(on: boolean) {
    setAllDay(on);
    if (on) setTimes([start.slice(11), end.slice(11)]);
    setStart(on ? start.slice(0, 10) : `${start}T${times[0]}`);
    setEnd(on ? max(start.slice(0, 10), end.slice(0, 10)) : `${end}T${times[1]}`);
  }

  async function finish(work: () => Promise<Outcome<unknown>>) {
    setBusy(true);
    const outcome = await work();
    setBusy(false);
    if (outcome.ok) onDone();
    else setProblem(outcome.problem);
  }

  function submit(submitted: FormEvent) {
    submitted.preventDefault();
    if (!title.trim() || !inOrder) return;
    const draft: EventDraft = {
      calendarId,
      title: title.trim(),
      start,
      end: allDay ? addDays(end, 1) : end,
      allDay,
      location: location.trim() || undefined,
      notes: notes.trim() || undefined,
    };
    void finish(() => (event ? actions.onEditEvent(event.id, draft) : actions.onCreateEvent(draft)));
  }

  const timeType = allDay ? "date" : "datetime-local";
  return (
    <ConfirmDialog label={event ? "Edit event" : "New event"} onClose={onClose}>
      <form aria-label={event ? "Edit event" : "New event"} onSubmit={submit} className="flex flex-col gap-3">
        <input aria-label="Title" placeholder="Title" value={title} onChange={(change) => setTitle(change.target.value)} className="hud-input" autoComplete="off" autoFocus />
        <label className="flex items-center gap-2 text-sm">
          <input type="checkbox" aria-label="All day" checked={allDay} onChange={(change) => switchAllDay(change.target.checked)} className="task-done" />
          All day
        </label>
        <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
          <label className="flex flex-col gap-1 text-sm text-muted">
            Start
            <input type={timeType} aria-label="Start" value={start} onChange={(change) => setStart(change.target.value)} className="hud-input text-ink" required />
          </label>
          <label className="flex flex-col gap-1 text-sm text-muted">
            {allDay ? "Last day" : "End"}
            <input type={timeType} aria-label="End" value={end} min={start} onChange={(change) => setEnd(change.target.value)} className="hud-input text-ink" aria-invalid={!inOrder || undefined} required />
          </label>
        </div>
        {!inOrder && <p className="m-0 text-sm text-danger">The end comes before the start.</p>}
        <input aria-label="Place" placeholder="Place (optional)" value={location} onChange={(change) => setLocation(change.target.value)} className="hud-input" autoComplete="off" />
        <textarea aria-label="Notes" placeholder="Notes (optional)" value={notes} onChange={(change) => setNotes(change.target.value)} rows={3} className="hud-input" />
        <label className="flex flex-col gap-1 text-sm text-muted">
          Calendar
          <select aria-label="Calendar" value={calendarId} onChange={(change) => setCalendarId(change.target.value)} className="hud-input text-ink">
            {calendars.map((calendar) => (
              <option key={calendar.id} value={calendar.id}>
                {calendar.name}
              </option>
            ))}
          </select>
        </label>
        {problem && (
          <p role="alert" className="m-0 text-sm break-words text-danger">
            {problem}
          </p>
        )}
        {deleting && event ? (
          <ConfirmDelete question={`Delete “${event.title}”?`} onDelete={() => void finish(() => actions.onDeleteEvent(event.id))} onCancel={() => setDeleting(false)} />
        ) : (
          <div className="flex flex-wrap gap-2">
            <button type="submit" disabled={busy || !title.trim() || !inOrder} className="hud-button hud-button-primary">
              {event ? "Save" : "Add"}
            </button>
            <button type="button" onClick={onClose} className="hud-button">
              Cancel
            </button>
            {event && (
              <button type="button" disabled={busy} onClick={() => setDeleting(true)} className="hud-button hud-button-danger ml-auto">
                Delete
              </button>
            )}
          </div>
        )}
      </form>
    </ConfirmDialog>
  );
}

/** An Event the user cannot change here: of a read-only Calendar, or with attendees in a Linked one. */
function EventDetails({ event, calendars, onClose }: { event: CalendarEvent; calendars: CalendarInfo[]; onClose: () => void }) {
  const calendar = calendars.find((each) => each.id === event.calendarId);
  const draft = eventDraft(event);
  const last = event.allDay ? addDays(draft.end, -1) : draft.end;
  const when = event.allDay
    ? `${last > draft.start ? `${draft.start} to ${last}` : draft.start}, all day`
    : `${draft.start.replace("T", " ")} to ${last.replace("T", " ")}`;
  const rows: [string, string | undefined][] = [
    ["When", when],
    ["Place", event.location],
    ["Calendar", calendar?.name],
    ["Notes", event.notes],
  ];
  return (
    <ConfirmDialog label="Event details" onClose={onClose}>
      <p className="m-0 text-lg break-words">{event.title}</p>
      <dl className="m-0 grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 text-sm">
        {rows
          .filter(([, value]) => value)
          .map(([term, value]) => (
            <div key={term} className="contents">
              <dt className="text-muted">{term}</dt>
              <dd className="m-0 break-words whitespace-pre-wrap">{value}</dd>
            </div>
          ))}
        {event.attendees && event.attendees.length > 0 && (
          <>
            <dt className="text-muted">Attendees</dt>
            <dd className="m-0">
              <ul aria-label="Attendees" className="m-0 list-none p-0">
                {event.attendees.map((attendee) => (
                  <li key={attendee} className="break-words">
                    {attendee}
                  </li>
                ))}
              </ul>
            </dd>
          </>
        )}
      </dl>
      <p className="m-0 text-sm text-muted">
        {calendar?.writable ? "It has attendees, so it is changed at its Connector." : "This calendar is read only."}
      </p>
      <div className="flex gap-2">
        <button type="button" onClick={onClose} className="hud-button" autoFocus>
          Close
        </button>
      </div>
    </ConfirmDialog>
  );
}

const max = (a: string, b: string) => (a > b ? a : b);
