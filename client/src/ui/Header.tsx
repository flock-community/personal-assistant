import { useId, useRef, useState, type ReactNode } from "react";
import { useDismiss } from "./dismiss";
import type { ModelHealth } from "../capture/port";
import { memoryLightText, shortfallSentence } from "./memory";
import { useAssistantName } from "./assistantName";
import { Clock } from "./Clock";
import { DesktopUpdate } from "./DesktopUpdate";
import { Reactor } from "./Reactor";
import type { ReactorState } from "./reactorState";
import { ariaKeys, goLabel, keysLabel, useDesktop } from "./shortcuts";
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
      return "Connected";
  }
}

export interface HeaderProps {
  /** The Session's title: the heading on the chat, the kicker under a view. */
  title: string;
  /** The open view's name ("Mail", "Settings"), which then takes the heading. */
  view?: string;
  /** The small reactor is left out at the cold open, where the large one is the page. */
  showReactor: boolean;
  reactor: ReactorState;
  flow: number;
  tokensPerSecond: number;
  backend: BackendStatus;
  pendingCount: number;
  /** The model server's memory (ADR 0052): the light shows while a shortfall stands. */
  memory?: ModelHealth;
  theme: Theme;
  onThemeChange: (theme: Theme) => void;
  sessionsOpen: boolean;
  onToggleSessions: () => void;
  telemetryOpen: boolean;
  onToggleTelemetry: () => void;
  /** The ids of the drawers the toggles open. */
  sessionsDrawerId?: string;
  telemetryDrawerId?: string;
  /** The settings page (ADR 0036). */
  settingsOpen: boolean;
  onToggleSettings: () => void;
  /** Back from a view to the Session under it: the kicker below md, where the Sessions rail is a drawer. */
  onShowSession: () => void;
}

/** A drawer toggle: an icon on a phone, the word beside it from sm up. The word is the name either way. */
function DrawerToggle({
  label,
  open,
  onToggle,
  className,
  icon,
  controls,
}: {
  label: string;
  open: boolean;
  onToggle: () => void;
  className: string;
  icon: ReactNode;
  controls?: string;
}) {
  return (
    <button type="button" aria-expanded={open} aria-controls={open ? controls : undefined} data-drawer-toggle={controls} onClick={onToggle} className={`hud-button hud-button-quiet min-w-11 flex-none ${className}`}>
      <svg aria-hidden="true" viewBox="0 0 16 16" className="h-4 w-4 flex-none">
        {icon}
      </svg>
      <span className="sr-only sm:not-sr-only">{label}</span>
    </button>
  );
}

