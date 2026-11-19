import type { SyncProject, SyncSettings, SyncView } from "../capture/port";

export type SyncStage = "no-token" | "offer" | "connected";

/** What the section shows: no token means no connect; a token and no answer from the user offers it. */
export function stage(view: SyncView): SyncStage {
  if (!view.tokenSet && !view.connected) return "no-token";
  return view.connected ? "connected" : "offer";
}

/** Connected under an earlier text of the dialog: nothing is sent to the Connector until the user confirms the current one. */
export function needsConfirm(view: SyncView): boolean {
  return view.connected && !view.changesApproved;
}

/** The settings the view stands for, as the section starts editing them. */
export function settingsOf(view: SyncView): SyncSettings {
  return {
    keepAll: view.keepAll,
    projectIds: view.keepAll ? [] : view.keptIds,
    intervalMinutes: view.intervalMinutes,
  };
}

export type KeepMode = "all" | "none" | "some";

export function modeOf(view: SyncView): KeepMode {
  if (view.keepAll) return "all";
  return view.keptIds.length > 0 ? "some" : "none";
}

/** The settings to save for a choice: all, none, or the ticked projects. */
export function settingsFor(mode: KeepMode, projectIds: string[], intervalMinutes: number): SyncSettings {
  return { keepAll: mode === "all", projectIds: mode === "some" ? projectIds : [], intervalMinutes };
}

/** An interval field the backend would accept: a whole number of minutes from 1 to 1440. */
export function validInterval(minutes: number): boolean {
  return Number.isInteger(minutes) && minutes >= 1 && minutes <= 1440;
}

/** The names of the projects that are kept now and that `settings` no longer keeps. */
export function dropped(view: SyncView, settings: SyncSettings): string[] {
  const keptNow = (project: SyncProject) => view.keepAll || view.keptIds.includes(project.projectId);
  const keptNext = (project: SyncProject) => settings.keepAll || settings.projectIds.includes(project.projectId);
  return view.projects.filter((project) => keptNow(project) && !keptNext(project)).map((project) => project.name);
}
