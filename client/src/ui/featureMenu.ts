import type { FeatureView } from "../capture/port";
import { isIconName, type IconName } from "./Icon";

/** The views of the client a Feature can open from the main menu (ADR 0084). */
export const FEATURE_VIEWS = ["scheduled"] as const;
export type FeatureViewId = (typeof FEATURE_VIEWS)[number];

export interface FeatureMenuRow {
  view: FeatureViewId;
  label: string;
  icon: IconName;
}

function isFeatureView(view: string): view is FeatureViewId {
  return (FEATURE_VIEWS as readonly string[]).includes(view);
}

/** The rows the Features add to the main menu: of each one that is on and waits for none, those whose view and icon the client carries. */
export function featureMenu(features: readonly FeatureView[]): FeatureMenuRow[] {
  return features
    .filter((feature) => feature.on && feature.waitingFor.length === 0)
    .flatMap((feature) => feature.menu)
    .flatMap(({ view, label, icon }) => (isFeatureView(view) && isIconName(icon) ? [{ view, label, icon }] : []));
}
