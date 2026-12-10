import { useEffect, useState, type FormEvent } from "react";
import type { IcsCalendar } from "../capture/port";
import type { Outcome } from "./EraseView";

export interface CalendarAddressActions {
  onList: () => Promise<Outcome<IcsCalendar[]>>;
  /** The address is sent once and never comes back. */
  onAdd: (name: string, address: string) => Promise<Outcome<IcsCalendar>>;
  onRemove: (id: string) => Promise<Outcome<void>>;
}

/**
 * The calendars of the ICS Extension, in the Calendar Feature's settings (ADR 0076): each secret address becomes one
 * read-only Linked Calendar. The list shows only the names.
 */
export function CalendarAddresses({ actions }: { actions: CalendarAddressActions }) {
  const { onList, onAdd, onRemove } = actions;
  const [calendars, setCalendars] = useState<IcsCalendar[] | undefined>(undefined);
  const [name, setName] = useState("");
  const [address, setAddress] = useState("");
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | undefined>(undefined);

  async function read() {
    const outcome = await onList();
    if (outcome.ok) setCalendars(outcome.value);
    else setProblem(outcome.problem);
  }

  useEffect(() => {
    void read();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  async function run(work: () => Promise<Outcome<unknown>>) {
    setBusy(true);
    const outcome = await work();
    setBusy(false);
    setProblem(outcome.ok ? undefined : outcome.problem);
    if (outcome.ok) await read();
    return outcome.ok;
  }

  async function add(event: FormEvent) {
    event.preventDefault();
    const entered = { name: name.trim(), address: address.trim() };
    if (!entered.name || !entered.address) return;
    // The address is emptied at once: it is not kept in the page.
    setAddress("");
    if (await run(() => onAdd(entered.name, entered.address))) setName("");
  }

  return (
    <section aria-label="Calendar addresses" className="flex flex-col gap-3">
      <div>
        <h3 className="hud-label m-0 mb-2 text-accent">Calendar addresses</h3>
        <p className="m-0 text-sm text-muted">
          Each secret ICS address becomes a read-only calendar in the Calendar tab. The address is stored and never shown
          again.
        </p>
      </div>
      {calendars && calendars.length === 0 && <p className="m-0 text-sm text-muted">No address yet.</p>}
      {calendars && calendars.length > 0 && (
        <ul className="m-0 flex list-none flex-col p-0">
          {calendars.map((calendar) => (
            <li key={calendar.id} className="flex items-center gap-2 border-b border-line-soft py-2">
              <span className="min-w-0 flex-1 truncate">{calendar.name}</span>
              <button
                type="button"
                aria-label={`Remove ${calendar.name}`}
                disabled={busy}
                onClick={() => void run(() => onRemove(calendar.id))}
                className="hud-button hud-button-warn"
              >
                Remove
              </button>
            </li>
          ))}
        </ul>
      )}
      <form aria-label="Add a calendar address" onSubmit={(event) => void add(event)} className="flex flex-wrap items-center gap-2">
        <input
          aria-label="Calendar name"
          placeholder="Name"
          value={name}
          onChange={(event) => setName(event.target.value)}
          className="hud-input w-40 max-w-full"
          autoComplete="off"
        />
        <input
          type="password"
          aria-label="Secret address"
          placeholder="https://…/basic.ics"
          value={address}
          onChange={(event) => setAddress(event.target.value)}
          className="hud-input w-72 max-w-full font-mono text-sm"
          autoComplete="new-password"
        />
        <button type="submit" disabled={busy || !name.trim() || !address.trim()} className="hud-button hud-button-primary">
          Add
        </button>
      </form>
      {problem && (
        <p role="alert" className="m-0 text-sm break-words text-danger">
          {problem}
        </p>
      )}
    </section>
  );
}
