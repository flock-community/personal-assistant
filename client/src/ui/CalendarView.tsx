import { useCallback, useState } from "react";
import FullCalendar, { type EventSourceFuncInfo } from "@fullcalendar/react";
import themePlugin from "@fullcalendar/react/themes/classic";
import dayGridPlugin from "@fullcalendar/react/daygrid";
import timeGridPlugin from "@fullcalendar/react/timegrid";
import listPlugin from "@fullcalendar/react/list";
import "@fullcalendar/react/skeleton.css";
import "@fullcalendar/react/themes/classic/theme.css";
import "@fullcalendar/react/themes/classic/palette.css";
import type { CalendarListing } from "../capture/port";
import { calendarInput, rangeDay, wallNow } from "./calendar";

export interface CalendarViewProps {
  /** The events of the days `from` up to, not including, `to`. */
  onRange: (from: string, to: string) => Promise<CalendarListing>;
}

/**
 * The Calendar tab (ADR 0023): the user's calendar by day, week, month or as a list. Read-only; the ICS address
 * cannot change the calendar, and nothing here reaches the model.
 */
export function CalendarView({ onRange }: CalendarViewProps) {
  const [configured, setConfigured] = useState<boolean | undefined>(undefined);
  const [failed, setFailed] = useState(false);
  const [unread, setUnread] = useState(false);

  const events = useCallback(
    async (info: EventSourceFuncInfo) => {
      try {
        const listing = await onRange(rangeDay(info.start), rangeDay(info.end));
        setFailed(false);
        setConfigured(listing.configured);
        setUnread(listing.events === undefined);
        return (listing.events ?? []).map(calendarInput);
      } catch {
        setFailed(true);
        return [];
      }
    },
    [onRange],
  );

  if (configured === false) {
    return (
      <article aria-label="Calendar" className="page hud-frame">
        <p aria-hidden="true" className="hud-label page-kicker">
          Calendar <span className="text-accent">//</span> off
        </p>
        <h2 className="page-heading">No calendar is connected</h2>
        <p className="m-0 text-muted">
          The Calendar tab reads your calendar from its secret iCal address. Set <code>CALENDAR_ICS_URL</code> and restart
          the backend.
        </p>
      </article>
    );
  }

  return (
    <section aria-label="Calendar" className="calendar flex min-h-0 flex-1 flex-col gap-2 px-4 py-3">
      {failed && (
        <p role="alert" className="m-0 text-sm text-danger">
          The calendar could not be listed. Check the backend and try again.
        </p>
      )}
      {unread && !failed && (
        <p role="status" className="m-0 text-sm text-muted">
          The calendar has not been read yet.
        </p>
      )}
      <div className="min-h-0 flex-1">
        <FullCalendar
          plugins={[themePlugin, dayGridPlugin, timeGridPlugin, listPlugin]}
          initialView="timeGridWeek"
          headerToolbar={{ start: "prev,next today", center: "title", end: "timeGridDay,timeGridWeek,dayGridMonth,listMonth" }}
          buttons={{ timeGridDay: { text: "Day" }, timeGridWeek: { text: "Week" }, dayGridMonth: { text: "Month" }, listMonth: { text: "List" } }}
          timeZone="UTC"
          now={() => wallNow(new Date())}
          firstDay={1}
          nowIndicator
          navLinks
          dayMaxEvents
          scrollTime="07:00:00"
          height="100%"
          eventTimeFormat={{ hour: "2-digit", minute: "2-digit", hour12: false }}
          slotHeaderFormat={{ hour: "2-digit", minute: "2-digit", hour12: false }}
          events={events}
          eventDidMount={({ el, event }) => {
            const location = event.extendedProps.location as string | undefined;
            el.title = location ? `${event.title} · ${location}` : event.title;
          }}
        />
      </div>
    </section>
  );
}
