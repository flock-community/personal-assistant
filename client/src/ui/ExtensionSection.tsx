import { useEffect, useId, useState, type FormEvent } from "react";
import type { SyncSettings, SyncView } from "../capture/port";
import { ConfirmDialog } from "./ConfirmDialog";
import { dropped, modeOf, needsConfirm, settingsFor, settingsOf, stage, validInterval, type KeepMode } from "./sync";
import type { Outcome } from "./outcome";

/** What the settings page asks of the backend for the task Extensions: the list, and one call per Extension, by its id. */
export interface SyncActions {
  onList: () => Promise<Outcome<SyncView[]>>;
  onConnect: (extension: string) => Promise<Outcome<SyncView>>;
  onDisconnect: (extension: string) => Promise<Outcome<SyncView>>;
  onSave: (extension: string, settings: SyncSettings) => Promise<Outcome<SyncView>>;
  onRunNow: (extension: string) => Promise<Outcome<SyncView>>;
  /** Stores the token (ADR 0051). The backend never sends it back. */
  onSetToken: (extension: string, token: string) => Promise<Outcome<SyncView>>;
  onRemoveToken: (extension: string) => Promise<Outcome<SyncView>>;
}

/** What one section calls: the same, for the one Extension it shows. `onLoad` reads its view again. */
interface SectionActions {
  onLoad: () => Promise<Outcome<SyncView>>;
  onConnect: () => Promise<Outcome<SyncView>>;
  onDisconnect: () => Promise<Outcome<SyncView>>;
  onSave: (settings: SyncSettings) => Promise<Outcome<SyncView>>;
  onRunNow: () => Promise<Outcome<SyncView>>;
  onSetToken: (token: string) => Promise<Outcome<SyncView>>;
  onRemoveToken: () => Promise<Outcome<SyncView>>;
}

export function noTokenText(view: SyncView): string {
  if (view.needsAccount) return `${view.name} is not set up. Set it up on the Features page.`;
  return `${view.name} needs a token. The token is stored in the assistant's database and is not shown again.`;
}

/** What the user decides when a saved choice stops keeping projects whose tasks are here (ADR 0047). */
export function UnkeptQuestion({
  name,
  names,
  onAnswer,
  onCancel,
}: {
  /** The task manager. */
  name: string;
  names: string[];
  onAnswer: (answer: "keep" | "remove") => void;
  onCancel: () => void;
}) {
  return (
    <>
      <p className="m-0">
        You stop keeping {names.length > 0 ? names.join(", ") : "some projects"}. {name} keeps everything.
      </p>
      <div className="flex flex-wrap gap-2">
        <button type="button" onClick={() => onAnswer("keep")} className="hud-button hud-button-primary">
          Keep the tasks here, not linked
        </button>
        <button type="button" onClick={() => onAnswer("remove")} className="hud-button hud-button-warn">
          Remove the tasks and the project here
        </button>
        <button type="button" onClick={onCancel} className="hud-button">
          Cancel
        </button>
      </div>
    </>
  );
}

/** What the user confirms once to connect (ADR 0047, ADR 0049): what the Extension reads and what it changes. */
export function ConnectQuestion({
  name,
  intervalMinutes,
  confirmLabel = "Connect",
  onConnect,
  onCancel,
}: {
  /** The task manager. */
  name: string;
  intervalMinutes: number;
  confirmLabel?: string;
  onConnect: () => void;
  onCancel: () => void;
}) {
  return (
    <>
      <p className="m-0">
        It reads: your {name} projects and all their tasks and sub-tasks, every {intervalMinutes} minutes. It keeps here
        only those of the projects you choose.
      </p>
      <p className="m-0">
        It changes: a task you complete or reopen here is completed or reopened at {name}. The title, description and due day you change here are changed at {name}; a due day you set keeps the time of day the task has there, and the due day of a task that repeats is changed in {name} only. When you changed a field here and it was also changed at {name}, {name}'s value is kept and you are told. A task or sub-task you add to a kept project here is added at {name}, and one you delete here is deleted at {name}, with its sub-tasks.
      </p>
      <p className="m-0">It sends nothing from your conversations.</p>
      <div className="flex flex-wrap gap-2">
        <button type="button" onClick={onConnect} className="hud-button hud-button-primary">
          {confirmLabel}
        </button>
        <button type="button" onClick={onCancel} className="hud-button">
          Cancel
        </button>
      </div>
    </>
  );
}

const MODES: { mode: KeepMode; label: string }[] = [
  { mode: "all", label: "All projects" },
  { mode: "none", label: "No projects" },
  { mode: "some", label: "These projects" },
];

/**
 * The task Extensions of the settings page (ADR 0046, ADR 0047): one section for each the backend lists. Each section
 * has its own connect, kept projects and Sync interval.
 */
