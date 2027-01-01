import { useEffect, useLayoutEffect, useRef, useState, type FormEvent, type PointerEvent, type ReactNode } from "react";
import {
  closestCenter,
  DndContext,
  DragOverlay,
  KeyboardSensor,
  PointerSensor,
  useSensor,
  useSensors,
  type Announcements,
  type DragEndEvent,
  type Modifier,
  type UniqueIdentifier,
} from "@dnd-kit/core";
import { SortableContext, sortableKeyboardCoordinates, useSortable, verticalListSortingStrategy } from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import type { Project, Subtask, Task, TaskBase } from "../capture/port";
import type { Outcome } from "./EraseView";
import { Icon, type IconName } from "./Icon";
import { RowMenu } from "./RowMenu";
import { LoadError } from "./FeaturesView";
import { LoadingRows } from "./LoadingRows";
import { SegmentedTabs, tabId } from "./SegmentedTabs";
import { motionToken, prefersReducedMotion } from "./motion";
import { mailHref } from "./route";
import { answerIsStale, close, COMPLETED_HOLD_MS, completedNotice, completedWith, deleteSubtaskQuestion, deleteTaskQuestion, subtasksBelow, withoutDeleted, failed, globalMove, initialTasksState, linkTarget, replaced, replacedSubtask, listedArchivedTasks, listedProjects, listedSubtasks, listedTasks, changeable, mayRefetch, moveTo, notSent, open, nameOf, noticeNote, origin, replacedNote, shownProjects, showTab, overdue, subtasksOf, tasksOf, today, undoable, unsentTo, visible, withSubtasksOf, type Completing, type Completion, type ExtensionNames, type TasksState, type TasksTab } from "./tasks";

// The Sync runs in the background and changes the lists: they are read again this often (as App.tsx reads the Sessions).
const TASKS_READ_INTERVAL_MS = 15_000;

/** How long the note with Undo stays after a Task is completed; it waits while the pointer or the focus is on it. */
const UNDO_MS = 10_000;

export interface TasksActions {
  /** The Task of the address (#/tasks/<id>): shown on the All tasks tab and focused. */
  openId?: string;
  onListProjects: () => Promise<Outcome<Project[]>>;
  onCreateProject: (title: string, description: string) => Promise<Outcome<Project>>;
  onMoveProject: (projectId: string, position: number) => Promise<Outcome<Project[]>>;
  onListTasks: () => Promise<Outcome<Task[]>>;
  onListArchivedTasks: () => Promise<Outcome<Task[]>>;
  onArchiveProject: (projectId: string, archived: boolean) => Promise<Outcome<Project>>;
  onCreateTask: (projectId: string | undefined, title: string, description: string, due?: string) => Promise<Outcome<Task>>;
  onMoveTask: (taskId: string, position: number) => Promise<Outcome<Task[]>>;
  onAssignTask: (taskId: string, projectId: string | undefined) => Promise<Outcome<Task>>;
  onEditProject: (projectId: string, title: string, description: string) => Promise<Outcome<Project>>;
  onDeleteProject: (projectId: string) => Promise<Outcome<void>>;
  onEditTask: (taskId: string, title: string, description: string, due?: string, base?: TaskBase) => Promise<Outcome<Task>>;
  onDeleteTask: (taskId: string) => Promise<Outcome<void>>;
  onSetTaskDone: (taskId: string, done: boolean) => Promise<Outcome<Task>>;
  onListSubtasks: () => Promise<Outcome<Subtask[]>>;
  onCreateSubtask: (taskId: string, title: string, description: string, due?: string) => Promise<Outcome<Subtask>>;
  onEditSubtask: (subtaskId: string, title: string, description: string, due?: string, base?: TaskBase) => Promise<Outcome<Subtask>>;
  onDismissReplaced: (taskId: string) => Promise<Outcome<Task>>;
  onDismissReplacedSubtask: (subtaskId: string) => Promise<Outcome<Subtask>>;
  onSetSubtaskDone: (subtaskId: string, done: boolean) => Promise<Outcome<Subtask>>;
  onMoveSubtask: (subtaskId: string, position: number) => Promise<Outcome<Subtask[]>>;
  onDeleteSubtask: (subtaskId: string) => Promise<Outcome<void>>;
  /** What the user calls each task Extension, by id: the names of the Connectors the items come from. */
  names: ExtensionNames;
  /** The ids of the task Extensions that do not carry out a delete made here. */
  shared: string[];
}

/** The user's Projects in priority order, and every Task in one global rank; an opened Project shows its own Tasks in it. A
 * Task is one line until the user opens it; one Task is open at a time, with its Subtasks and its controls. */
