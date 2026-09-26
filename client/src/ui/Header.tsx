import type { PersistenceState } from "../capture/buffer";
import { CatMedallion } from "./Cat";
import { Plate } from "./Plate";
import type { Posture } from "./posture";
import { ThemeControl } from "./ThemeControl";
import type { Theme, ThemeFamily } from "./theme";

export type BackendStatus = { kind: "unknown" } | { kind: "unreachable" } | { kind: "reachable"; at: string };

// The client knows a request failed, never why (Unreachable carries no
// reason). Claiming Asleep would be a false claim under the threat model.
function statusText(status: BackendStatus): string | undefined {
  switch (status.kind) {
    case "unknown":
      return undefined;
    case "unreachable":
      return "Unreachable";
    case "reachable":
      return `Reachable ${status.at}`;
  }
}

export interface HeaderProps {
  family: ThemeFamily;
  title: string;
  posture: Posture;
  showCat: boolean;
  /** The reply choreography's cat jumped out of this medallion and is still out. */
  catAway?: boolean;
  backend: BackendStatus;
  pendingCount: number;
  theme: Theme;
  onThemeChange: (theme: Theme) => void;
  sessionsOpen: boolean;
  onToggleSessions: () => void;
}

function SessionsToggle({ open, onToggle }: { open: boolean; onToggle: () => void }) {
  return (
    <button
      type="button"
      aria-expanded={open}
      onClick={onToggle}
      className="min-h-11 flex-none rounded-full px-2 text-sm text-accent sm:px-3 md:hidden"
    >
      Sessions
    </button>
  );
}

export function Header(props: HeaderProps) {
  return props.family === "terminal" ? <TabBar {...props} /> : <MykonosHeader {...props} />;
}

function MykonosHeader({
  title,
  posture,
  showCat,
  catAway = false,
  backend,
  theme,
  onThemeChange,
  sessionsOpen,
  onToggleSessions,
}: HeaderProps) {
  const status = statusText(backend);
  return (
    <header className="flex flex-none items-center gap-1.5 px-3 py-2 sm:gap-2 sm:px-4">
      <div className="flex min-w-0 flex-1 items-center gap-2">
        {showCat && <CatMedallion posture={posture} empty={catAway} />}
        <div className="min-w-0">
          <h1 className="truncate text-[1.375rem] leading-tight font-normal text-ink sm:text-[1.5rem]">{title}</h1>
          {showCat && <p className="text-xs text-muted">{posture.toLowerCase()}</p>}
        </div>
      </div>
      {status && (
        // Capped and allowed to wrap: at 390px the plate shares the row
        // with the medallion, the title, Sessions and the theme control,
        // and left to one line it crushes the title to two characters.
        // The plate is the one that wraps; the title keeps its width.
        <Plate size="chip" className="max-w-24 flex-none leading-tight">
          {status}
        </Plate>
      )}
      <SessionsToggle open={sessionsOpen} onToggle={onToggleSessions} />
      <ThemeControl theme={theme} onChange={onThemeChange} />
    </header>
  );
}

function TabBar({ title, sessionsOpen, onToggleSessions }: HeaderProps) {
  return (
    <header className="flex flex-none items-stretch gap-1 bg-crust text-sm sm:gap-2 sm:pr-2">
      <h1 className="m-0 min-w-0 truncate border-t-2 border-accent bg-page px-3 py-2.5 text-sm font-normal text-ink">
        <span className="hidden text-muted sm:inline">1:&nbsp;</span>
        {title}
      </h1>
      <div className="grow" />
      <SessionsToggle open={sessionsOpen} onToggle={onToggleSessions} />
    </header>
  );
}

/** Terminal: a tmux-style line along the bottom edge. It holds what the tab bar and the notices above the composer used to. */
export function StatusLine({
  backend,
  pendingCount,
  persistence,
  theme,
  onThemeChange,
}: Pick<HeaderProps, "backend" | "pendingCount" | "theme" | "onThemeChange"> & { persistence: PersistenceState }) {
  const state =
    backend.kind === "unreachable" ? "unreachable" : backend.kind === "reachable" ? `reachable ${backend.at}` : undefined;
  return (
    <footer className="flex flex-none items-center gap-4 border-t border-line bg-panel pl-3 text-xs whitespace-nowrap text-muted">
      {state && (
        <span className={backend.kind === "unreachable" ? "text-pending" : ""}>
          <span className="hidden sm:inline">backend </span>
          {state}
        </span>
      )}
      <span className={pendingCount > 0 ? "text-pending" : ""}>{pendingCount} pending</span>
      {persistence !== "granted" && (
        <span className="hidden truncate sm:inline" title="The browser may evict pending captures.">
          storage not persisted
        </span>
      )}
      <span className="grow" />
      <ThemeControl theme={theme} onChange={onThemeChange} openUp />
    </footer>
  );
}