export function ExtensionSections({ onList, onConnect, onDisconnect, onSave, onRunNow, onSetToken, onRemoveToken, initial }: SyncActions & { initial?: SyncView[] }) {
  const [views, setViews] = useState<SyncView[] | undefined>(initial);
  const [loadError, setLoadError] = useState<string | undefined>(undefined);

  useEffect(() => {
    if (initial) return;
    let current = true;
    void onList().then((outcome) => {
      if (!current) return;
      if (outcome.ok) setViews(outcome.value);
      else setLoadError(outcome.problem);
    });
    return () => {
      current = false;
    };
  }, [initial, onList]);

  async function reload(extension: string): Promise<Outcome<SyncView>> {
    const outcome = await onList();
    if (!outcome.ok) return outcome;
    const found = outcome.value.find((view) => view.id === extension);
    return found ? { ok: true, value: found } : { ok: false, problem: "That task manager is no longer there." };
  }

  if (!views) {
    return loadError ? (
      <p role="alert" className="m-0 text-sm text-danger">
        {loadError}
      </p>
    ) : (
      <p className="m-0 text-sm text-muted">Loading task managers.</p>
    );
  }
  return (
    <>
      {views.map((view) => (
        <div key={view.id} className="mt-8">
          <ExtensionSection
            initial={view}
            onLoad={() => reload(view.id)}
            onConnect={() => onConnect(view.id)}
            onDisconnect={() => onDisconnect(view.id)}
            onSave={(settings) => onSave(view.id, settings)}
            onRunNow={() => onRunNow(view.id)}
            onSetToken={(token) => onSetToken(view.id, token)}
            onRemoveToken={() => onRemoveToken(view.id)}
          />
        </div>
      ))}
    </>
  );
}

/**
 * The section of one task Extension (ADR 0047): connect, which projects are kept, how often the Sync runs. Every text names
 * the Extension by the name its view carries. With no token the section asks for one and there is nothing to connect. The
 * token is sent to the backend and never comes back.
 */