export function TasksView({ onListProjects, onCreateProject, onMoveProject, onListTasks, onListArchivedTasks, onArchiveProject, onCreateTask, onMoveTask, onAssignTask, onEditProject, onDeleteProject, onEditTask, onDeleteTask, onSetTaskDone, onListSubtasks, onCreateSubtask, onEditSubtask, onDismissReplaced, onDismissReplacedSubtask, onSetSubtaskDone, onMoveSubtask, onDeleteSubtask, names, shared, openId }: TasksActions) {
  const [state, setState] = useState<TasksState>(initialTasksState);
  const [busy, setBusy] = useState(false);
  const [drafting, setDrafting] = useState(false);
  const [editing, setEditing] = useState<string | undefined>(undefined);
  const [confirming, setConfirming] = useState<string | undefined>(undefined);
  const [showDone, setShowDone] = useState(false);
  const [showArchived, setShowArchived] = useState(false);
  const [addingSubtaskTo, setAddingSubtaskTo] = useState<string | undefined>(undefined);
  const [expanded, setExpanded] = useState<string | undefined>(undefined);
  /** The Task completed last, while its note with Undo shows. */
  const [completion, setCompletion] = useState<Completion | undefined>(undefined);
  const [completing, setCompleting] = useState<Completing>({});
  const completingTimers = useRef(new Map<string, ReturnType<typeof setTimeout>>());
  const undoRef = useRef<HTMLDivElement>(null);
  const returnTo = useRef<string | undefined>(undefined);
  const dragging = useRef(false);
  const actions = useRef(0);
  const inProgress = useRef({ busy: false, editing: false, confirming: false, drafting: false, completing: false });
  inProgress.current = { busy, editing: editing !== undefined, confirming: confirming !== undefined, drafting: drafting || addingSubtaskTo !== undefined, completing: Object.keys(completing).length > 0 };

  /** Every action but reading starts here: the notice of the last one is gone, as `problem` is. */
  function begin() {
    actions.current += 1;
    setBusy(true);
    setCompletion(undefined);
  }

  /** Holds a completed Task in its list, then lets its row leave. Timers, not the animation's end: the row can unmount. */
  function hold(taskId: string) {
    setCompleting((current) => ({ ...current, [taskId]: "held" }));
    const leave = () => {
      setCompleting((current) => ({ ...current, [taskId]: "leaving" }));
      completingTimers.current.set(taskId, setTimeout(() => release(taskId), prefersReducedMotion() ? 0 : motionToken("--dur-slow")));
    };
    clearTimeout(completingTimers.current.get(taskId));
    completingTimers.current.set(taskId, setTimeout(leave, COMPLETED_HOLD_MS));
  }

  function release(taskId: string) {
    clearTimeout(completingTimers.current.get(taskId));
    completingTimers.current.delete(taskId);
    setCompleting(({ [taskId]: _gone, ...others }) => others);
  }

  useEffect(() => {
    const timers = completingTimers.current;
    return () => timers.forEach(clearTimeout);
  }, []);

  useEffect(() => {
    if (!completion) return;
    const handle = setInterval(() => {
      if (!undoRef.current?.matches(":hover, :focus-within")) setCompletion(undefined);
    }, UNDO_MS);
    return () => clearInterval(handle);
  }, [completion]);

  async function readProjects(sent?: number) {
    const outcome = await onListProjects();
    if (sent !== undefined && answerIsStale(sent, actions.current)) return;
    setState((current) => (outcome.ok ? listedProjects(current, outcome.value) : failed(current, outcome.problem)));
  }

  async function readTasks(sent?: number) {
    const outcome = await onListTasks();
    if (sent !== undefined && answerIsStale(sent, actions.current)) return;
    setState((current) => (outcome.ok ? listedTasks(current, outcome.value) : failed(current, outcome.problem)));
  }

  async function readArchivedTasks(sent?: number) {
    const outcome = await onListArchivedTasks();
    if (sent !== undefined && answerIsStale(sent, actions.current)) return;
    setState((current) => (outcome.ok ? listedArchivedTasks(current, outcome.value) : failed(current, outcome.problem)));
  }

  async function readSubtasks(sent?: number) {
    const outcome = await onListSubtasks();
    if (sent !== undefined && answerIsStale(sent, actions.current)) return;
    setState((current) => (outcome.ok ? listedSubtasks(current, outcome.value) : failed(current, outcome.problem)));
  }

  useEffect(() => {
    void readProjects();
    void readTasks();
    void readArchivedTasks();
    void readSubtasks();
  }, []);

  // A background Sync changes the lists: read them again, unless the user is working on one.
  useEffect(() => {
    const handle = setInterval(() => {
      if (!mayRefetch({ visible: document.visibilityState === "visible", dragging: dragging.current, ...inProgress.current })) return;
      // An answer to a read sent before the user's last change would put the old state back.
      const sent = actions.current;
      void readProjects(sent);
      void readTasks(sent);
      void readArchivedTasks(sent);
      void readSubtasks(sent);
    }, TASKS_READ_INTERVAL_MS);
    return () => clearInterval(handle);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    if (state.opened || !returnTo.current) return;
    document.querySelector<HTMLElement>(`[data-project-id="${returnTo.current}"]`)?.focus();
    returnTo.current = undefined;
  }, [state.opened]);

  const listed = state.tasks !== undefined;
  /** The address whose "no longer exists" the user has gone on from. */
  const [passed, setPassed] = useState<string | undefined>(undefined);
  const goneRef = useRef<HTMLParagraphElement>(null);
  const gone = openId !== undefined && openId !== passed && listed && !linkTarget(state, openId).found;
  useEffect(() => {
    if (openId === undefined || !listed) return;
    const target = linkTarget(state, openId);
    if (!target.found) {
      goneRef.current?.focus();
      return;
    }
    setState(target.state);
    if (target.done) setShowDone(true);
    expand(openId);
    // After the render that shows the row.
    requestAnimationFrame(() => {
      const row = document.querySelector<HTMLElement>(`[data-task-id="${window.CSS.escape(openId)}"]`);
      row?.scrollIntoView({ block: "center" });
      row?.focus();
    });
  }, [openId, listed]);

  /** A form or question of the Task that closes goes with it: left behind, it would hold back the background reads. */
  function expand(taskId: string | undefined) {
    setAddingSubtaskTo(undefined);
    setConfirming(undefined);
    setEditing(undefined);
    setExpanded(taskId);
  }

  function openProject(projectId: string) {
    setDrafting(false);
    setState((current) => open(current, projectId));
  }

  function backToProjects() {
    setDrafting(false);
    returnTo.current = state.opened;
    setState(close);
  }

  function switchTab(tab: TasksTab) {
    setDrafting(false);
    setState((current) => showTab(current, tab));
  }

  async function addProject({ title, description }: Draft) {
    begin();
    const outcome = await onCreateProject(title, description);
    setBusy(false);
    if (!outcome.ok) {
      setState((current) => failed(current, outcome.problem));
      return false;
    }
    await readProjects();
    return true;
  }

  async function addTask({ title, description, projectId, due }: Draft) {
    begin();
    const outcome = await onCreateTask(projectId, title, description, due);
    setBusy(false);
    setState((current) => (outcome.ok ? listedTasks(current, [...(current.tasks ?? []), outcome.value]) : failed(current, outcome.problem)));
    return outcome.ok;
  }

  async function assignTask(taskId: string, projectId: string | undefined) {
    begin();
    const outcome = await onAssignTask(taskId, projectId);
    setBusy(false);
    setState((current) => (outcome.ok ? listedTasks(current, replaced(current.tasks ?? [], outcome.value)) : failed(current, outcome.problem)));
  }

  async function editProject(projectId: string, { title, description }: Draft) {
    begin();
    const outcome = await onEditProject(projectId, title, description);
    setBusy(false);
    if (!outcome.ok) {
      setState((current) => failed(current, outcome.problem));
      return false;
    }
    setEditing(undefined);
    setState((current) => listedProjects(current, (current.projects ?? []).map((each) => (each.projectId === projectId ? outcome.value : each))));
    return true;
  }

  /** The Project's Tasks leave the list of all Tasks or rejoin it, so all three lists are read again. */
  async function archiveProject(projectId: string, archived: boolean) {
    begin();
    const outcome = await onArchiveProject(projectId, archived);
    setBusy(false);
    if (!outcome.ok) {
      setState((current) => failed(current, outcome.problem));
      return;
    }
    await Promise.all([readProjects(), readTasks(), readArchivedTasks()]);
  }

  async function deleteProject(projectId: string) {
    setConfirming(undefined);
    begin();
    const outcome = await onDeleteProject(projectId);
    setBusy(false);
    if (!outcome.ok) {
      setState((current) => failed(current, outcome.problem));
      return;
    }
    setState((current) => listedProjects(current, (current.projects ?? []).filter((each) => each.projectId !== projectId)));
    await Promise.all([readTasks(), readArchivedTasks()]);
  }

  async function editTask(taskId: string, { title, description, due, base }: Draft) {
    begin();
    const outcome = await onEditTask(taskId, title, description, due, base);
    setBusy(false);
    if (!outcome.ok) {
      setState((current) => failed(current, outcome.problem));
      return false;
    }
    setEditing(undefined);
    setState((current) => listedTasks(current, replaced(current.tasks ?? [], outcome.value)));
    return true;
  }

  async function deleteTask(taskId: string) {
    setConfirming(undefined);
    begin();
    const outcome = await onDeleteTask(taskId);
    setBusy(false);
    setState((current) => {
      if (!outcome.ok) return failed(current, outcome.problem);
      const left = listedSubtasks(current, (current.subtasks ?? []).filter((each) => each.taskId !== taskId));
      return listedTasks(left, (current.tasks ?? []).filter((each) => each.taskId !== taskId));
    });
  }

  async function completeTask(task: Task) {
    const subtaskIds = subtasksOf(state.subtasks ?? [], task.taskId).filter((each) => !each.done).map((each) => each.subtaskId);
    begin();
    // The check answers the click, not the backend.
    setState((current) => listedTasks(current, replaced(current.tasks ?? [], { ...task, done: true })));
    hold(task.taskId);
    const outcome = await onSetTaskDone(task.taskId, true);
    setBusy(false);
    if (!outcome.ok) {
      release(task.taskId);
      setState((current) => failed(listedTasks(current, replaced(current.tasks ?? [], task)), outcome.problem));
      return;
    }
    setCompletion({ task, subtaskIds });
    setState((current) => {
      const completed = current.subtasks ? listedSubtasks(current, completedWith(current.subtasks, task.taskId)) : current;
      return listedTasks(completed, replaced(current.tasks ?? [], outcome.value));
    });
  }

  /** Marks a Task not done. As the Undo of its completion it also reopens the Subtasks that were completed with it. */
  async function reopenTask(taskId: string, subtaskIds: string[] = []) {
    begin();
    const outcome = await onSetTaskDone(taskId, false);
    if (!outcome.ok) {
      setBusy(false);
      setState((current) => failed(current, outcome.problem));
      return;
    }
    release(taskId);
    setState((current) => listedTasks(current, replaced(current.tasks ?? [], outcome.value)));
    for (const subtaskId of subtaskIds) {
      const reopened = await onSetSubtaskDone(subtaskId, false);
      setState((current) => (reopened.ok ? listedSubtasks(current, replacedSubtask(current.subtasks ?? [], reopened.value)) : failed(current, reopened.problem)));
      if (!reopened.ok) break;
    }
    setBusy(false);
  }

  function setDone(task: Task, done: boolean) {
    if (done) return completeTask(task);
    return reopenTask(task.taskId, completion?.task.taskId === task.taskId ? completion.subtaskIds : []);
  }

  async function dismissTask(taskId: string) {
    begin();
    const outcome = await onDismissReplaced(taskId);
    setBusy(false);
    setState((current) => (outcome.ok ? listedTasks(current, replaced(current.tasks ?? [], outcome.value)) : failed(current, outcome.problem)));
  }

  async function dismissSubtask(subtaskId: string) {
    begin();
    const outcome = await onDismissReplacedSubtask(subtaskId);
    setBusy(false);
    setState((current) => (outcome.ok ? listedSubtasks(current, replacedSubtask(current.subtasks ?? [], outcome.value)) : failed(current, outcome.problem)));
  }

  async function addSubtask(taskId: string, { title, description, due }: Draft) {
    begin();
    const outcome = await onCreateSubtask(taskId, title, description, due);
    setBusy(false);
    setState((current) => (outcome.ok ? listedSubtasks(current, [...(current.subtasks ?? []), outcome.value]) : failed(current, outcome.problem)));
    return outcome.ok;
  }

  async function editSubtask(subtaskId: string, { title, description, due, base }: Draft) {
    begin();
    const outcome = await onEditSubtask(subtaskId, title, description, due, base);
    setBusy(false);
    if (!outcome.ok) {
      setState((current) => failed(current, outcome.problem));
      return false;
    }
    setEditing(undefined);
    setState((current) => listedSubtasks(current, replacedSubtask(current.subtasks ?? [], outcome.value)));
    return true;
  }

  async function setSubtaskDone(subtaskId: string, done: boolean) {
    begin();
    const outcome = await onSetSubtaskDone(subtaskId, done);
    setBusy(false);
    setState((current) => (outcome.ok ? listedSubtasks(current, replacedSubtask(current.subtasks ?? [], outcome.value)) : failed(current, outcome.problem)));
  }

  async function moveSubtask(taskId: string, subtaskId: string, to: number) {
    begin();
    const outcome = await onMoveSubtask(subtaskId, to);
    setBusy(false);
    setState((current) => (outcome.ok ? listedSubtasks(current, withSubtasksOf(current.subtasks ?? [], taskId, outcome.value)) : failed(current, outcome.problem)));
  }

  async function deleteSubtask(subtask: Subtask) {
    setConfirming(undefined);
    begin();
    const outcome = await onDeleteSubtask(subtask.subtaskId);
    setBusy(false);
    setState((current) => (outcome.ok ? listedSubtasks(current, withoutDeleted(current.subtasks ?? [], subtask)) : failed(current, outcome.problem)));
  }

  function subtaskBlock(task: Task) {
    const own = subtasksOf(state.subtasks ?? [], task.taskId);
    return (
      <>
        {own.length > 0 && (
          <ul aria-label={`Subtasks of ${task.title}`} className="m-0 mt-2 list-none p-0">
            {own.map((subtask, index) => (
              <li key={subtask.subtaskId} className="subtask-row">
                {editing === subtask.subtaskId ? (
                  <DraftForm label={`Edit ${subtask.title}`} busy={busy} initial={subtask} dated dueLocked={subtask.repeats && subtask.linked ? nameOf(subtask.linked, names) : undefined} onSubmit={(draft) => editSubtask(subtask.subtaskId, draft)} onClose={() => setEditing(undefined)} />
                ) : (
                  <>
                    <label className="task-done-hit">
                      <input
                        type="checkbox"
                        aria-label={`Mark ${subtask.title} done`}
                        checked={subtask.done}
                        disabled={busy}
                        onChange={(event) => void setSubtaskDone(subtask.subtaskId, event.target.checked)}
                        className="task-done"
                      />
                    </label>
                    <Entry title={subtask.done ? <s className="text-muted">{subtask.title}</s> : subtask.title} description={subtask.description}>
                      <Origin of={subtask} names={names} repeats={subtask.repeats} pending={subtask.pending ? (subtask.linked ? nameOf(subtask.linked, names) : unsentTo(task, projects ?? [], names)) : undefined} />
                      <ReplacedNote item={subtask} names={names} busy={busy} onDismiss={() => void dismissSubtask(subtask.subtaskId)} />
                      <NoticeNote item={subtask} names={names} busy={busy} onDismiss={() => void dismissSubtask(subtask.subtaskId)} />
                      {subtask.due && <DueDay task={subtask} />}
                      {confirming === subtask.subtaskId && (
                        <ConfirmDelete question={deleteSubtaskQuestion(subtask, subtasksBelow(state.subtasks ?? [], subtask), names, shared)} onDelete={() => void deleteSubtask(subtask)} onCancel={() => setConfirming(undefined)} />
                      )}
                    </Entry>
                    <div className="subtask-actions">
                      <button type="button" aria-label={`Move ${subtask.title} up`} title="Move up" disabled={busy || index === 0} onClick={() => void moveSubtask(task.taskId, subtask.subtaskId, index - 1)} className="task-action">
                        <Icon name="chevron" className="h-4 w-4 rotate-180" />
                      </button>
                      <button type="button" aria-label={`Move ${subtask.title} down`} title="Move down" disabled={busy || index === own.length - 1} onClick={() => void moveSubtask(task.taskId, subtask.subtaskId, index + 1)} className="task-action">
                        <Icon name="chevron" />
                      </button>
                      <RowActions title={subtask.title} disabled={busy} onEdit={() => startEditing(subtask.subtaskId)} onDelete={() => setConfirming(subtask.subtaskId)} />
                    </div>
                    {/* A phone has no room for four buttons beside the title. */}
                    <div className="subtask-menu">
                      <RowMenu
                        label={`Actions for ${subtask.title}`}
                        disabled={busy}
                        className="task-action"
                        items={[
                          ...(index > 0 ? [{ label: "Move up", icon: "send" as const, onSelect: () => void moveSubtask(task.taskId, subtask.subtaskId, index - 1) }] : []),
                          ...(index < own.length - 1 ? [{ label: "Move down", icon: "chevron" as const, onSelect: () => void moveSubtask(task.taskId, subtask.subtaskId, index + 1) }] : []),
                          { label: "Edit", icon: "pencil", onSelect: () => startEditing(subtask.subtaskId) },
                          { label: "Delete", icon: "trash", danger: true, onSelect: () => setConfirming(subtask.subtaskId) },
                        ]}
                      />
                    </div>
                  </>
                )}
              </li>
            ))}
          </ul>
        )}
        {addingSubtaskTo === task.taskId && (
          <DraftForm label={`New subtask of ${task.title}`} busy={busy} dated onSubmit={(draft) => addSubtask(task.taskId, draft)} onClose={() => setAddingSubtaskTo(undefined)} />
        )}
      </>
    );
  }

  function taskRow(task: Task) {
    if (editing === task.taskId) {
      return <DraftForm label={`Edit ${task.title}`} busy={busy} initial={task} dated dueLocked={task.repeats && task.linked ? nameOf(task.linked, names) : undefined} onSubmit={(draft) => editTask(task.taskId, draft)} onClose={() => setEditing(undefined)} />;
    }
    const isOpen = expanded === task.taskId;
    const own = subtasksOf(state.subtasks ?? [], task.taskId);
    const project = projects?.find((each) => each.projectId === task.projectId);
    const unsent = notSent(task, projects ?? []) ? unsentTo(task, projects ?? [], names) : undefined;
    const pending = task.pending ? (task.linked ? nameOf(task.linked, names) : unsentTo(task, projects ?? [], names)) : undefined;
    return (
      <>
        <label className="task-done-hit" onPointerDown={keepFromRow}>
          <input
            type="checkbox"
            aria-label={`Mark ${task.title} done`}
            checked={task.done}
            disabled={busy}
            onChange={(event) => void setDone(task, event.target.checked)}
            onKeyDown={(event) => event.stopPropagation()}
            className="task-done"
          />
        </label>
        <div className="min-w-0 flex-1">
          <div className="task-line">
            <button
              type="button"
              data-task-id={task.taskId}
              aria-expanded={isOpen}
              aria-current={task.taskId === openId || undefined}
              onClick={() => expand(isOpen ? undefined : task.taskId)}
              className="task-toggle task-linked"
            >
              {task.done ? <s className="text-muted">{task.title}</s> : task.title}
            </button>
            {!isOpen && (
              <>
                <TaskMarks task={task} subtasks={own} unsent={unsent} pending={pending} />
                <span className="task-line-gap" />
                {task.due ? <DueMark task={task} /> : <span aria-hidden="true" className="task-line-due" />}
                {!state.opened && <span className="task-line-project">{project?.title}</span>}
              </>
            )}
          </div>
          <ReplacedNote item={task} names={names} busy={busy} onDismiss={() => void dismissTask(task.taskId)} />
          <NoticeNote item={task} names={names} busy={busy} onDismiss={() => void dismissTask(task.taskId)} />
          {isOpen && (
            <div className="task-details" onPointerDown={keepFromRow} onKeyDown={(event) => event.stopPropagation()}>
              <Description text={task.description} />
              <Origin of={task} names={names} repeats={task.repeats} unsent={unsent} pending={pending} />
              {task.due && <DueDay task={task} />}
              {subtaskBlock(task)}
              {confirming === task.taskId && (
                <ConfirmDelete question={deleteTaskQuestion(task, own, names, shared)} onDelete={() => void deleteTask(task.taskId)} onCancel={() => setConfirming(undefined)} />
              )}
              <div className="task-foot-row">
                {addingSubtaskTo !== task.taskId && (
                  <button type="button" aria-label={`Add subtask to ${task.title}`} disabled={busy} onClick={() => setAddingSubtaskTo(task.taskId)} className="task-add-subtask">
                    <Icon name="plus" />
                    Subtask
                  </button>
                )}
                <span className="task-line-gap" />
                <ProjectPicker task={task} projects={shownProjects(projects ?? [], false)} disabled={busy || !changeable(task)} onPick={assignTask} />
                <RowActions title={task.title} disabled={busy} onEdit={() => startEditing(task.taskId)} onDelete={() => setConfirming(task.taskId)} />
              </div>
            </div>
          )}
        </div>
      </>
    );
  }

  function startEditing(id: string) {
    setConfirming(undefined);
    setEditing(id);
  }

  async function moveProject(projects: Project[], projectId: string, from: number, to: number) {
    begin();
    setState((current) => ({ ...current, projects: moveTo(projects, from, to) }));
    const outcome = await onMoveProject(projectId, to);
    setBusy(false);
    setState((current) => (outcome.ok ? listedProjects(current, outcome.value) : failed({ ...current, projects }, outcome.problem)));
  }

  async function moveTask(tasks: Task[], taskId: string, from: number, to: number) {
    begin();
    setState((current) => listedTasks(current, moveTo(tasks, from, to)));
    const outcome = await onMoveTask(taskId, to);
    setBusy(false);
    setState((current) => (outcome.ok ? listedTasks(current, outcome.value) : failed(listedTasks(current, tasks), outcome.problem)));
  }

  const { projects, tasks, archivedTasks } = state;
  // Nothing could be read at all: one error with Retry, not a sentence over empty headings.
  if (state.problem && projects === undefined && tasks === undefined)
    return (
      <article aria-labelledby="view-title-tasks" className="page text-ink">
        <h2 id="view-title-tasks" className="sr-only">
          Tasks
        </h2>
        <LoadError
          text={state.problem}
          onRetry={async () => void (await Promise.all([readProjects(), readTasks(), readArchivedTasks(), readSubtasks()]))}
        />
      </article>
    );
  const archivedCount = projects?.filter((project) => project.archived).length ?? 0;
  const shownInList = projects && shownProjects(projects, showArchived);
  const shownAll = tasks && visible(tasks, showDone, completing);
  const opened = projects?.find((project) => project.projectId === state.opened);
  const problem = state.problem ? (
    <p role="alert" className="m-0 mb-4 break-words text-danger">
      {state.problem}
    </p>
  ) : null;
  // The status stays mounted, so a screen reader hears what is put in it.
  const undoNote = (
    <div ref={undoRef} className="task-undo" data-shown={completion ? "" : undefined}>
      <span role="status" className="min-w-0 break-words">
        {completion && completedNotice(completion)}
      </span>
      {completion && undoable(completion) && (
        <button type="button" disabled={busy} onClick={() => void reopenTask(completion.task.taskId, completion.subtaskIds)} className="hud-button">
          Undo
        </button>
      )}
    </div>
  );

  if (opened?.archived) {
    const own = tasksOf(archivedTasks ?? [], opened.projectId);
    return (
      <article aria-label={`Project ${opened.title}`} className="page text-ink">
        <p className="m-0 mb-4 flex items-center gap-2">
          <button type="button" onClick={backToProjects} className="hud-button">
            <Icon name="chevron" className="h-4 w-4 rotate-90" />
            Projects
          </button>
          <button type="button" disabled={busy} onClick={() => void archiveProject(opened.projectId, false)} className="hud-button">
            Bring back
          </button>
        </p>
        <div className="view-head">
          <h2 id="view-title-tasks" className="page-heading break-words">
            {opened.title}
          </h2>
        </div>
        {opened.description && <p className="m-0 mb-5 break-words whitespace-pre-wrap text-muted">{opened.description}</p>}
        {problem}
        <p className="m-0 mb-3 text-sm text-muted">Archived: bring it back to change it.</p>
        <section aria-label="Archived backlog">
          {own.length === 0 && <p className="m-0 text-muted">This project had no tasks when it was archived.</p>}
          <ul aria-label="Archived tasks" className="m-0 list-none space-y-2 p-0">
            {own.map((task) => (
              <li key={task.taskId} className="record">
                <Entry title={task.done ? <s className="text-muted">{task.title}</s> : task.title} description={task.description}>
                  {task.due && <p className="m-0 mt-1 text-xs text-muted">Due {dueText(task.due)}</p>}
                  <ul aria-label={`Subtasks of ${task.title}`} className="m-0 mt-2 list-none space-y-1 p-0 text-sm">
                    {subtasksOf(state.subtasks ?? [], task.taskId).map((subtask) => (
                      <li key={subtask.subtaskId}>{subtask.done ? <s className="text-muted">{subtask.title}</s> : subtask.title}</li>
                    ))}
                  </ul>
                </Entry>
              </li>
            ))}
          </ul>
        </section>
      </article>
    );
  }

  if (opened) {
    const own = tasks && tasksOf(tasks, opened.projectId);
    const shown = own && visible(own, showDone, completing);
    return (
      <article aria-label={`Project ${opened.title}`} className="page text-ink">
        <p className="m-0 mb-4">
          <button type="button" onClick={backToProjects} className="hud-button">
            <Icon name="chevron" className="h-4 w-4 rotate-90" />
            Projects
          </button>
        </p>
        <div className="view-head">
          <h2 id="view-title-tasks" className="page-heading break-words">
            {opened.title}
          </h2>
          {own !== undefined && own.length > 0 && <NewButton noun="task" drafting={drafting} onDraft={() => setDrafting(true)} />}
        </div>
        {opened.description && <p className="m-0 mb-5 break-words whitespace-pre-wrap text-muted">{opened.description}</p>}
        {problem}
        <section aria-label="Backlog">
          <ListHeader label="Backlog" count={own?.length}>
            <DoneToggle tasks={own} showDone={showDone} onToggle={() => setShowDone((current) => !current)} />
          </ListHeader>
          {drafting && (
            <DraftForm label="New task" busy={busy} dated onSubmit={(draft) => addTask({ ...draft, projectId: opened.projectId })} onClose={() => setDrafting(false)} />
          )}
          {own === undefined && !state.problem && <TaskSkeleton />}
          {own !== undefined && own.length === 0 && !drafting && (
            <EmptyList sentence="No tasks yet. Add the first one with New task." noun="task" onDraft={() => setDrafting(true)} />
          )}
          {own !== undefined && own.length > 0 && shown?.length === 0 && <p className="m-0 text-muted">All done. Show done to see them again.</p>}
          {tasks !== undefined && shown !== undefined && shown.length > 0 && (
            <RankedList
              label="Tasks by priority"
              items={shown}
              idOf={(task) => task.taskId}
              titleOf={(task) => task.title}
              disabled={busy}
              onDragging={(active) => (dragging.current = active)}
              onMove={(taskId, from, to) => {
                const move = globalMove(tasks, shown, from, to);
                if (move) void moveTask(tasks, taskId, move.from, move.to);
              }}
              phaseOf={(task) => (showDone && completing[task.taskId] === "leaving" ? undefined : completing[task.taskId])}
              render={taskRow}
            />
          )}
        </section>
        {undoNote}
      </article>
    );
  }

  return (
    <article aria-labelledby="view-title-tasks" onClickCapture={gone ? () => setPassed(openId) : undefined} className="page text-ink">
      <div className="view-head">
        <h2 id="view-title-tasks" className="page-heading page-heading-repeat">
          Tasks
        </h2>
        <SegmentedTabs
          label="Show"
          tabs={[
            { id: "projects", label: "Projects" },
            { id: "all", label: "All tasks" },
          ]}
          selected={state.tab}
          onSelect={switchTab}
          panelId="tasks-tab-panel"
          idPrefix="tasks"
        />
        {state.tab === "all"
          ? tasks !== undefined && tasks.length > 0 && <NewButton noun="task" drafting={drafting} onDraft={() => setDrafting(true)} className="ml-auto" />
          : projects !== undefined && projects.length > 0 && <NewButton noun="project" drafting={drafting} onDraft={() => setDrafting(true)} className="ml-auto" />}
      </div>
      {problem}
      {gone && (
        <p ref={goneRef} role="status" tabIndex={-1} className="m-0 mb-4 text-muted">
          That task no longer exists.
        </p>
      )}
      <div id="tasks-tab-panel" role="tabpanel" aria-labelledby={tabId("tasks", state.tab)}>
      {state.tab === "all" ? (
        <section aria-label="All tasks">
          <ListHeader label="All tasks" count={tasks?.length}>
            <DoneToggle tasks={tasks} showDone={showDone} onToggle={() => setShowDone((current) => !current)} />
          </ListHeader>
          {drafting && <DraftForm label="New task" busy={busy} projects={shownProjects(projects ?? [], false)} dated onSubmit={addTask} onClose={() => setDrafting(false)} />}
          {tasks === undefined && !state.problem && <TaskSkeleton />}
          {tasks !== undefined && tasks.length === 0 && !drafting && (
            <EmptyList sentence="No tasks yet. Add one with New task, or ask the assistant to turn a mail into a Task." noun="task" onDraft={() => setDrafting(true)} />
          )}
          {tasks !== undefined && tasks.length > 0 && shownAll?.length === 0 && <p className="m-0 text-muted">All done. Show done to see them again.</p>}
          {tasks !== undefined && shownAll !== undefined && shownAll.length > 0 && (
            <RankedList
              label="All tasks by priority"
              items={shownAll}
              idOf={(task) => task.taskId}
              titleOf={(task) => task.title}
              disabled={busy}
              onDragging={(active) => (dragging.current = active)}
              onMove={(taskId, from, to) => {
                const move = globalMove(tasks, shownAll, from, to);
                if (move) void moveTask(tasks, taskId, move.from, move.to);
              }}
              phaseOf={(task) => (showDone && completing[task.taskId] === "leaving" ? undefined : completing[task.taskId])}
              render={taskRow}
            />
          )}
        </section>
      ) : (
        <section aria-label="Projects">
          <ListHeader label="Projects" count={shownInList?.length}>
            <ArchivedToggle count={archivedCount} showArchived={showArchived} onToggle={() => setShowArchived((current) => !current)} />
          </ListHeader>
          {drafting && <DraftForm label="New project" busy={busy} onSubmit={addProject} onClose={() => setDrafting(false)} />}
          {projects === undefined && !state.problem && <TaskSkeleton />}
          {projects !== undefined && projects.length === 0 && !drafting && (
            <EmptyList sentence="No projects yet. Create one, or ask the assistant to turn a mail into a Task." noun="project" onDraft={() => setDrafting(true)} />
          )}
          {projects !== undefined && shownInList !== undefined && shownInList.length > 0 && (
            <RankedList
              label="Projects by priority"
              items={shownInList}
              idOf={(project) => project.projectId}
              titleOf={(project) => project.title}
              disabled={busy}
              onDragging={(active) => (dragging.current = active)}
              onMove={(projectId, from, to) => {
                const move = globalMove(projects, shownInList, from, to);
                if (move) void moveProject(projects, projectId, move.from, move.to);
              }}
              render={(project) => {
                if (editing === project.projectId) {
                  return (
                    <DraftForm
                      label={`Edit ${project.title}`}
                      busy={busy}
                      initial={project}
                      onSubmit={(draft) => editProject(project.projectId, draft)}
                      onClose={() => setEditing(undefined)}
                    />
                  );
                }
                const kept = project.archived ? archivedTasks : tasks;
                const owned = kept && tasksOf(kept, project.projectId).length;
                const open = kept && tasksOf(kept, project.projectId).filter((task) => !task.done);
                const next = open?.flatMap((task) => task.due ?? []).sort()[0];
                return (
                  <>
                    <Entry
                      title={
                        <button type="button" data-project-id={project.projectId} onClick={() => openProject(project.projectId)} className="task-open">
                          {project.title}
                        </button>
                      }
                      description={project.description}
                    >
                      {open && (
                        <p className={`m-0 text-xs ${next && next < today() ? "text-danger" : "text-muted"}`}>
                          {open.length} open{next && ` · next due ${dueText(next)}`}
                        </p>
                      )}
                      <Origin of={project} names={names} />
                      {confirming === project.projectId && (
                        <ConfirmDelete
                          question={`Delete ${project.title}? ${owned ? `Its ${countOf(owned, "task")} stay, without a project.` : "It has no tasks."}`}
                          onDelete={() => void deleteProject(project.projectId)}
                          onCancel={() => setConfirming(undefined)}
                        />
                      )}
                    </Entry>
                    <RowActions title={project.title} disabled={busy}>
                      <RowMenu
                        label={`Actions for ${project.title}`}
                        disabled={busy}
                        className="task-action"
                        items={[
                          ...(project.archived || !changeable(project) ? [] : [{ label: "Edit", icon: "pencil" as const, onSelect: () => startEditing(project.projectId) }]),
                          ...(changeable(project)
                            ? [
                                { label: project.archived ? "Bring back" : "Archive", icon: "records" as const, onSelect: () => void archiveProject(project.projectId, !project.archived) },
                                { label: "Delete", icon: "trash" as const, danger: true, onSelect: () => setConfirming(project.projectId) },
                              ]
                            : []),
                        ]}
                      />
                    </RowActions>
                  </>
                );
              }}
            />
          )}
        </section>
      )}
      </div>
      {undoNote}
    </article>
  );
}

