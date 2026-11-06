import type { ReactNode } from "react";
import { Clock } from "./Clock";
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
  theme: Theme;
  onThemeChange: (theme: Theme) => void;
  sessionsOpen: boolean;
  onToggleSessions: () => void;
  telemetryOpen: boolean;
  onToggleTelemetry: () => void;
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
  theme,
  onThemeChange,
  sessionsOpen,
  onToggleSessions,
  telemetryOpen,
  onToggleTelemetry,
}: HeaderProps) {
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
            Milo <span className="hidden sm:inline"><span className="text-accent">//</span> Session</span>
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
        <ThemeControl theme={theme} onChange={onThemeChange} compact />
      </div>
      <div className="ticker flex h-7 items-center gap-4 overflow-hidden border-t border-line-soft px-4 font-mono text-[0.6875rem] tracking-[0.12em] whitespace-nowrap text-muted uppercase">
        <span data-link={backend.kind} className="link-status">
          {backendStatusText(backend)}
        </span>
        {pendingCount > 0 && <span className="text-pending">{pendingCount} pending</span>}
        <Clock className="ml-auto text-ink" />
      </div>
    </header>
  );
}
