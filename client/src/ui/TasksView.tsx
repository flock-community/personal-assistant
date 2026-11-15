import { useEffect, useState, type FormEvent, type ReactNode } from "react";
import type { Project, Task } from "../capture/port";
import type { Outcome } from "./EraseView";
import { failed, initialTasksState, listedProjects, listedTasks, select, stepTo, type TasksState } from "./tasks";

export interface TasksActions {
  onListProjects: () => Promise<Outcome<Project[]>>;
  onCreateProject: (title: string, description: string) => Promise<Outcome<Project>>;
  onMoveProject: (projectId: string, position: number) => Promise<Outcome<Project[]>>;
  onListTasks: (projectId: string) => Promise<Outcome<Task[]>>;
  onCreateTask: (projectId: string, title: string, description: string) => Promise<Outcome<Task>>;
  onMoveTask: (taskId: string, position: number) => Promise<Outcome<Task[]>>;
}

/** The user's Projects in priority order, and the Tasks of the selected one in theirs. */
export function TasksView({ onListProjects, onCreateProject, onMoveProject, onListTasks, onCreateTask, onMoveTask }: TasksActions) {
  const [state, setState] = useState<TasksState>(initialTasksState);
  const [busy, setBusy] = useState(false);

  async function readTasks(projectId: string) {
    const outcome = await onListTasks(projectId);
    setState((current) => (outcome.ok ? listedTasks(current, projectId, outcome.value) : failed(current, outcome.problem)));
  }

  async function readProjects() {
    const outcome = await onListProjects();
    if (!outcome.ok) {
      setState((current) => failed(current, outcome.problem));
      return;
    }
    const next = listedProjects(state, outcome.value);
    setState(next);
    if (next.selected) await readTasks(next.selected);
  }

  useEffect(() => {
    void readProjects();
  }, []);

  async function run<T>(work: () => Promise<Outcome<T>>, apply: (current: TasksState, value: T) => TasksState): Promise<boolean> {
    setBusy(true);
    const outcome = await work();
    setBusy(false);
    setState((current) => (outcome.ok ? apply(current, outcome.value) : failed(current, outcome.problem)));
    return outcome.ok;
  }

  function choose(projectId: string) {
    if (projectId === state.selected) return;
    setState((current) => select(current, projectId));
    void readTasks(projectId);
  }

  async function addProject(title: string, description: string) {
    const created = await run(() => onCreateProject(title, description), (current) => current);
    if (created) await readProjects();
    return created;
  }

  async function addTask(title: string, description: string) {
    const projectId = state.selected;
    if (!projectId) return false;
    return run(
      () => onCreateTask(projectId, title, description),
      (current, task) => (current.selected === projectId ? { ...current, tasks: [...(current.tasks ?? []), task] } : current),
    );
  }

  const selected = state.projects?.find((project) => project.projectId === state.selected);
  return (
    <article aria-label="Tasks" className="page hud-frame text-ink">
      <p aria-hidden="true" className="hud-label page-kicker">
        Tasks <span className="text-accent">//</span> projects by priority
      </p>
      {state.problem && (
        <p role="alert" className="m-0 mb-4 break-words text-danger">
          {state.problem}
        </p>
      )}
      <section aria-label="Projects" className="mb-6">
        <h2 className="hud-label m-0 mb-2 text-accent">Projects</h2>
        {state.projects !== undefined && state.projects.length === 0 && <p className="m-0 mb-2 text-muted">No projects yet.</p>}
        {state.projects !== undefined && state.projects.length > 0 && (
          <ol aria-label="Projects by priority" className="m-0 mb-3 list-none space-y-2 p-0">
            {state.projects.map((project, index, all) => (
              <Ranked
                key={project.projectId}
                title={project.title}
                description={project.description}
                up={stepTo(index, -1, all.length)}
                down={stepTo(index, 1, all.length)}
                busy={busy}
                onMove={(position) => void run(() => onMoveProject(project.projectId, position), (current, projects) => listedProjects(current, projects))}
              >
                <button
                  type="button"
                  aria-pressed={project.projectId === state.selected}
                  onClick={() => choose(project.projectId)}
                  className="min-w-0 flex-1 cursor-pointer break-words border-0 bg-transparent p-0 text-left text-ink aria-pressed:text-accent"
                >
                  {project.title}
                </button>
              </Ranked>
            ))}
          </ol>
        )}
        <DraftForm label="New project" busy={busy} onSubmit={addProject} />
      </section>
      {selected && (
        <section aria-label={`Tasks of ${selected.title}`}>
          <h2 className="hud-label m-0 mb-2 text-accent">Tasks of {selected.title}</h2>
          {state.tasks !== undefined && state.tasks.length === 0 && <p className="m-0 mb-2 text-muted">No tasks yet.</p>}
          {state.tasks !== undefined && state.tasks.length > 0 && (
            <ol aria-label="Tasks by priority" className="m-0 mb-3 list-none space-y-2 p-0">
              {state.tasks.map((task, index, all) => (
                <Ranked
                  key={task.taskId}
                  title={task.title}
                  description={task.description}
                  up={stepTo(index, -1, all.length)}
                  down={stepTo(index, 1, all.length)}
                  busy={busy}
                  onMove={(position) => void run(() => onMoveTask(task.taskId, position), (current, tasks) => listedTasks(current, task.projectId, tasks))}
                >
                  <span className="min-w-0 flex-1 break-words">{task.title}</span>
                </Ranked>
              ))}
            </ol>
          )}
          <DraftForm key={selected.projectId} label="New task" busy={busy} onSubmit={addTask} />
        </section>
      )}
    </article>
  );
}

function Ranked({
  title,
  description,
  up,
  down,
  busy,
  onMove,
  children,
}: {
  title: string;
  description: string;
  up?: number;
  down?: number;
  busy: boolean;
  onMove: (position: number) => void;
  children: ReactNode;
}) {
  return (
    <li className="record">
      <div className="flex flex-wrap items-start gap-2">
        {children}
        <button type="button" aria-label={`Move ${title} up`} disabled={busy || up === undefined} onClick={() => up !== undefined && onMove(up)} className="hud-button">
          ↑
        </button>
        <button type="button" aria-label={`Move ${title} down`} disabled={busy || down === undefined} onClick={() => down !== undefined && onMove(down)} className="hud-button">
          ↓
        </button>
      </div>
      {description && <p className="m-0 mt-1 text-sm break-words whitespace-pre-wrap text-muted">{description}</p>}
    </li>
  );
}

function DraftForm({ label, busy, onSubmit }: { label: string; busy: boolean; onSubmit: (title: string, description: string) => Promise<boolean> }) {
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
    <form aria-label={label} onSubmit={(event) => void submit(event)} className="flex flex-col gap-2">
      <input aria-label="Title" placeholder={label} value={title} onChange={(event) => setTitle(event.target.value)} className="hud-input" autoComplete="off" />
      <textarea aria-label="Description" placeholder="Description (optional)" value={description} onChange={(event) => setDescription(event.target.value)} rows={2} className="hud-input" />
      <div>
        <button type="submit" disabled={busy || !title.trim()} className="hud-button">
          Add
        </button>
      </div>
    </form>
  );
}