/** The shape of the ranked rows while the lists load. */
function TaskSkeleton() {
  return (
    <LoadingRows
      label="Loading the Tasks."
      className="flex flex-col gap-2"
      row={
        <div className="record ranked-row">
          <span className="skeleton h-5 w-5 flex-none" />
          <span className="flex min-w-0 flex-1 flex-col gap-1.5">
            <span className="skeleton h-4 w-1/2" />
            <span className="skeleton h-3 w-1/3" />
          </span>
        </div>
      }
    />
  );
}

function countOf(count: number, noun: string) {
  return `${count} ${count === 1 ? noun : `${noun}s`}`;
}

/** A list's label and count, under the page title, and at its end the toggle for what the list hides. */
function ListHeader({ label, count, children }: { label: string; count?: number; children?: ReactNode }) {
  return (
    <div className="mb-2 flex min-h-8 items-center justify-between gap-3">
      <h3 className="hud-label m-0 whitespace-nowrap">
        {label}
        {count !== undefined && <span className="text-muted"> · {count}</span>}
      </h3>
      {children}
    </div>
  );
}

/** The page's primary action, beside its title. */
function NewButton({ noun, drafting, onDraft, className = "" }: { noun: string; drafting: boolean; onDraft: () => void; className?: string }) {
  return (
    <button type="button" onClick={onDraft} disabled={drafting} className={`hud-button hud-button-quiet min-h-9 text-sm ${className}`}>
      <Icon name="plus" />
      New {noun}
    </button>
  );
}

