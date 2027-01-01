import { useState, type ReactNode } from "react";
import type { FeatureView } from "../capture/port";
import type { FeatureOutcome } from "./FeaturesView";
import { Icon, type IconName } from "./Icon";
import { cannotSwitchOn, needsConfirmation } from "./features";

/** What the app knows of a Feature with a view of its own: not read yet, read (absent from this build when no view), or a failed read. */
export type OptionalFeature = { read: false } | { read: true; view?: FeatureView } | { read: false; error: string };

/** The view of a Feature that is off: what it does, in the middle of the frame. */
export function FeatureOff({
  icon,
  title,
  text,
  children,
}: {
  icon: IconName;
  title: string;
  text: string;
  children?: ReactNode;
}) {
  return (
    // Wrapped, so the page lets it span the frame (app.css: .page > :has(.empty-list)).
    <div>
      <div className="empty-list scheduled-off">
        <span className="scheduled-off-icon" aria-hidden="true">
          <Icon name={icon} className="h-6 w-6" />
        </span>
        <h3 className="hud-label m-0 text-accent">{title}</h3>
        <p className="m-0 max-w-[46ch] text-sm text-muted">{text}</p>
        {children}
      </div>
    </div>
  );
}

/** Off: what it does, and Turn on here; one that first asks the user to confirm what it reaches is turned on in Features. */
export function TurnOnFeature({
  icon,
  title,
  view,
  onTurnOn,
  onOpenFeature,
}: {
  icon: IconName;
  title: string;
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
    <FeatureOff icon={icon} title={title} text={`${view.summary} Turn it on, and it joins the menu.`}>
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
    </FeatureOff>
  );
}
