import { useId, useState, type ReactNode } from "react";
import { persistenceKept, type PersistenceState } from "../capture/buffer";
import type { CalendarInfo, CalendarListing, Disclosure, ModelHealth, ModelList, RecalledFact, ReplyStats, SessionId } from "../capture/port";
import { AGENDA_ROWS, agendaNotice, agendaRows, agendaStart, agendaTitle } from "./agenda";
import { DISCLOSED_LABEL } from "./approvals";
import { calendarColour } from "./calendar";
import { DateStamp } from "./Clock";
import { backendStatusText, type BackendStatus } from "./Header";
import type { Posture } from "./posture";
import { Reactor } from "./Reactor";
import { REACTOR_LABEL, type ReactorState } from "./reactorState";
import { contextLevel, filledCells, meters } from "./streaming";
import { shortfallSentence } from "./memory";
import { formatClock, RecalledList } from "./Transcript";

const GAUGE_CELLS = 20;

function Section({ label, children, className = "" }: { label: string; children: ReactNode; className?: string }) {
  return (
    <section aria-label={label} className={`telemetry-section ${className}`}>
      <h2 className="hud-label m-0 mb-2 text-accent">{label}</h2>
      {children}
    </section>
  );
}

function Agenda({ calendar, calendars }: { calendar?: CalendarListing; calendars: CalendarInfo[] }) {
  const [expanded, setExpanded] = useState(false);
  const listId = useId();
  const notice = agendaNotice(calendar);
  if (notice) return <p className="m-0 font-mono text-xs text-muted">{notice}</p>;
  const events = calendar?.events ?? [];
  return (
    <>
      <ul id={listId} className="m-0 list-none p-0 font-mono text-xs whitespace-pre">
        {agendaRows(events, expanded).map((event) => (
          <li key={`${event.start} ${event.title}`} title={event.title}>
            <span className="text-muted">{agendaStart(event)} </span>
            <span
              aria-hidden="true"
              className="mr-1 inline-block h-2 w-2 align-middle"
              style={{ background: calendarColour(calendars.find((each) => each.id === event.calendarId)) }}
            />
            <span className="text-accent">{agendaTitle(event.title)}</span>
          </li>
        ))}
      </ul>
      {events.length > AGENDA_ROWS && (
        <button
          type="button"
          aria-expanded={expanded}
          aria-controls={listId}
          onClick={() => setExpanded(!expanded)}
          className="hud-link mt-1 cursor-pointer border-0 bg-transparent p-0 font-mono text-xs"
        >
          {expanded ? "show less" : "show more"}
        </button>
      )}
    </>
  );
}

function linkTone(backend: BackendStatus): string {
  switch (backend.kind) {
    case "unknown": return "";
    case "unreachable": return "text-danger";
    case "reachable": return "text-accent";
  }
}

/** The context window as a segmented gauge, with the model's pace beside it (docs/spec/streaming.md). */
function Throughput({ stats }: { stats?: ReplyStats }) {
  const shown = stats && meters(stats);
  if (!stats || !shown) return <p className="m-0 font-mono text-xs text-muted">No reply measured in this Session yet.</p>;
  const filled = filledCells(shown.contextPercent, GAUGE_CELLS);
  return (
    <div className="flex flex-col gap-2">
      <div className="flex items-baseline justify-between font-mono text-xs">
        <span className="text-muted">Context</span>
        <span className="text-ink tabular-nums">{shown.contextPercent}%</span>
      </div>
      <div aria-hidden="true" className="gauge" data-level={contextLevel(shown.contextPercent)}>
        {Array.from({ length: GAUGE_CELLS }, (_, i) => (
          <span key={i} data-on={i < filled || undefined} />
        ))}
      </div>
      <dl className="readout m-0 grid grid-cols-[auto_1fr] gap-x-3 gap-y-1">
        <dt>Rate</dt>
        <dd>{shown.tokensPerSecond} tok/s</dd>
        <dt>Prompt</dt>
        <dd>
          {stats.promptTokens.toLocaleString()} / {stats.window.toLocaleString()}
        </dd>
        <dt>Written</dt>
        <dd>{stats.completionTokens.toLocaleString()} tok</dd>
      </dl>
    </div>
  );
}