/** An empty list: what it holds, and the action that fills it (the title row leaves it out while the list is empty). */
function EmptyList({ sentence, noun, onDraft }: { sentence: string; noun: string; onDraft: () => void }) {
  return (
    <div className="empty-list flex min-h-[min(18rem,40vh)] flex-col items-center justify-center gap-3 text-center">
      <p className="m-0 text-muted">{sentence}</p>
      <button type="button" onClick={onDraft} className="hud-button">
        <Icon name="plus" />
        New {noun}
      </button>
    </div>
  );
}

/** Done Tasks are hidden until the user asks for them; they keep their place in the rank. */
function DoneToggle({ tasks, showDone, onToggle }: { tasks?: Task[]; showDone: boolean; onToggle: () => void }) {
  const done = tasks?.filter((task) => task.done).length ?? 0;
  if (done === 0) return null;
  return (
    <button type="button" aria-pressed={showDone} onClick={onToggle} className="mail-chip">
      Show done ({done})
    </button>
  );
}

/** Archived Projects and their Tasks are hidden until the user asks for them; they keep their place in the order. */
function ArchivedToggle({ count, showArchived, onToggle }: { count: number; showArchived: boolean; onToggle: () => void }) {
  if (count === 0) return null;
  return (
    <button type="button" aria-pressed={showArchived} onClick={onToggle} className="mail-chip">
      Show archived ({count})
    </button>
  );
}

