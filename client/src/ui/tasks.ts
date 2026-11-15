/**
 * Projects and their Tasks as the user ranks them: the list of Projects in priority order, and the Tasks of the
 * opened Project in theirs. Pure, like relations.ts, so it is testable without a DOM.
 */

import type { Project, Task } from "../capture/port";

export interface TasksState {
  /** Undefined until the list is read. */
  projects?: Project[];
  /** The Project whose backlog is shown; undefined shows the list of Projects. */
  opened?: string;
  /** The Tasks of the opened Project; undefined until they are read. */
  tasks?: Task[];
  problem?: string;
}

export const initialTasksState: TasksState = {};

/** Closes the opened Project when it is no longer listed. */
export function listedProjects(state: TasksState, projects: Project[]): TasksState {
  const kept = projects.some((p) => p.projectId === state.opened) ? state.opened : undefined;
  return { ...state, projects, opened: kept, tasks: kept ? state.tasks : undefined, problem: undefined };
}

export function open(state: TasksState, projectId: string): TasksState {
  return { ...state, opened: projectId, tasks: undefined, problem: undefined };
}

export function close(state: TasksState): TasksState {
  return { ...state, opened: undefined, tasks: undefined, problem: undefined };
}

/** Tasks read for a Project the user has since left are dropped. */
export function listedTasks(state: TasksState, projectId: string, tasks: Task[]): TasksState {
  if (projectId !== state.opened) return state;
  return { ...state, tasks, problem: undefined };
}

export function failed(state: TasksState, problem: string): TasksState {
  return { ...state, problem };
}

/** The list with the item at `from` moved to `to`, the others shifting to close the gap: what the position routes do. */
export function moveTo<T>(items: T[], from: number, to: number): T[] {
  if (from === to || from < 0 || to < 0 || from >= items.length || to >= items.length) return items;
  const next = items.slice();
  next.splice(to, 0, ...next.splice(from, 1));
  return next;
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
