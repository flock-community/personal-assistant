import { useEffect, useId, useState, type FormEvent } from "react";
import type { SyncSettings, SyncView } from "../capture/port";
import { ConfirmDialog } from "./ConfirmDialog";
import { dropped, modeOf, needsConfirm, settingsFor, settingsOf, stage, validInterval, type KeepMode } from "./sync";

export type SyncOutcome = { ok: true; value: SyncView } | { ok: false; problem: string; code?: string };

export interface SyncActions {
  onLoad: () => Promise<SyncOutcome>;
  onConnect: () => Promise<SyncOutcome>;
  onDisconnect: () => Promise<SyncOutcome>;
  onSave: (settings: SyncSettings) => Promise<SyncOutcome>;
  onRunNow: () => Promise<SyncOutcome>;
}

export const NO_TOKEN_TEXT = "Todoist needs a token. Set TODOIST_API_TOKEN in the environment of the backend and start it again.";

/** What the user decides when a saved choice stops keeping projects whose tasks are here (ADR 0047). */
export function UnkeptQuestion({
  names,
  onAnswer,
  onCancel,
}: {
  names: string[];
  onAnswer: (answer: "keep" | "remove") => void;
  onCancel: () => void;
}) {
  return (
    <>
      <p className="m-0">
        You stop keeping {names.length > 0 ? names.join(", ") : "some projects"}. Todoist keeps everything.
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
  intervalMinutes,
  confirmLabel = "Connect",
  onConnect,
  onCancel,
}: {
  intervalMinutes: number;
  confirmLabel?: string;
  onConnect: () => void;
  onCancel: () => void;
}) {
  return (
    <>
      <p className="m-0">
        It reads: your Todoist projects and all their tasks and sub-tasks, every {intervalMinutes} minutes. It keeps here
        only those of the projects you choose.
      </p>
      <p className="m-0">
        It changes: a task you complete or reopen here is completed or reopened at Todoist. The title, description and due day you change here are changed at Todoist; a due day you set keeps the time of day the task has there, and the due day of a task that repeats is changed in Todoist only. When you changed a field here and it was also changed at Todoist, Todoist's value is kept and you are told. A task or sub-task you add to a kept project here is added at Todoist, and one you delete here is deleted at Todoist, with its sub-tasks.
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
 * The Todoist section of the settings page (ADR 0047): connect, which projects are kept, how often the Sync runs. With
 * no token there is nothing to connect. The token and the address never reach the client.
 */
export function SyncSection({ onLoad, onConnect, onDisconnect, onSave, onRunNow, initial }: SyncActions & { initial?: SyncView }) {
  const id = useId();
  const [view, setView] = useState<SyncView | undefined>(initial);
  const [loadError, setLoadError] = useState<string | undefined>(undefined);
  const [mode, setMode] = useState<KeepMode>(initial ? modeOf(initial) : "none");
  const [ticked, setTicked] = useState<string[]>(initial ? settingsOf({ ...initial, keepAll: false }).projectIds : []);
  const [minutes, setMinutes] = useState(initial?.intervalMinutes ?? 5);
  const [confirming, setConfirming] = useState(false);
  const [asking, setAsking] = useState<string[] | undefined>(undefined);
  const [problem, setProblem] = useState<string | undefined>(undefined);
  const [busy, setBusy] = useState(false);

  function show(next: SyncView) {
    setView(next);
    setMode(modeOf(next));
    setTicked(settingsOf({ ...next, keepAll: false }).projectIds);
    setMinutes(next.intervalMinutes);
  }

  useEffect(() => {
    if (initial) return;
    let current = true;
    void onLoad().then((outcome) => {
      if (!current) return;
      if (outcome.ok) show(outcome.value);
      else setLoadError(outcome.problem);
    });
    return () => {
      current = false;
    };
  }, [initial, onLoad]);

  // A Sync runs in the background: read the status again until it has finished.
  useEffect(() => {
    if (!view?.running) return;
    const timer = setTimeout(() => void onLoad().then((outcome) => outcome.ok && setView(outcome.value)), 2000);
    return () => clearTimeout(timer);
  }, [view, onLoad]);

  async function run(work: () => Promise<SyncOutcome>) {
    setBusy(true);
    const outcome = await work();
    setBusy(false);
    if (outcome.ok) {
      show(outcome.value);
      setProblem(undefined);
    } else if (outcome.code === "choice-needed") {
      // The backend knows a project that the client did not: ask now, with the names the client has.
      setAsking(view ? dropped(view, wanted) : []);
    } else setProblem(outcome.problem);
  }

  if (!view) {
    return (
      <section aria-label="Todoist" className="settings-section">
        <h2 className="page-heading">Todoist</h2>
        <p role={loadError ? "alert" : undefined} className={`m-0 text-sm ${loadError ? "text-danger" : "text-muted"}`}>
          {loadError ?? "Loading Todoist."}
        </p>
      </section>
    );
  }

  const here = view;
  const where = stage(here);
  const wanted = settingsFor(mode, ticked, minutes);

  function save(event: FormEvent) {
    event.preventDefault();
    if (busy || !validInterval(minutes)) return;
    const stopped = dropped(here, wanted);
    if (stopped.length > 0) setAsking(stopped);
    else void run(() => onSave(wanted));
  }

  function toggle(projectId: string, on: boolean) {
    setTicked((current) => (on ? [...current, projectId] : current.filter((other) => other !== projectId)));
  }

  return (
    <section aria-label="Todoist" className="settings-section">
      <h2 className="page-heading">Todoist</h2>
      {where === "no-token" && <p className="m-0 text-sm text-muted">{NO_TOKEN_TEXT}</p>}
      {where === "offer" && (
        <>
          <p className="m-0 mb-2 text-sm text-muted">
            Keep tasks from your Todoist projects here as Linked Tasks. A task you complete or reopen here is completed or
            reopened at Todoist, and the title, description and due day you change here are changed at Todoist. A task or
            sub-task you add to a kept project here is added at Todoist, and one you delete here is deleted at Todoist.
          </p>
          <button type="button" disabled={busy} onClick={() => setConfirming(true)} className="hud-button hud-button-primary">
            Connect Todoist
          </button>
        </>
      )}
      {where === "connected" && (
        <form onSubmit={save} aria-label="Todoist settings" noValidate>
          {needsConfirm(view) && (
            <div role="alert" className="mb-2 text-sm text-warn">
              <p className="m-0">
                What Todoist changes has grown since you connected: a task or sub-task you add to a kept project here is
                now added at Todoist, and one you delete here is deleted at Todoist. Until you confirm the new text,
                changes you make to Todoist tasks here wait and are not sent.
              </p>
              <button type="button" disabled={busy} onClick={() => setConfirming(true)} className="hud-button mt-1">
                Confirm what Todoist changes
              </button>
            </div>
          )}
          {!view.tokenSet && <p className="m-0 mb-2 text-sm text-warn">The backend has no token now, so nothing is read.</p>}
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
        <ConfirmDialog label={where === "offer" ? "Connect Todoist" : "Confirm Todoist"} onClose={() => setConfirming(false)}>
          <ConnectQuestion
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