export function Entry({ title, description, children }: { title: ReactNode; description: string; children?: ReactNode }) {
  return (
    <div className="min-w-0 flex-1">
      <div className="break-words">{title}</div>
      <Description text={description} />
      {children}
    </div>
  );
}

/** A Task a Mail Inbox Run made has only the link to its mail as description (ADR 0076). */
function Description({ text }: { text: string }) {
  if (/^#\/mail\/[^\n]+$/.test(text)) {
    return (
      <a href={mailHref(text.slice("#/mail/".length))} className="mt-1 inline-block text-sm text-accent underline">
        Open the mail
      </a>
    );
  }
  return text ? <p className="m-0 mt-1 text-sm break-words whitespace-pre-wrap text-muted">{text}</p> : null;
}

/** What a closed Task holds, as small marks beside its title: the words are in the open Task and for a screen reader. */
function TaskMarks({ task, subtasks, unsent, pending }: { task: Task; subtasks: Subtask[]; unsent?: string; pending?: string }) {
  const done = subtasks.filter((each) => each.done).length;
  const waiting = pending ? `not sent to ${pending} yet` : unsent && `only here, not in ${unsent}`;
  if (!task.description && subtasks.length === 0 && !task.repeats && !waiting) return null;
  return (
    <span className="task-marks">
      {task.description && <Mark icon="notebook" says="Has a description" />}
      {subtasks.length > 0 && (
        <Mark icon="tasks" says={`${done} of ${countOf(subtasks.length, "subtask")} done`}>
          {done}/{subtasks.length}
        </Mark>
      )}
      {task.repeats && <Mark icon="repeat" says={`Repeats: ${task.repeats}`} />}
      {waiting && <Mark icon="clock" says={waiting} />}
    </span>
  );
}

