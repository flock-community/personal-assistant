import { useId, useState, type ReactNode } from "react";
import type { ModelHealth } from "../capture/port";
import { memoryLightText, shortfallSentence } from "./memory";
import { useAssistantName } from "./assistantName";
import { Clock } from "./Clock";
import { DesktopUpdate } from "./DesktopUpdate";
import { Reactor } from "./Reactor";
import type { ReactorState } from "./reactorState";
import { ThemeControl } from "./ThemeControl";
import type { Theme } from "./theme";

export type BackendStatus = { kind: "unknown" } | { kind: "unreachable" } | { kind: "reachable"; at: string };

// The client knows a request failed, never why (Unreachable carries no
// reason). Claiming Asleep would be a false claim under the threat model.
export function backendStatusText(status: BackendStatus): string {
  switch (status.kind) {
    case "unknown":
      return "Not contacted";
    case "unreachable":
      return "Unreachable";
    case "reachable":
      return `Reachable ${status.at}`;
  }
}

export interface HeaderProps {
  title: string;
  /** The small reactor is left out at the cold open, where the large one is the page. */
  showReactor: boolean;
  reactor: ReactorState;
  flow: number;
  tokensPerSecond: number;
  backend: BackendStatus;
  pendingCount: number;
  /** The model server's memory (ADR 0028): the light shows while a shortfall stands. */
  memory?: ModelHealth;
  theme: Theme;
  onThemeChange: (theme: Theme) => void;
  sessionsOpen: boolean;
  onToggleSessions: () => void;
  telemetryOpen: boolean;
  onToggleTelemetry: () => void;
  /** The settings page (ADR 0036). */
  settingsOpen: boolean;
  onToggleSettings: () => void;
}

/** A drawer toggle: an icon on a phone, the word beside it from sm up. The word is the name either way. */
function DrawerToggle({
  label,
  open,
  onToggle,
  className,
  icon,
}: {
  label: string;
  open: boolean;
  onToggle: () => void;
  className: string;
  icon: ReactNode;
}) {
  return (
    <button type="button" aria-expanded={open} onClick={onToggle} className={`hud-button hud-button-quiet min-w-11 flex-none ${className}`}>
      <svg aria-hidden="true" viewBox="0 0 16 16" className="h-4 w-4 flex-none">
        {icon}
      </svg>
      <span className="sr-only sm:not-sr-only">{label}</span>
    </button>
  );
}

export function Header({
  title,
  showReactor,
  reactor,
  flow,
  tokensPerSecond,
  backend,
  pendingCount,
  memory,
  theme,
  onThemeChange,
  sessionsOpen,
  onToggleSessions,
  telemetryOpen,
  onToggleTelemetry,
  settingsOpen,
  onToggleSettings,
}: HeaderProps) {
  const name = useAssistantName();
  const [memoryOpen, setMemoryOpen] = useState(false);
  const memoryId = useId();
  const shortfall = memory?.shortfall;
  return (
    <header className="hud-header relative z-30 flex-none">
      <div className="flex min-h-14 items-center gap-2 px-4 py-1.5">
        {showReactor ? (
          <Reactor state={reactor} flow={flow} tokensPerSecond={tokensPerSecond} className="h-10 w-10 flex-none" />
        ) : (
          <span aria-hidden="true" className="brand-mark h-10 w-10 flex-none" />
        )}
        <div className="min-w-0 flex-1">
          <p aria-hidden="true" className="hud-label m-0 truncate leading-tight">
            {name} <span className="hidden sm:inline"><span className="text-accent">//</span> Session</span>
          </p>
          <h1 className="m-0 truncate font-display text-lg leading-tight font-semibold tracking-[0.06em] text-ink uppercase sm:text-xl">
            {title}
          </h1>
        </div>
        <DrawerToggle
          label="Sessions"
          open={sessionsOpen}
          onToggle={onToggleSessions}
          className="md:hidden"
          icon={<path d="M2 3.5h12M2 8h12M2 12.5h8" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="square" />}
        />
        <DrawerToggle
          label="Telemetry"
          open={telemetryOpen}
          onToggle={onToggleTelemetry}
          className="lg:hidden"
          icon={<path d="M2 14V9M6 14V5M10 14V7M14 14V2" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="square" />}
        />
        <DesktopUpdate />
        <button
          type="button"
          aria-pressed={settingsOpen}
          aria-label="Settings"
          title="Settings"
          onClick={onToggleSettings}
          className="hud-button hud-button-quiet min-w-11 flex-none"
        >
          <svg aria-hidden="true" viewBox="0 0 16 16" className="h-4 w-4 flex-none">
            <path
              d="M6.9 1.5h2.2l.4 1.8 1.3.6 1.6-1 1.6 1.6-1 1.6.6 1.3 1.8.4v2.2l-1.8.4-.6 1.3 1 1.6-1.6 1.6-1.6-1-1.3.6-.4 1.8H6.9l-.4-1.8-1.3-.6-1.6 1-1.6-1.6 1-1.6-.6-1.3-1.8-.4V6.9l1.8-.4.6-1.3-1-1.6 1.6-1.6 1.6 1 1.3-.6z"
              fill="none"
              stroke="currentColor"
              strokeWidth="1.25"
              strokeLinejoin="round"
            />
            <circle cx="8" cy="8" r="2.25" fill="none" stroke="currentColor" strokeWidth="1.5" />
          </svg>
        </button>
        <ThemeControl theme={theme} onChange={onThemeChange} />
      </div>
      <div className="ticker flex h-7 items-center gap-4 overflow-hidden border-t border-line-soft px-4 font-mono text-[0.6875rem] tracking-[0.12em] whitespace-nowrap text-muted uppercase">
        <span data-link={backend.kind} className="link-status">
          {backendStatusText(backend)}
        </span>
        {pendingCount > 0 && <span className="text-pending">{pendingCount} pending</span>}
        {shortfall && memory && (
          <button
            type="button"
            aria-expanded={memoryOpen}
            aria-controls={memoryId}
            aria-label={`Model out of memory: ${memoryLightText(memory.waiting)}`}
            onClick={() => setMemoryOpen((open) => !open)}
            className="memory-light"
            title={shortfallSentence(shortfall)}
          >
            {memoryLightText(memory.waiting)}
          </button>
        )}
        <Clock className="ml-auto text-ink" />
      </div>
      {shortfall && memory && memoryOpen && (
        <div
          id={memoryId}
          role="region"
          aria-label="Model memory"
          className="hud-popover top-full right-4 mt-1 w-80 max-w-[calc(100vw-2rem)] gap-1 px-3 py-2 text-sm"
          onKeyDown={(event) => {
            if (event.key === "Escape") { setMemoryOpen(false); event.preventDefault(); }
          }}
        >
          <p className="m-0 break-words text-danger">{shortfallSentence(shortfall)}</p>
          <p className="m-0 text-muted">
            {memory.waiting > 0
              ? `${memory.waiting} background ${memory.waiting === 1 ? "task waits" : "tasks wait"} for memory. They run again every minute, and once a model call succeeds.`
              : "Close other apps to free memory, or switch to a smaller model."}
          </p>
        </div>
      )}
    </header>
  );
}
