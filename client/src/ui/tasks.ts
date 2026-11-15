/**
 * Projects and their Tasks as the user ranks them: one list of Projects in priority order, and the Tasks of the
 * selected Project in theirs. Pure, like relations.ts, so it is testable without a DOM.
 */

import type { Project, Task } from "../capture/port";

export interface TasksState {
  /** Undefined until the list is read. */
  projects?: Project[];
  /** The Project whose Tasks are shown. */
  selected?: string;
  /** The Tasks of the selected Project; undefined until they are read. */
  tasks?: Task[];
  problem?: string;
}

export const initialTasksState: TasksState = {};

/** Keeps the selected Project while it is listed, else selects the first. */
export function listedProjects(state: TasksState, projects: Project[]): TasksState {
  const kept = projects.some((p) => p.projectId === state.selected) ? state.selected : projects[0]?.projectId;
  return { ...state, projects, selected: kept, tasks: kept === state.selected ? state.tasks : undefined, problem: undefined };
}

export function select(state: TasksState, projectId: string): TasksState {
  if (projectId === state.selected) return state;
  return { ...state, selected: projectId, tasks: undefined, problem: undefined };
}

/** Tasks read for a Project the user has since moved away from are dropped. */
export function listedTasks(state: TasksState, projectId: string, tasks: Task[]): TasksState {
  if (projectId !== state.selected) return state;
  return { ...state, tasks, problem: undefined };
}

export function failed(state: TasksState, problem: string): TasksState {
  return { ...state, problem };
}

/** The position one step up (-1) or down (1) from `index`, or undefined when the item is already at that end. */
export function stepTo(index: number, step: -1 | 1, length: number): number | undefined {
  const to = index + step;
  return to < 0 || to >= length ? undefined : to;
}

/** The Problem codes the Projects and Tasks routes answer with, in words. */
export function taskProblem(code: string, description?: string): string {
  switch (code) {
    case "invalid-fields":
      return "Give it a title.";
    case "project-not-found":
      return "That project is no longer there.";
    case "task-not-found":
      return "That task is no longer there.";
    default:
      return description ?? code;
  }
}