function Mark({ icon, says, children }: { icon: IconName; says: string; children?: ReactNode }) {
  return (
    <span className="inline-flex items-center gap-1">
      <Icon name={icon} className="h-3.5 w-3.5" />
      {children && <span aria-hidden="true">{children}</span>}
      <span className="sr-only">{says}</span>
    </span>
  );
}

/** Keeps a pointer on a row's own controls from starting a drag of the row. */
function keepFromRow(event: PointerEvent) {
  event.stopPropagation();
}

function RowActions({ title, disabled, onEdit, onDelete, children }: { title: string; disabled: boolean; onEdit?: () => void; onDelete?: () => void; children?: ReactNode }) {
  return (
    <div className="flex flex-none gap-1" onPointerDown={keepFromRow}>
      {children}
      {onEdit && (
        <button type="button" aria-label={`Edit ${title}`} title="Edit" disabled={disabled} onClick={onEdit} className="task-action">
          <Icon name="pencil" />
        </button>
      )}
      {onDelete && (
        <button type="button" aria-label={`Delete ${title}`} title="Delete" disabled={disabled} onClick={onDelete} className="task-action task-action-danger">
          <Icon name="trash" />
        </button>
      )}
    </div>
  );
}

export function ConfirmDelete({ question, onDelete, onCancel }: { question: string; onDelete: () => void; onCancel: () => void }) {
  return (
    <div
      role="group"
      aria-label="Confirm delete"
      onPointerDown={keepFromRow}
      onKeyDown={(event) => event.key === "Escape" && onCancel()}
      className="danger-zone mt-2 flex flex-wrap items-center gap-2 text-ink"
    >
      <span>{question}</span>
      <button type="button" onClick={onDelete} className="hud-button hud-button-danger">
        Delete
      </button>
      <button type="button" onClick={onCancel} className="hud-button" autoFocus>
        Cancel
      </button>
    </div>
  );
}

