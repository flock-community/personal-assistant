import { useEffect, useState, type FormEvent, type ReactNode } from "react";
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
import type { Project, Task } from "../capture/port";
import type { Outcome } from "./EraseView";
import { Icon } from "./Icon";
import { close, failed, initialTasksState, listedProjects, listedTasks, moveTo, open, type TasksState } from "./tasks";

export interface TasksActions {
  onListProjects: () => Promise<Outcome<Project[]>>;
  onCreateProject: (title: string, description: string) => Promise<Outcome<Project>>;
  onMoveProject: (projectId: string, position: number) => Promise<Outcome<Project[]>>;
  onListTasks: (projectId: string) => Promise<Outcome<Task[]>>;
  onCreateTask: (projectId: string, title: string, description: string) => Promise<Outcome<Task>>;
  onMoveTask: (taskId: string, position: number) => Promise<Outcome<Task[]>>;
}

/** The user's Projects in priority order; an opened Project shows its backlog, its Tasks in theirs. */
export function TasksView({ onListProjects, onCreateProject, onMoveProject, onListTasks, onCreateTask, onMoveTask }: TasksActions) {
  const [state, setState] = useState<TasksState>(initialTasksState);
  const [busy, setBusy] = useState(false);
  const [drafting, setDrafting] = useState(false);

  async function readProjects() {
    const outcome = await onListProjects();
    setState((current) => (outcome.ok ? listedProjects(current, outcome.value) : failed(current, outcome.problem)));
  }

  useEffect(() => {
    void readProjects();
  }, []);

  async function openProject(projectId: string) {
    setDrafting(false);
    setState((current) => open(current, projectId));
    const outcome = await onListTasks(projectId);
    setState((current) => (outcome.ok ? listedTasks(current, projectId, outcome.value) : failed(current, outcome.problem)));
  }

  function backToProjects() {
    setDrafting(false);
    setState(close);
  }

  async function addProject(title: string, description: string) {
    setBusy(true);
    const outcome = await onCreateProject(title, description);
    setBusy(false);
    if (!outcome.ok) {
      setState((current) => failed(current, outcome.problem));
      return false;
    }
    await readProjects();
    return true;
  }

  async function addTask(projectId: string, title: string, description: string) {
    setBusy(true);
    const outcome = await onCreateTask(projectId, title, description);
    setBusy(false);
    setState((current) =>
      !outcome.ok ? failed(current, outcome.problem) : current.opened === projectId ? { ...current, tasks: [...(current.tasks ?? []), outcome.value] } : current,
    );
    return outcome.ok;
  }

  async function moveProject(projects: Project[], projectId: string, from: number, to: number) {
    setBusy(true);
    setState((current) => ({ ...current, projects: moveTo(projects, from, to) }));
    const outcome = await onMoveProject(projectId, to);
    setBusy(false);
    setState((current) => (outcome.ok ? listedProjects(current, outcome.value) : failed({ ...current, projects }, outcome.problem)));
  }

  async function moveTask(projectId: string, tasks: Task[], taskId: string, from: number, to: number) {
    setBusy(true);
    setState((current) => listedTasks(current, projectId, moveTo(tasks, from, to)));
    const outcome = await onMoveTask(taskId, to);
    setBusy(false);
    setState((current) => (outcome.ok ? listedTasks(current, projectId, outcome.value) : failed(listedTasks(current, projectId, tasks), outcome.problem)));
  }

  const opened = state.projects?.find((project) => project.projectId === state.opened);
  const problem = state.problem && (
    <p role="alert" className="m-0 mb-4 break-words text-danger">
      {state.problem}
    </p>
  );

  if (opened) {
    const tasks = state.tasks;
    return (
      <article aria-label={`Project ${opened.title}`} className="page hud-frame text-ink">
        <p className="m-0 mb-4">
          <button type="button" onClick={backToProjects} className="hud-button">
            <Icon name="chevron" className="h-4 w-4 rotate-90" />
            Projects
          </button>
        </p>
        <h2 className="page-heading break-words">{opened.title}</h2>
        {opened.description && <p className="m-0 mb-5 break-words whitespace-pre-wrap text-muted">{opened.description}</p>}
        {problem}
        <section aria-label="Backlog">
          <ListHeader label="Backlog" count={tasks?.length} noun="task" drafting={drafting} onDraft={() => setDrafting(true)} />
          {drafting && (
            <DraftForm label="New task" busy={busy} onSubmit={(title, description) => addTask(opened.projectId, title, description)} onClose={() => setDrafting(false)} />
          )}
          {tasks !== undefined && tasks.length === 0 && !drafting && <p className="m-0 text-muted">No tasks yet.</p>}
          {tasks !== undefined && tasks.length > 0 && (
            <RankedList
              label="Tasks by priority"
              items={tasks}
              idOf={(task) => task.taskId}
              titleOf={(task) => task.title}
              disabled={busy}
              onMove={(taskId, from, to) => void moveTask(opened.projectId, tasks, taskId, from, to)}
              render={(task) => <Entry title={task.title} description={task.description} />}
            />
          )}
        </section>
      </article>
    );
  }

  const projects = state.projects;
  return (
    <article aria-label="Projects" className="page hud-frame text-ink">
      <p aria-hidden="true" className="hud-label page-kicker">
        Tasks <span className="text-accent">//</span> projects by priority
      </p>
      {problem}
      <ListHeader label="Projects" count={projects?.length} noun="project" drafting={drafting} onDraft={() => setDrafting(true)} />
      {drafting && <DraftForm label="New project" busy={busy} onSubmit={addProject} onClose={() => setDrafting(false)} />}
      {projects !== undefined && projects.length === 0 && !drafting && <p className="m-0 text-muted">No projects yet.</p>}
      {projects !== undefined && projects.length > 0 && (
        <RankedList
          label="Projects by priority"
          items={projects}
          idOf={(project) => project.projectId}
          titleOf={(project) => project.title}
          disabled={busy}
          onMove={(projectId, from, to) => void moveProject(projects, projectId, from, to)}
          render={(project) => (
            <Entry
              title={
                <button type="button" onClick={() => void openProject(project.projectId)} className="task-open">
                  {project.title}
                </button>
              }
              description={project.description}
            />
          )}
        />
      )}
    </article>
  );
}

