/**
 * Projects and Tasks as the user ranks them: the list of Projects in priority order, and every Task in one global rank,
 * which a Project's backlog shows filtered to its own. A Task is in at most one Project. Pure, like relations.ts, so it is
 * testable without a DOM.
 */

import type { Project, Subtask, Task } from "../capture/port";

export type TasksTab = "projects" | "all";

export interface TasksState {
  tab: TasksTab;
  /** Undefined until the list is read. */
  projects?: Project[];
  /** Every Task in the global rank; undefined until read. */
  tasks?: Task[];
  /** The Tasks of the archived Projects, in the global rank; undefined until read. */
  archivedTasks?: Task[];
  /** Every Subtask, grouped by Task; undefined until read. They are not Tasks and have no place in the global rank. */
  subtasks?: Subtask[];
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

export function listedArchivedTasks(state: TasksState, archivedTasks: Task[]): TasksState {
  return { ...state, archivedTasks, problem: undefined };
}

export function listedSubtasks(state: TasksState, subtasks: Subtask[]): TasksState {
  return { ...state, subtasks, problem: undefined };
}

export function showTab(state: TasksState, tab: TasksTab): TasksState {
  return { ...state, tab, problem: undefined };
}

/** A Task opened from a link (`#/tasks/<id>`): shown on the All tasks tab. Not found leaves the view as it was; a Task
 * whose delete waits at its Connector is in no list, so it is not found. */
export function linkTarget(state: TasksState, taskId: string): { state: TasksState; found: boolean; done: boolean } {
  const task = state.tasks?.find((each) => each.taskId === taskId && !each.deleting);
  if (!task) return { state, found: false, done: false };
  return { state: { ...state, tab: "all", opened: undefined }, found: true, done: task.done };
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

/** The Subtasks of one Task, in their order. */
export function subtasksOf(subtasks: Subtask[], taskId: string): Subtask[] {
  return subtasks.filter((subtask) => subtask.taskId === taskId);
}

/** The Subtasks with `subtask` in place of the one with its id. */
export function replacedSubtask(subtasks: Subtask[], subtask: Subtask): Subtask[] {
  return subtasks.map((each) => (each.subtaskId === subtask.subtaskId ? subtask : each));
}

/** The Subtasks with those of `taskId` replaced by `own`, as a move of one of them answers. */
export function withSubtasksOf(subtasks: Subtask[], taskId: string, own: Subtask[]): Subtask[] {
  return [...subtasks.filter((subtask) => subtask.taskId !== taskId), ...own];
}

/** The Subtasks after their Task is completed: its open ones are done. Reopening the Task changes none. */
export function completedWith(subtasks: Subtask[], taskId: string): Subtask[] {
  return subtasks.map((subtask) => (subtask.taskId === taskId ? { ...subtask, done: true } : subtask));
}

/** A Task the user just completed: as it was before, and the ids of the Subtasks that were completed with it. */
export interface Completion {
  task: Task;
  subtaskIds: string[];
}

/** Completing a Task that repeats at its Connector moves it to its next day there at once (ADR 0050): marking it not
 * done again does not bring that day back, so no Undo is offered. */
export function undoable({ task }: Completion): boolean {
  return !(task.linked && task.repeats);
}

/** What the user is told when a Task is completed, with how many open Subtasks went with it. */
export function completedNotice({ task, subtaskIds }: Completion): string {
  const open = subtaskIds.length;
  return open === 0 ? `Marked ${task.title} done.` : `Marked ${task.title} done, and its ${open} open ${open === 1 ? "subtask" : "subtasks"} with it.`;
}

/** What the user calls each task Extension, by the id a link holds: the names the settings list. */
export type ExtensionNames = Record<string, string>;

/** The name of the Connector a Linked Task, linked Subtask or linked Project comes from; the id when no Extension is listed under it. */
export function nameOf(linked: string, names: ExtensionNames): string {
  return names[linked] ?? linked;
}

/** The name of the Connector of the linked Project a Task is in: where a Task that is not linked yet waits to be added. */
export function unsentTo(task: Pick<Task, "projectId">, projects: Project[], names: ExtensionNames): string {
  const linked = projects.find((project) => project.projectId === task.projectId)?.linked;
  return linked ? nameOf(linked, names) : "the Connector";
}

function notDeletedThere(title: string, name: string): string {
  return `Delete ${title}? It is not deleted at ${name}, so it comes back here after a few Syncs.`;
}

/** The question before a Task is deleted: how many Subtasks go with it. A Linked Task is deleted at its Connector too,
 * and the question names the Subtasks that go with it there. */
export function deleteTaskQuestion(task: Task, subtasks: Subtask[], names: ExtensionNames = {}, shared: string[] = []): string {
  if (task.linked && shared.includes(task.linked)) return notDeletedThere(task.title, nameOf(task.linked, names));
  const count = subtasks.length;
  if (task.linked) {
    const where = `${nameOf(task.linked, names)} too`;
    if (count === 0) return `Delete ${task.title}? It is deleted at ${where}.`;
    const titles = subtasks.map((subtask) => subtask.title).join(", ");
    return `Delete ${task.title}? It is deleted at ${where}, with its ${count} ${count === 1 ? "sub-task" : "sub-tasks"}: ${titles}.`;
  }
  if (count === 0) return `Delete ${task.title}?`;
  return `Delete ${task.title}? Its ${count} ${count === 1 ? "subtask is" : "subtasks are"} deleted with it.`;
}

/** The Subtasks that go with `subtask` when it is deleted: the sub-tasks below it at its Connector. */
export function subtasksBelow(subtasks: Subtask[], subtask: Subtask): Subtask[] {
  const below = subtask.below ?? [];
  return subtasks.filter((each) => below.includes(each.subtaskId));
}

/** The Subtasks after `subtask` is deleted: it and those below it are gone. */
export function withoutDeleted(subtasks: Subtask[], subtask: Subtask): Subtask[] {
  const gone = new Set([subtask.subtaskId, ...(subtask.below ?? [])]);
  return subtasks.filter((each) => !gone.has(each.subtaskId));
}

/** The question before a Subtask is deleted. A linked Subtask is deleted at its Connector with the sub-tasks below it,
 * and the question names them. */
export function deleteSubtaskQuestion(subtask: Subtask, below: Subtask[] = [], names: ExtensionNames = {}, shared: string[] = []): string {
  if (!subtask.linked) return `Delete ${subtask.title}?`;
  if (shared.includes(subtask.linked)) return notDeletedThere(subtask.title, nameOf(subtask.linked, names));
  const where = `Delete ${subtask.title}? It is deleted at ${nameOf(subtask.linked, names)} too`;
  if (below.length === 0) return `${where}.`;
  return `${where}, with its ${below.length} ${below.length === 1 ? "sub-task" : "sub-tasks"}: ${below.map((each) => each.title).join(", ")}.`;
}

/** The Tasks with `task` in place of the one with its id, as an assignment to a Project leaves the rank. */
export function replaced(tasks: Task[], task: Task): Task[] {
  return tasks.map((each) => (each.taskId === task.taskId ? task : each));
}

/** The list with the item at `from` moved to `to`, the others shifting to close the gap: what the position routes do. */
export function moveTo<T>(items: T[], from: number, to: number): T[] {
  if (from === to || from < 0 || to < 0 || from >= items.length || to >= items.length) return items;
  const next = items.slice();
  next.splice(to, 0, ...next.splice(from, 1));
  return next;
}

/** The Projects a list shows: archived ones only when asked for. */
export function shownProjects(projects: Project[], showArchived: boolean): Project[] {
  return showArchived ? projects : projects.filter((project) => !project.archived);
}

/** How long a Task the user just completed stays in its list, checked and crossed off, before it leaves. */
export const COMPLETED_HOLD_MS = 2000;

/** The Tasks the user just completed: each is held in its list, then leaves it. */
export type Completing = Record<string, "held" | "leaving">;

/** The Tasks a list shows: done ones only when asked for or while `completing`; one the user deleted that the Connector has not answered is in no list. */
export function visible(tasks: Task[], showDone: boolean, completing: Completing = {}): Task[] {
  return tasks.filter((task) => !task.deleting && (showDone || !task.done || task.taskId in completing));
}

/** A drag in a list that shows part of the global rank (a Project's backlog, or the Tasks not done) lands next to the
 * Task now at `to` (after it moving down, before it moving up), so a move to the list's top goes just above its first
 * Task, not to the top of the global rank. */
export function globalMove<T>(tasks: T[], shown: T[], from: number, to: number): { from: number; to: number } | undefined {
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

/** Where a Linked Task, linked Subtask or linked Project comes from, as the client says it; undefined for one that stays on this machine. */
export function origin(item: { linked?: string | null }, names: ExtensionNames = {}): string | undefined {
  return item.linked ? `from ${nameOf(item.linked, names)}` : undefined;
}

/** Whether the user can delete it, add a Subtask to it or put it in another Project here: not a Linked Task, a linked
 * Subtask or a linked Project. The title, description and due day of a Linked Task or linked Subtask are changed here
 * and sent to the Connector; so is the done mark. */
export function changeable(item: { linked?: string | null }): boolean {
  return !item.linked;
}

/** What to tell the user about the values a Sync replaced with the Connector's: undefined when none. */
export function replacedNote(item: Pick<Task, "replaced" | "linked">, names: ExtensionNames = {}): string | undefined {
  const lost = item.replaced;
  if (!lost) return undefined;
  const yours = [
    lost.title != null && `title "${lost.title}"`,
    lost.description != null && (lost.description ? `description "${lost.description}"` : "an empty description"),
    lost.due != null && (lost.due ? `due day ${lost.due}` : "no due day"),
  ].filter(Boolean);
  if (yours.length === 0) return undefined;
  const name = item.linked ? nameOf(item.linked, names) : "The Connector";
  return `A change here was not kept: ${name}'s value stands. Yours was: ${yours.join("; ")}.`;
}

/** A Task with no link in a linked Project whose create does not wait stays on this machine only: it was made before
 * Tasks were added at the Connector, or moved into the Project. One whose create waits is "not sent yet" instead (`pending`). */
export function notSent(task: Pick<Task, "linked" | "projectId" | "pending">, projects: Project[]): boolean {
  return !task.linked && !task.pending && projects.some((project) => project.projectId === task.projectId && !!project.linked);
}

/** What to tell the user about a delete they made that a Sync did not carry out: undefined when there is nothing. */
export function noticeNote(item: Pick<Task, "notice" | "linked">, names: ExtensionNames = {}): string | undefined {
  const name = item.linked ? nameOf(item.linked, names) : "The Connector";
  switch (item.notice) {
    case "delete-failed":
      return `The delete was not carried out: ${name} did not accept it. It is back here.`;
    case "changed-at-connector":
      return `It was changed at ${name} since the last Sync, so it was not deleted. ${name}'s version is shown.`;
    default:
      return undefined;
  }
}

/** What stops the lists from being read again in the background: the read must not replace what the user is working on. */
export interface Progress {
  visible: boolean;
  busy: boolean;
  editing: boolean;
  confirming: boolean;
  drafting: boolean;
  dragging: boolean;
  /** A Task just completed is still in its list. */
  completing: boolean;
}

export function mayRefetch(progress: Progress): boolean {
  return progress.visible && !progress.busy && !progress.editing && !progress.confirming && !progress.drafting && !progress.dragging && !progress.completing;
}

/** The answer to a background read is dropped when the user changed something after it was sent (`sent` and `now` count the user's actions). */
export function answerIsStale(sent: number, now: number): boolean {
  return sent !== now;
}

/** A Task not done whose due day has passed; one due today is not overdue yet. */
export function overdue(task: Pick<Task, "done" | "due">, on: string): boolean {
  return !task.done && !!task.due && task.due < on;
}

/**
 * The Problem codes the Projects and Tasks routes answer with, in words. The description of a refusal for a linked item
 * is the id of its Extension: it is named by its listed name, and "its task manager" stands in for an id not listed.
 */
export function taskProblem(code: string, description?: string, names: ExtensionNames = {}): string {
  const from = (description && names[description]) || "its task manager";
  switch (code) {
    case "invalid-fields":
      return description === "due" ? "Give the due date as a day." : "Give it a title.";
    case "project-not-found":
      return "That project is no longer there.";
    case "project-archived":
      return "That project is archived. Bring it back to change it.";
    case "linked-task":
    case "linked-subtask":
    case "linked-project":
      return `That comes from ${from} and cannot be changed here yet.`;
    case "repeating-task":
      return `That repeats, so its due day is changed in ${from}.`;
    case "local-subtasks":
      return "This task has sub-tasks that exist only here. Delete or move them first, then delete the task.";
    case "task-not-found":
      return "That task is no longer there.";
    case "subtask-not-found":
      return "That subtask is no longer there.";
    default:
      return description ?? code;
  }
}