const vertical: Modifier = ({ transform }) => ({ ...transform, x: 0 });

/** A list ranked by dragging a row, or by keyboard: Space on a row's grip picks it up, arrows move it, Space drops. */
function RankedList<T>({
  label,
  items,
  idOf,
  titleOf,
  disabled,
  onMove,
  onDragging,
  phaseOf,
  render,
}: {
  label: string;
  items: T[];
  idOf: (item: T) => string;
  titleOf: (item: T) => string;
  disabled: boolean;
  onMove: (id: string, from: number, to: number) => void;
  /** Tells the list that a drag is under way, so a read of the lists in the background waits. */
  onDragging: (active: boolean) => void;
  /** Whether an item was just completed, and is held or leaves. */
  phaseOf?: (item: T) => Completing[string] | undefined;
  render: (item: T) => ReactNode;
}) {
  const [active, setActive] = useState<UniqueIdentifier | undefined>(undefined);
  const sensors = useSensors(
    useSensor(PointerSensor, { activationConstraint: { distance: 4 } }),
    useSensor(KeyboardSensor, { coordinateGetter: sortableKeyboardCoordinates }),
  );
  const ids = items.map(idOf);
  const titles = new Map(items.map((item) => [idOf(item), titleOf(item)]));
  const titled = (id: UniqueIdentifier) => titles.get(String(id)) ?? "";
  const place = (id: UniqueIdentifier) => `position ${ids.indexOf(String(id)) + 1} of ${ids.length}`;
  const announcements: Announcements = {
    onDragStart: ({ active }) => `Picked up ${titled(active.id)}, ${place(active.id)}.`,
    onDragOver: ({ active, over }) => (over ? `${titled(active.id)} moved to ${place(over.id)}.` : `${titled(active.id)} is outside the list.`),
    onDragEnd: ({ active, over }) => (over ? `${titled(active.id)} dropped at ${place(over.id)}.` : `${titled(active.id)} put back.`),
    onDragCancel: ({ active }) => `Moving ${titled(active.id)} cancelled, put back.`,
  };

  function drop({ active, over }: DragEndEvent) {
    setActive(undefined);
    onDragging(false);
    if (!over) return;
    const from = ids.indexOf(String(active.id));
    const to = ids.indexOf(String(over.id));
    if (from !== to) onMove(String(active.id), from, to);
  }

  return (
    <DndContext
      sensors={sensors}
      collisionDetection={closestCenter}
      modifiers={[vertical]}
      accessibility={{ announcements }}
      onDragStart={({ active }) => {
        setActive(active.id);
        onDragging(true);
      }}
      onDragEnd={drop}
      onDragCancel={() => {
        setActive(undefined);
        onDragging(false);
      }}
    >
      <SortableContext items={ids} strategy={verticalListSortingStrategy} disabled={disabled}>
        <ol aria-label={label} className="m-0 list-none p-0">
          {items.map((item) => (
            <RankedRow key={idOf(item)} id={idOf(item)} title={titleOf(item)} phase={phaseOf?.(item)}>
              {render(item)}
            </RankedRow>
          ))}
        </ol>
      </SortableContext>
      <DragOverlay>
        {items
          .filter((item) => idOf(item) === active)
          .map((item) => (
            <div key={idOf(item)} className="record ranked-row ranked-row-lifted">
              <span className="ranked-grip">
                <Icon name="grip" />
              </span>
              {render(item)}
            </div>
          ))}
      </DragOverlay>
    </DndContext>
  );
}

function RankedRow({ id, title, phase, children }: { id: string; title: string; phase?: Completing[string]; children: ReactNode }) {
  const { attributes, listeners, setNodeRef, setActivatorNodeRef, transform, transition, isDragging } = useSortable({ id });
  const row = useRef<HTMLLIElement | null>(null);

  // From the row's own height, which a wrapped title or an open Task makes any height, so the rows below move up.
  useLayoutEffect(() => {
    const leaving = row.current;
    if (phase !== "leaving" || !leaving) return;
    if (leaving.contains(document.activeElement)) {
      const next = leaving.nextElementSibling ?? leaving.previousElementSibling;
      next?.querySelector<HTMLElement>(".task-done")?.focus({ preventScroll: true });
    }
    if (prefersReducedMotion()) return;
    const { height, paddingBlock, marginBlock } = getComputedStyle(leaving);
    const fold = leaving.animate(
      [
        { height, paddingBlock, marginBlock, opacity: 1 },
        { height, paddingBlock, marginBlock, opacity: 0, offset: 0.4 },
        { height: "0px", paddingBlock: "0px", marginBlock: "0px", opacity: 0 },
      ],
      { duration: motionToken("--dur-slow"), easing: motionToken("--ease-out"), fill: "forwards" },
    );
    return () => fold.cancel();
  }, [phase]);

  return (
    <li
      ref={(element) => {
        row.current = element;
        setNodeRef(element);
      }}
      data-completing={phase}
      style={{ transform: CSS.Translate.toString(transform), transition }}
      {...listeners}
      data-dragging={isDragging || undefined}
      className="record ranked-row"
    >
      <button
        type="button"
        ref={setActivatorNodeRef}
        {...attributes}
        aria-label={`Reorder ${title}`}
        className="ranked-grip"
      >
        <Icon name="grip" />
      </button>
      {children}
    </li>
  );
}