export function Header({
  title,
  view,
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
  sessionsDrawerId,
  telemetryDrawerId,
  settingsOpen,
  onToggleSettings,
  onShowSession,
}: HeaderProps) {
  const name = useAssistantName();
  const desktop = useDesktop();
  const [memoryOpen, setMemoryOpen] = useState(false);
  const memoryLight = useRef<HTMLButtonElement>(null);
  const memoryPanel = useRef<HTMLDivElement>(null);
  useDismiss(memoryOpen, [memoryLight, memoryPanel], () => setMemoryOpen(false));
  const memoryId = useId();
  const shortfall = memory?.shortfall;
  return (
    <header className="hud-header relative z-30 flex-none pt-[env(safe-area-inset-top)]">
      <div className="flex min-h-14 items-center gap-2 px-4 py-1.5">
        {/* On the left, as the Sessions drawer opens from the left; the Telemetry toggle is on the right, as its drawer. */}
        <DrawerToggle
          label="Sessions"
          open={sessionsOpen}
          onToggle={onToggleSessions}
          controls={sessionsDrawerId}
          className="md:hidden"
          icon={<path d="M2 3.5h12M2 8h12M2 12.5h8" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="square" />}
        />
        {showReactor ? (
          <Reactor state={reactor} flow={flow} tokensPerSecond={tokensPerSecond} className="reactor-arrive h-10 w-10 flex-none" />
        ) : (
          <span aria-hidden="true" className="brand-mark h-10 w-10 flex-none" />
        )}
        <div className="min-w-0 flex-1">
          {view ? (
            <>
              {/* "Session" fits any phone; the full Session title is the name and the tooltip. */}
              <button type="button" aria-label={`Back to ${title}`} title={`Back to ${title}`} onClick={onShowSession} className="header-back md:hidden">
                <span aria-hidden="true">← Session</span>
              </button>
              <p aria-hidden="true" className="m-0 hidden truncate text-xs leading-tight text-muted md:block">
                {name}
              </p>
            </>
          ) : (
            <p aria-hidden="true" className="m-0 truncate text-xs leading-tight text-muted">
              {name}
              <span className="hidden sm:inline"> · Session</span>
            </p>
          )}
          <h1 className="m-0 truncate font-display text-lg leading-tight font-semibold tracking-[0.02em] text-ink sm:text-xl">
            {view ?? title}
          </h1>
        </div>
        <DrawerToggle
          label="Telemetry"
          open={telemetryOpen}
          onToggle={onToggleTelemetry}
          controls={telemetryDrawerId}
          className="lg:hidden"
          icon={<path d="M2 14V9M6 14V5M10 14V7M14 14V2" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="square" />}
        />
        <DesktopUpdate />
        {/* A healthy link is a quiet dot; only a problem takes words, in the ticker row below. */}
        <span role="img" aria-label={backendStatusText(backend)} title={backendStatusText(backend)} data-link={backend.kind} className="link-status flex-none" />
        <Clock className="hidden flex-none font-mono text-xs text-ink sm:inline" />
        <button
          type="button"
          aria-pressed={settingsOpen}
          aria-label="Settings"
          // The browser has no ⌘, for the page: there the G sequence is the key (SessionsPanel).
          title={`Settings (${desktop ? keysLabel(",") : goLabel("settings")})`}
          aria-keyshortcuts={desktop ? ariaKeys(",") : undefined}
          onClick={onToggleSettings}
          // From md up the rail's Settings row is the way in and marks the open page; the gear is for the phone.
          className="hud-button hud-button-quiet min-w-11 flex-none md:hidden"
        >
          <svg aria-hidden="true" viewBox="0 0 16 16" className="h-4 w-4 flex-none">
            <path
              d="M8.87 2.77L9.78 1.13L11.6 1.88L11.08 3.69A5.3 5.3 0 0 1 12.31 4.92L14.12 4.4L14.87 6.22L13.23 7.13A5.3 5.3 0 0 1 13.23 8.87L14.87 9.78L14.12 11.6L12.31 11.08A5.3 5.3 0 0 1 11.08 12.31L11.6 14.12L9.78 14.87L8.87 13.23A5.3 5.3 0 0 1 7.13 13.23L6.22 14.87L4.4 14.12L4.92 12.31A5.3 5.3 0 0 1 3.69 11.08L1.88 11.6L1.13 9.78L2.77 8.87A5.3 5.3 0 0 1 2.77 7.13L1.13 6.22L1.88 4.4L3.69 4.92A5.3 5.3 0 0 1 4.92 3.69L4.4 1.88L6.22 1.13L7.13 2.77A5.3 5.3 0 0 1 8.87 2.77Z"
              fill="none"
              stroke="currentColor"
              strokeWidth="1.25"
              strokeLinejoin="round"
            />
            <circle cx="8" cy="8" r="2.25" fill="none" stroke="currentColor" strokeWidth="1.5" />
          </svg>
        </button>
        {/* On a phone the title takes the room: the themes are in the palette, and Features in the Sessions drawer. */}
        <div className="hidden sm:block">
          <ThemeControl theme={theme} onChange={onThemeChange} />
        </div>
      </div>
      {(backend.kind === "unreachable" || pendingCount > 0 || shortfall) && (
        <div className="ticker flex h-7 items-center gap-4 overflow-hidden border-t border-line-soft px-4 text-xs whitespace-nowrap text-muted">
          {backend.kind === "unreachable" && <span className="text-danger">{backendStatusText(backend)}</span>}
          {pendingCount > 0 && <span className="text-pending">{pendingCount} pending</span>}
          {shortfall && memory && (
            <button
              ref={memoryLight}
              type="button"
              aria-expanded={memoryOpen}
              aria-controls={memoryId}
              aria-label={`Model out of memory: ${memoryLightText(memory.waiting)}`}
              onClick={() => setMemoryOpen((open) => !open)}
              // The panel is text only, so focus stays here: Escape and leaving the button close it, as ThemeControl's list.
              onKeyDown={(event) => {
                if (event.key === "Escape" && memoryOpen) { setMemoryOpen(false); event.preventDefault(); }
              }}
              // Tab away closes it; a press (inside or out) blurs with no relatedTarget and is left to useDismiss.
              onBlur={(event) => {
                if (event.relatedTarget && !memoryPanel.current?.contains(event.relatedTarget)) setMemoryOpen(false);
              }}
              className="memory-light"
              title={shortfallSentence(shortfall)}
            >
              {memoryLightText(memory.waiting)}
            </button>
          )}
        </div>
      )}
      {shortfall && memory && memoryOpen && (
        <div
          ref={memoryPanel}
          id={memoryId}
          role="region"
          aria-label="Model memory"
          className="hud-popover top-full right-4 mt-1 w-80 max-w-[calc(100vw-2rem)] gap-1 px-3 py-2 text-sm"
          onKeyDown={(event) => {
            if (event.key === "Escape" && memoryOpen) { setMemoryOpen(false); event.preventDefault(); }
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
