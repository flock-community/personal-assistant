import type { FeatureAction, FeatureFieldInput, FeatureView } from "../capture/port";
import { LoadError, type FeatureOutcome } from "./FeaturesView";
import { Icon } from "./Icon";
import { LoadingRows } from "./LoadingRows";
import { ScheduledTasks } from "./ScheduledTasks";
import { FeatureOff, TurnOnFeature, type OptionalFeature } from "./FeatureOff";
import { statusLine } from "./features";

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
  feature: OptionalFeature;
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
        <FeatureOff icon="alarm" title="Scheduled tasks are off" text="This build of the assistant has no scheduled tasks." />
      ) : view.on ? (
        <ScheduledTasks view={view} disabled={false} onSave={onSave} onAction={onAction} />
      ) : (
        <TurnOnFeature icon="alarm" title="Scheduled tasks are off" view={view} onTurnOn={onTurnOn} onOpenFeature={onOpenFeature} />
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