/** The Project of a Task, picked on its row. Its pointer and key events stay off the row, so picking never starts a drag. */
function ProjectPicker({ task, projects, disabled, onPick }: { task: Task; projects: Project[]; disabled: boolean; onPick: (taskId: string, projectId: string | undefined) => void }) {
  return (
    <select
      aria-label={`Project of ${task.title}`}
      value={task.projectId ?? ""}
      disabled={disabled}
      onChange={(event) => onPick(task.taskId, event.target.value || undefined)}
      onPointerDown={(event) => event.stopPropagation()}
      onKeyDown={(event) => event.stopPropagation()}
      className="hud-input task-project"
    >
      <ProjectOptions projects={projects} />
    </select>
  );
}

function ProjectOptions({ projects }: { projects: Project[] }) {
  return (
    <>
      <option value="">No project</option>
      {projects.map((project) => (
        <option key={project.projectId} value={project.projectId}>
          {project.title}
        </option>
      ))}
    </>
  );
}

export function Origin({ of, names, repeats, unsent, pending }: { of: { linked?: string | null }; names: ExtensionNames; repeats?: string | null; unsent?: string; pending?: string }) {
  const from = origin(of, names);
  if (!from && !unsent && !pending) return null;
  return (
    <p className="m-0 mt-1 text-sm text-muted">
      {from}
      {repeats && `${from ? ". " : ""}Repeats: ${repeats}`}
      {unsent && `only here, not in ${unsent}`}
      {pending && `${from ? ". " : ""}not sent to ${pending} yet`}
    </p>
  );
}

/** The user's values a Sync replaced with the Connector's, until the user dismisses the note or changes the item again. */
export function ReplacedNote({ item, names, busy, onDismiss }: { item: Pick<Task, "replaced" | "linked">; names: ExtensionNames; busy: boolean; onDismiss: () => void }) {
  const note = replacedNote(item, names);
  if (!note) return null;
  return (
    <p role="status" className="m-0 mt-1 text-sm text-muted">
      {note}{" "}
      <button type="button" disabled={busy} onClick={onDismiss} className="hud-button">
        Dismiss
      </button>
    </p>
  );
}

/** What a Sync tells about a delete that was not carried out, until the user dismisses it or changes the item. */
export function NoticeNote({ item, names, busy, onDismiss }: { item: Pick<Task, "notice" | "linked">; names: ExtensionNames; busy: boolean; onDismiss: () => void }) {
  const note = noticeNote(item, names);
  if (!note) return null;
  return (
    <p role="status" className="m-0 mt-1 text-sm text-muted">
      {note}{" "}
      <button type="button" disabled={busy} onClick={onDismiss} className="hud-button">
        Dismiss
      </button>
    </p>
  );
}

/** A due date as the app writes days, "2 Jan", with the year only when it is another one. */
function dueText(due: string): string {
  const year = due.slice(0, 4) === today().slice(0, 4) ? undefined : "numeric";
  return new Date(`${due}T00:00`).toLocaleDateString("en-GB", { day: "numeric", month: "short", year });
}

/** The due day of a closed Task, as short as it can be. */
function DueMark({ task }: { task: Pick<Task, "done" | "due"> }) {
  const now = today();
  const late = overdue(task, now);
  const shown = task.due === now ? "Today" : dueText(task.due!);
  return (
    <span className={`task-line-due ${late ? "text-danger" : "text-muted"}`}>
      <span className="sr-only">Due </span>
      <time dateTime={task.due ?? undefined}>{shown}</time>
      {late && <span className="sr-only"> (overdue)</span>}
    </span>
  );
}

/** The due day of an open Task or a Subtask, marked when it has passed and the Task is not done. */
function DueDay({ task }: { task: Pick<Task, "done" | "due"> }) {
  const late = overdue(task, today());
  const shown = dueText(task.due!);
  return (
    <p className={`m-0 mt-1 text-sm ${late ? "text-danger" : "text-muted"}`}>
      Due <time dateTime={task.due ?? undefined}>{shown}</time>
      {late && " (overdue)"}
    </p>
  );
}

/** `base`: for an edit, the values the form was opened with. */
interface Draft {
  title: string;
  description: string;
  projectId?: string;
  due?: string;
  base?: TaskBase;
}

/** What the form submits: the values it holds, trimmed, and for an edit the values it was opened with. The backend keeps
 * the stored value of every field sent back unchanged from its base, so a Sync's change made while the form was open is
 * not written back. */
export function submittedDraft(held: { title: string; description: string; projectId: string; due: string }, initial?: { title: string; description: string; due?: string | null }): Draft {
  const base = initial && { title: initial.title, description: initial.description, due: initial.due ?? undefined };
  return { title: held.title.trim(), description: held.description.trim(), projectId: held.projectId || undefined, due: held.due || undefined, base };
}

/** With `projects`, it also asks for the Project of the new Task, none by default; with `dated`, for its due day, which
 * `dueLocked` names where the due day is changed: it shows but does not let the user change it (the Task repeats at its Connector). With `initial`, it edits those fields
 * in place. */
export function DraftForm({
  label,
  busy,
  projects,
  dated,
  dueLocked,
  initial,
  onSubmit,
  onClose,
}: {
  label: string;
  busy: boolean;
  projects?: Project[];
  dated?: boolean;
  dueLocked?: string;
  initial?: { title: string; description: string; due?: string | null };
  onSubmit: (draft: Draft) => Promise<boolean>;
  onClose: () => void;
}) {
  const [title, setTitle] = useState(initial?.title ?? "");
  const [description, setDescription] = useState(initial?.description ?? "");
  const [projectId, setProjectId] = useState("");
  const [due, setDue] = useState(initial?.due ?? "");

  async function submit(event: FormEvent) {
    event.preventDefault();
    if (!title.trim()) return;
    if ((await onSubmit(submittedDraft({ title, description, projectId, due }, initial))) && !initial) {
      setTitle("");
      setDescription("");
      setDue("");
    }
  }

  return (
    <form
      aria-label={label}
      onSubmit={(event) => void submit(event)}
      onKeyDown={(event) => event.key === "Escape" && onClose()}
      onPointerDown={keepFromRow}
      className={initial ? "flex min-w-0 flex-1 flex-col gap-2" : "record mb-3 flex flex-col gap-2"}
    >
      <input aria-label="Title" placeholder={`${label} title`} value={title} onChange={(event) => setTitle(event.target.value)} className="hud-input" autoComplete="off" autoFocus />
      <textarea aria-label="Description" placeholder="Description (optional)" value={description} onChange={(event) => setDescription(event.target.value)} rows={2} className="hud-input" />
      {dated && <input type="date" aria-label="Due date" value={due} disabled={!!dueLocked} onChange={(event) => setDue(event.target.value)} className="hud-input" />}
      {dated && dueLocked && <p className="m-0 text-sm text-muted">Change the due day in {dueLocked}.</p>}
      {projects && (
        <select aria-label="Project" value={projectId} onChange={(event) => setProjectId(event.target.value)} className="hud-input">
          <ProjectOptions projects={projects} />
        </select>
      )}
      <div className="flex gap-2">
        <button type="submit" disabled={busy || !title.trim()} className="hud-button">
          {initial ? "Save" : "Add"}
        </button>
        <button type="button" onClick={onClose} className="hud-button">
          {initial ? "Cancel" : "Done"}
        </button>
      </div>
    </form>
  );
}