export function ExtensionSection({ onLoad, onConnect, onDisconnect, onSave, onRunNow, onSetToken, onRemoveToken, initial }: SectionActions & { initial: SyncView }) {
  const id = useId();
  const [view, setView] = useState<SyncView>(initial);
  const [mode, setMode] = useState<KeepMode>(modeOf(initial));
  const [ticked, setTicked] = useState<string[]>(settingsOf({ ...initial, keepAll: false }).projectIds);
  const [minutes, setMinutes] = useState(initial.intervalMinutes);
  const [confirming, setConfirming] = useState(false);
  const [asking, setAsking] = useState<string[] | undefined>(undefined);
  const [problem, setProblem] = useState<string | undefined>(undefined);
  const [busy, setBusy] = useState(false);
  const [token, setToken] = useState("");

  function show(next: SyncView) {
    setView(next);
    setMode(modeOf(next));
    setTicked(settingsOf({ ...next, keepAll: false }).projectIds);
    setMinutes(next.intervalMinutes);
  }

  // A Sync runs in the background: read the status again until it has finished.
  useEffect(() => {
    if (!view.running) return;
    const timer = setTimeout(() => void onLoad().then((outcome) => outcome.ok && setView(outcome.value)), 2000);
    return () => clearTimeout(timer);
  }, [view, onLoad]);

  async function run(work: () => Promise<Outcome<SyncView>>) {
    setBusy(true);
    const outcome = await work();
    setBusy(false);
    if (outcome.ok) {
      show(outcome.value);
      setProblem(undefined);
    } else if (outcome.code === "choice-needed") {
      // The backend knows a project that the client did not: ask now, with the names the client has.
      setAsking(dropped(view, wanted));
    } else setProblem(outcome.problem);
  }

  const here = view;
  const name = view.name;
  const where = stage(here);
  const wanted = settingsFor(mode, ticked, minutes);

  function save(event: FormEvent) {
    event.preventDefault();
    if (busy || !validInterval(minutes)) return;
    const stopped = dropped(here, wanted);
    if (stopped.length > 0) setAsking(stopped);
    else void run(() => onSave(wanted));
  }

  function saveToken(event: FormEvent) {
    event.preventDefault();
    const entered = token.trim();
    if (busy || entered === "") return;
    // The field is emptied at once: the value is not kept in the page.
    setToken("");
    void run(() => onSetToken(entered));
  }

  function toggle(projectId: string, on: boolean) {
    setTicked((current) => (on ? [...current, projectId] : current.filter((other) => other !== projectId)));
  }

  const tokenForm = (
    <form onSubmit={saveToken} aria-label={`${name} token`} noValidate>
      <label htmlFor={`${id}-token`} className="mr-2">
        API token
      </label>
      <input
        id={`${id}-token`}
        type="password"
        autoComplete="new-password"
        value={token}
        onChange={(event) => setToken(event.target.value)}
        className="hud-input w-72 text-sm"
      />
      <button type="submit" disabled={busy || token.trim() === ""} className="hud-button hud-button-primary ml-2">
        Save token
      </button>
    </form>
  );

  return (
    <section aria-label={name} className="settings-section">
      <h3 className="hud-label m-0 mb-2 text-accent">{name}</h3>
      {where === "no-token" && <p className="m-0 mb-2 text-sm text-muted">{noTokenText(view)}</p>}
      {!view.needsAccount && (where === "no-token" || (where === "connected" && !view.tokenSet)) && tokenForm}
      {where === "offer" && (
        <>
          <p className="m-0 mb-2 text-sm text-muted">
            Keep tasks from your {name} projects here as Linked Tasks. A task you complete or reopen here is completed or
            reopened at {name}, and the title, description and due day you change here are changed at {name}. A task or
            sub-task you add to a kept project here is added at {name}, and one you delete here is deleted at {name}.
          </p>
          <div className="flex flex-wrap gap-2">
            <button type="button" disabled={busy} onClick={() => setConfirming(true)} className="hud-button hud-button-primary">
              Connect {name}
            </button>
            <button type="button" disabled={busy} onClick={() => void run(onRemoveToken)} className="hud-button hud-button-warn">
              Remove token
            </button>
          </div>
        </>
      )}
      {where === "connected" && (
        <form onSubmit={save} aria-label={`${name} settings`} noValidate>
          {needsConfirm(view) && (
            <div role="alert" className="mb-2 text-sm text-warn">
              <p className="m-0">
                What {name} changes has grown since you connected: a task or sub-task you add to a kept project here is
                now added at {name}, and one you delete here is deleted at {name}. Until you confirm the new text,
                changes you make to {name} tasks here wait and are not sent.
              </p>
              <button type="button" disabled={busy} onClick={() => setConfirming(true)} className="hud-button mt-1">
                Confirm what {name} changes
              </button>
            </div>
          )}
          {!view.tokenSet && <p className="m-0 mb-2 text-sm text-warn">No token is stored now, so nothing is read.</p>}
          <fieldset className="settings-section">
            <legend className="hud-label">Projects to keep</legend>
            <div role="radiogroup" aria-label="Projects to keep" className="flex flex-wrap gap-4">
              {MODES.map(({ mode: option, label }) => (
                <label key={option} className="flex items-center gap-1">
                  <input type="radio" name={`${id}-mode`} checked={mode === option} onChange={() => setMode(option)} />
                  {label}
                </label>
              ))}
            </div>
            <ul className="m-0 mt-2 list-none p-0">
              {view.projects.map((project) => (
                <li key={project.projectId}>
                  <label className="flex items-center gap-2">
                    <input
                      type="checkbox"
                      disabled={mode !== "some"}
                      checked={mode === "all" || (mode === "some" && ticked.includes(project.projectId))}
                      onChange={(event) => toggle(project.projectId, event.target.checked)}
                    />
                    {project.name}
                  </label>
                </li>
              ))}
              {view.projects.length === 0 && <li className="text-sm text-muted">No projects read yet.</li>}
            </ul>
          </fieldset>
          <label htmlFor={`${id}-minutes`} className="mr-2">
            Minutes between two Syncs
          </label>
          <input
            id={`${id}-minutes`}
            type="number"
            min={1}
            max={1440}
            value={Number.isNaN(minutes) ? "" : minutes}
            aria-invalid={validInterval(minutes) ? undefined : true}
            onChange={(event) => setMinutes(event.target.valueAsNumber)}
            className="hud-input w-24 font-mono text-sm"
          />
          <div className="mt-3 flex flex-wrap items-center gap-2">
            <button type="submit" disabled={busy || !validInterval(minutes)} className="hud-button hud-button-primary">
              Save
            </button>
            <button type="button" disabled={busy} onClick={() => void run(onRunNow)} className="hud-button">
              Sync now
            </button>
            <button type="button" disabled={busy} onClick={() => void run(onDisconnect)} className="hud-button hud-button-warn">
              Disconnect
            </button>
          </div>
          <p aria-live="polite" className="m-0 mt-2 text-sm text-muted">
            {view.running ? "A Sync is under way." : (view.problem ?? (view.syncedAt ? `Last Sync: ${new Date(view.syncedAt).toLocaleString()}` : "No Sync yet."))}
          </p>
          {view.deletesWaiting > 0 && (
            <p className="m-0 text-sm text-muted">{view.deletesWaiting} deleted tasks are removed at the next Sync.</p>
          )}
        </form>
      )}
      {confirming && (
        <ConfirmDialog label={where === "offer" ? `Connect ${name}` : `Confirm ${name}`} onClose={() => setConfirming(false)}>
          <ConnectQuestion
            name={name}
            intervalMinutes={view.intervalMinutes}
            confirmLabel={where === "offer" ? "Connect" : "Confirm"}
            onCancel={() => setConfirming(false)}
            onConnect={() => {
              setConfirming(false);
              void run(onConnect);
            }}
          />
        </ConfirmDialog>
      )}
      {asking && (
        <ConfirmDialog label="Stop keeping projects" onClose={() => setAsking(undefined)}>
          <UnkeptQuestion
            name={name}
            names={asking}
            onCancel={() => setAsking(undefined)}
            onAnswer={(unkept) => {
              setAsking(undefined);
              void run(() => onSave({ ...wanted, unkept }));
            }}
          />
        </ConfirmDialog>
      )}
      {problem && (
        <p role="alert" className="m-0 mt-2 break-words text-danger">
          {problem}
        </p>
      )}
    </section>
  );
}