function ListHeader({ label, count, noun, drafting, onDraft }: { label: string; count?: number; noun: string; drafting: boolean; onDraft: () => void }) {
  return (
    <div className="mb-3 flex items-center gap-3">
      <h2 className="hud-label m-0 text-accent">{label}</h2>
      {count !== undefined && (
        <span className="hud-label">
          {count} {count === 1 ? noun : `${noun}s`}
        </span>
      )}
      <button type="button" onClick={onDraft} disabled={drafting} className="hud-button ml-auto">
        <Icon name="plus" />
        New {noun}
      </button>
    </div>
  );
}

function Entry({ title, description }: { title: ReactNode; description: string }) {
  return (
    <div className="min-w-0 flex-1">
      <div className="break-words">{title}</div>
      {description && <p className="m-0 mt-1 text-sm break-words whitespace-pre-wrap text-muted">{description}</p>}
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
  render,
}: {
  label: string;
  items: T[];
  idOf: (item: T) => string;
  titleOf: (item: T) => string;
  disabled: boolean;
  onMove: (id: string, from: number, to: number) => void;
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
      onDragStart={({ active }) => setActive(active.id)}
      onDragEnd={drop}
      onDragCancel={() => setActive(undefined)}
    >
      <SortableContext items={ids} strategy={verticalListSortingStrategy} disabled={disabled}>
        <ol aria-label={label} className="m-0 list-none space-y-2 p-0">
          {items.map((item) => (
            <RankedRow key={idOf(item)} id={idOf(item)} title={titleOf(item)}>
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

function RankedRow({ id, title, children }: { id: string; title: string; children: ReactNode }) {
  const { attributes, listeners, setNodeRef, setActivatorNodeRef, transform, transition, isDragging } = useSortable({ id });
  return (
    <li
      ref={setNodeRef}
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

function DraftForm({ label, busy, onSubmit, onClose }: { label: string; busy: boolean; onSubmit: (title: string, description: string) => Promise<boolean>; onClose: () => void }) {
  const [title, setTitle] = useState("");
  const [description, setDescription] = useState("");

  async function submit(event: FormEvent) {
    event.preventDefault();
    if (!title.trim()) return;
    if (await onSubmit(title.trim(), description.trim())) {
      setTitle("");
      setDescription("");
    }
  }

  return (
    <form
      aria-label={label}
      onSubmit={(event) => void submit(event)}
      onKeyDown={(event) => event.key === "Escape" && onClose()}
      className="record mb-3 flex flex-col gap-2"
    >
      <input aria-label="Title" placeholder={`${label} title`} value={title} onChange={(event) => setTitle(event.target.value)} className="hud-input" autoComplete="off" autoFocus />
      <textarea aria-label="Description" placeholder="Description (optional)" value={description} onChange={(event) => setDescription(event.target.value)} rows={2} className="hud-input" />
      <div className="flex gap-2">
        <button type="submit" disabled={busy || !title.trim()} className="hud-button">
          Add
        </button>
        <button type="button" onClick={onClose} className="hud-button">
          Done
        </button>
      </div>
    </form>
  );
}
