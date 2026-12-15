import { useState, type ReactNode } from "react";
import type { FeatureAction, FeatureFieldInput, FeatureView } from "../capture/port";
import { LoadError, type FeatureOutcome } from "./FeaturesView";
import { Icon } from "./Icon";
import { LoadingRows } from "./LoadingRows";
import { ScheduledTasks } from "./ScheduledTasks";
import { cannotSwitchOn, needsConfirmation, statusLine } from "./features";

/** What the app knows of the Scheduled tasks Feature: not read yet, read (absent from this build when no view), or a failed read. */
export type ScheduledFeature = { read: false } | { read: true; view?: FeatureView } | { read: false; error: string };

/**
 * The Scheduled tasks view (ADR 0080): the same tasks, built-ins and quiet hours as the Feature's Settings, as a view of
 * its own in the menu while the Feature is on. Reached at its address while the Feature is off, it says so and offers
 * to turn it on.
 */
export function ScheduledView({
  feature,
  onRetry,
  onSave,
  onAction,
  onTurnOn,
  onOpenFeature,
}: {
  feature: ScheduledFeature;
  onRetry: () => Promise<void>;
  onSave: (values: FeatureFieldInput[]) => Promise<FeatureOutcome>;
  onAction: (action: FeatureAction) => Promise<FeatureOutcome>;
  onTurnOn: () => Promise<FeatureOutcome>;
  /** The Feature on the Features page: its Overview, Privacy and switch. */
  onOpenFeature: () => void;
}) {
  const view = feature.read ? feature.view : undefined;
  return (
    <article aria-labelledby="view-title-scheduled" className="page text-ink">
      <div className="view-head">
        <h2 id="view-title-scheduled" className="page-heading page-heading-repeat">
          Scheduled tasks
        </h2>
        {view?.on && <OnHead view={view} onOpenFeature={onOpenFeature} />}
      </div>
      {"error" in feature ? (
        <LoadError text={feature.error} onRetry={onRetry} />
      ) : !feature.read ? (
        <LoadingRows
          label="Loading the scheduled tasks."
          count={3}
          className="flex flex-col gap-2"
          row={
            <div className="flex items-center gap-3 border border-line-soft p-3">
              <span className="skeleton h-8 w-8 flex-none" />
              <span className="flex flex-1 flex-col gap-1.5">
                <span className="skeleton h-4 w-2/5" />
                <span className="skeleton h-3 w-3/5" />
              </span>
            </div>
          }
        />
      ) : !view ? (
        <Off text="This build of the assistant has no scheduled tasks." />
      ) : view.on ? (
        <ScheduledTasks view={view} disabled={false} onSave={onSave} onAction={onAction} />
      ) : (
        <TurnOn view={view} onTurnOn={onTurnOn} onOpenFeature={onOpenFeature} />
      )}
    </article>
  );
}

function OnHead({ view, onOpenFeature }: { view: FeatureView; onOpenFeature: () => void }) {
  const status = statusLine(view);
  return (
    <>
      <button type="button" onClick={onOpenFeature} className="hud-button">
        <Icon name="features" />
        Open in Features
      </button>
      {status && (
        <p role="status" className={`m-0 min-w-0 flex-1 text-xs ${view.busy ? "text-pending" : "text-muted"}`}>
          {status}
        </p>
      )}
    </>
  );
}

function Off({ text, children }: { text: string; children?: ReactNode }) {
  return (
    // Wrapped, so the page lets it span the frame (app.css: .page > :has(.empty-list)).
    <div>
      <div className="empty-list scheduled-off">
        <span className="scheduled-off-icon" aria-hidden="true">
          <Icon name="alarm" className="h-6 w-6" />
        </span>
        <h3 className="hud-label m-0 text-accent">Scheduled tasks are off</h3>
        <p className="m-0 max-w-[46ch] text-sm text-muted">{text}</p>
        {children}
      </div>
    </div>
  );
}

/** Off: what it does, and Turn on here; one that first asks the user to confirm what it reaches is turned on in Features. */
function TurnOn({
  view,
  onTurnOn,
  onOpenFeature,
}: {
  view: FeatureView;
  onTurnOn: () => Promise<FeatureOutcome>;
  onOpenFeature: () => void;
}) {
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | undefined>(undefined);
  const blocked = cannotSwitchOn(view);
  const confirm = needsConfirmation(view);

  async function turnOn() {
    setBusy(true);
    setProblem(undefined);
    const outcome = await onTurnOn();
    setBusy(false);
    if (!outcome.ok) setProblem(outcome.problem);
  }

  return (
    <Off text={`${view.summary} Turn it on, and it joins the menu.`}>
      {blocked && <p className="m-0 text-sm text-warn">{blocked}.</p>}
      {problem && (
        <p role="alert" className="m-0 max-w-[46ch] text-sm break-words text-danger">
          {problem}
        </p>
      )}
      <div className="flex flex-wrap justify-center gap-2">
        {!confirm && (
          <button
            type="button"
            disabled={busy || blocked !== undefined}
            onClick={() => void turnOn()}
            className="hud-button hud-button-primary"
          >
            {busy ? "Turning on…" : "Turn on"}
          </button>
        )}
        <button type="button" onClick={onOpenFeature} className={`hud-button ${confirm ? "hud-button-primary" : ""}`}>
          Open in Features
        </button>
      </div>
    </Off>
  );
}