/**
 * The right rail: the reactor at size, and the readouts a HUD keeps beside the conversation. Everything here is also
 * said elsewhere (the header, the reply's own dots, Privacy Status); the rail gathers it for a glance.
 */
export function Telemetry({
  reactor,
  flow,
  showCore,
  posture,
  backend,
  models,
  memory,
  sessionId,
  persistence,
  pendingCount,
  stats,
  facts,
  disclosures,
  calendar,
  calendars = [],
  className = "",
}: {
  reactor: ReactorState;
  flow: number;
  showCore: boolean;
  posture: Posture;
  backend: BackendStatus;
  models?: ModelList;
  /** The model server's memory (ADR 0052). */
  memory?: ModelHealth;
  sessionId?: SessionId;
  persistence: PersistenceState;
  pendingCount: number;
  stats?: ReplyStats;
  /** The Facts the last reply on screen was given. */
  facts: RecalledFact[];
  /** What left the machine in the Session on screen, newest first. */
  disclosures: Disclosure[];
  calendar?: CalendarListing;
  /** The Calendars, for the colour of each Event. */
  calendars?: CalendarInfo[];
  className?: string;
}) {
  return (
    <aside aria-label="Telemetry" className={`hud-rail hud-rail-right flex-col gap-5 overflow-y-auto p-4 ${className}`}>
      {showCore && (
        <div className="core-bay flex flex-col items-center gap-2 pt-1" data-state={reactor}>
          <Reactor state={reactor} flow={flow} tokensPerSecond={stats?.tokensPerSecond} className="h-36 w-36" />
          <p className="core-state m-0 font-display text-base font-semibold tracking-[0.18em] uppercase">{REACTOR_LABEL[reactor]}</p>
        </div>
      )}
      <Section label="Systems">
        <dl className="readout m-0 grid grid-cols-[auto_1fr] gap-x-3 gap-y-1">
          <dt>Date</dt>
          <dd>
            <DateStamp />
          </dd>
          <dt>Backend</dt>
          <dd className={linkTone(backend)}>{backendStatusText(backend)}</dd>
          <dt>Model</dt>
          <dd className="truncate" title={models?.current}>
            {models?.current ?? "unknown"}
          </dd>
          <dt>Memory</dt>
          {memory?.shortfall ? (
            <dd className="text-danger" title={shortfallSentence(memory.shortfall)}>
              {memory.waiting > 0 ? `short · ${memory.waiting} waiting` : "short"}
            </dd>
          ) : (
            <dd>{memory ? "ok" : "unknown"}</dd>
          )}
          <dt>Session</dt>
          <dd className="truncate" title={sessionId}>
            {sessionId ? sessionId.slice(0, 8) : "not opened"}
          </dd>
          <dt>Stance</dt>
          <dd>{posture.toLowerCase()}</dd>
          <dt>Offline queue</dt>
          <dd className={pendingCount > 0 ? "text-pending" : ""}>
            {pendingCount} · {persistenceKept(persistence) ? "protected" : "not protected"}
          </dd>
        </dl>
      </Section>
      <Section label="Agenda">
        <Agenda calendar={calendar} calendars={calendars} />
      </Section>
      <Section label="Throughput">
        <Throughput stats={stats} />
      </Section>
      <Section label="Recall feed">
        {facts.length > 0 ? (
          <RecalledList facts={facts} label="Facts recalled for the last reply" />
        ) : (
          <p className="m-0 font-mono text-xs text-muted">The last reply drew on no earlier Fact.</p>
        )}
      </Section>
      <Section label="Egress feed">
        {disclosures.length > 0 ? (
          <ul aria-label="Left this machine in this Session" className="feed feed-egress m-0 list-none p-0">
            {disclosures.map((disclosure) => (
              <li key={disclosure.disclosureId}>
                <span className="text-ink">
                  {disclosure.connector} · {disclosure.tool}
                </span>
                <span className="block tabular-nums">
                  {formatClock(disclosure.disclosedAt)} · {DISCLOSED_LABEL[disclosure.choice]}
                </span>
              </li>
            ))}
          </ul>
        ) : (
          <p className="m-0 font-mono text-xs text-muted">Nothing left this machine in this Session.</p>
        )}
      </Section>
    </aside>
  );
}
