/**
 * Projects and Tasks as the user ranks them: the list of Projects in priority order, and every Task in one global rank,
 * which a Project's backlog shows filtered to its own. A Task is in at most one Project. Pure, like relations.ts, so it is
 * testable without a DOM.
 */

import type { Project, Task } from "../capture/port";

export type TasksTab = "projects" | "all";

export interface TasksState {
  tab: TasksTab;
  /** Undefined until the list is read. */
  projects?: Project[];
  /** Every Task in the global rank; undefined until read. */
  tasks?: Task[];
  /** The Project whose backlog is shown on the Projects tab; undefined shows the list of Projects. */
  opened?: string;
  problem?: string;
}

export const initialTasksState: TasksState = { tab: "projects" };

/** Closes the opened Project when it is no longer listed. */
export function listedProjects(state: TasksState, projects: Project[]): TasksState {
  const kept = projects.some((p) => p.projectId === state.opened) ? state.opened : undefined;
  return { ...state, projects, opened: kept, problem: undefined };
}

export function listedTasks(state: TasksState, tasks: Task[]): TasksState {
  return { ...state, tasks, problem: undefined };
}

export function showTab(state: TasksState, tab: TasksTab): TasksState {
  return { ...state, tab, problem: undefined };
}

export function open(state: TasksState, projectId: string): TasksState {
  return { ...state, tab: "projects", opened: projectId, problem: undefined };
}

export function close(state: TasksState): TasksState {
  return { ...state, opened: undefined, problem: undefined };
}

export function failed(state: TasksState, problem: string): TasksState {
  return { ...state, problem };
}

export function tasksOf(tasks: Task[], projectId: string): Task[] {
  return tasks.filter((task) => task.projectId === projectId);
}

/** The Tasks with `task` in place of the one with its id, as an assignment to a Project leaves the rank. */
export function replaced(tasks: Task[], task: Task): Task[] {
  return tasks.map((each) => (each.taskId === task.taskId ? task : each));
}

/** The Tasks after their Project is deleted: in none, each keeping its place in the global rank. */
export function unassigned(tasks: Task[], projectId: string): Task[] {
  return tasks.map((task) => (task.projectId === projectId ? { ...task, projectId: undefined } : task));
}

/** The list with the item at `from` moved to `to`, the others shifting to close the gap: what the position routes do. */
export function moveTo<T>(items: T[], from: number, to: number): T[] {
  if (from === to || from < 0 || to < 0 || from >= items.length || to >= items.length) return items;
  const next = items.slice();
  next.splice(to, 0, ...next.splice(from, 1));
  return next;
}

/** The Tasks a list shows: done ones only when asked for. */
export function visible(tasks: Task[], showDone: boolean): Task[] {
  return showDone ? tasks : tasks.filter((task) => !task.done);
}

/** A drag in a list that shows part of the global rank (a Project's backlog, or the Tasks not done) lands next to the
 * Task now at `to` (after it moving down, before it moving up), so a move to the list's top goes just above its first
 * Task, not to the top of the global rank. */
export function globalMove(tasks: Task[], shown: Task[], from: number, to: number): { from: number; to: number } | undefined {
  const moving = shown[from];
  const target = shown[to];
  if (from === to || !moving || !target) return undefined;
  const neighbour = tasks.filter((task) => task !== moving).indexOf(target);
  return { from: tasks.indexOf(moving), to: to > from ? neighbour + 1 : neighbour };
}

/** Today in the user's own time zone, as YYYY-MM-DD, the form of a due day. */
export function today(now: Date = new Date()): string {
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`;
}

/** A Task not done whose due day has passed; one due today is not overdue yet. */
export function overdue(task: Task, on: string): boolean {
  return !task.done && !!task.due && task.due < on;
}

/** The Problem codes the Projects and Tasks routes answer with, in words. */
export function taskProblem(code: string, description?: string): string {
  switch (code) {
    case "invalid-fields":
      return description === "due" ? "Give the due date as a day." : "Give it a title.";
    case "project-not-found":
      return "That project is no longer there.";
    case "task-not-found":
      return "That task is no longer there.";
    default:
      return description ?? code;
  }
}
