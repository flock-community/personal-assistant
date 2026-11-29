import type { Problem, Project, Subtask, Task } from "../src/generated/model/index.ts";

/** Throwaway Projects, Tasks and Subtasks for the fake backend, enough for the e2e tests: kept in the order made, no
 * moving, no editing of Projects, and no 409 for a change in an archived Project (the client offers none). */
export interface TaskData {
  projects: Project[];
  tasks: Task[];
  subtasks: Subtask[];
  seq: number;
}

export type Answer = { status: number; body: unknown };

export function createTaskData(): TaskData {
  return { projects: [], tasks: [], subtasks: [], seq: 1 };
}

const notFound = (code: string): Answer => ({ status: 404, body: { code, description: undefined } satisfies Problem });
const blank: Answer = { status: 400, body: { code: "invalid-fields", description: "title" } satisfies Problem };

/** The answer to a Tasks, Projects or Subtasks route, or undefined for any other. */
export function answerTasks(data: TaskData, method: string, url: string, raw: string): Answer | undefined {
  const body = raw ? (JSON.parse(raw) as Record<string, unknown>) : {};
  const text = (key: string) => String(body[key] ?? "").trim();
  const due = typeof body.due === "string" ? body.due : undefined;
  const archived = (task: Task) => data.projects.some((project) => project.projectId === task.projectId && project.archived);
  if (method === "GET" && url === "/archived-tasks") return { status: 200, body: data.tasks.filter(archived) };
  const own = /^\/projects(?:\/([^/]+))?(?:\/(archived))?$/.exec(url);
  if (own) {
    const [, projectId, action] = own;
    if (method === "GET" && !projectId) return { status: 200, body: data.projects };
    if (method === "POST" && !projectId) {
      if (!text("title")) return blank;
      const project: Project = { projectId: `p${data.seq++}`, title: text("title"), description: text("description"), archived: false, linked: undefined };
      data.projects.push(project);
      return { status: 200, body: project };
    }
    const project = data.projects.find((each) => each.projectId === projectId);
    if (!project) return notFound("project-not-found");
    if (method === "PUT" && action === "archived") {
      project.archived = body.archived === true;
      return { status: 200, body: project };
    }
    if (method === "DELETE") {
      data.projects.splice(data.projects.indexOf(project), 1);
      data.tasks.filter((task) => task.projectId === projectId).forEach((task) => (task.projectId = undefined));
      return { status: 200, body: project };
    }
    return undefined;
  }
  const route = /^\/(tasks|subtasks)(?:\/([^/]+))?(?:\/(done|position|subtasks))?$/.exec(url);
  if (!route) return undefined;
  const [, kind, id, action] = route;
  if (method === "GET" && !id) return { status: 200, body: kind === "tasks" ? data.tasks.filter((task) => !archived(task)) : data.subtasks };
  if (kind === "tasks" && method === "POST" && !id) {
    if (!text("title")) return blank;
    const task: Task = { taskId: `t${data.seq++}`, projectId: typeof body.projectId === "string" ? body.projectId : undefined, title: text("title"), description: text("description"), done: false, due, linked: undefined, pending: data.projects.some((project) => project.projectId === body.projectId && !!project.linked), deleting: false, notice: undefined, repeats: undefined, replaced: undefined };
    data.tasks.push(task);
    return { status: 200, body: task };
  }
  if (kind === "tasks" && method === "POST" && action === "subtasks") {
    if (!data.tasks.some((task) => task.taskId === id)) return notFound("task-not-found");
    if (!text("title")) return blank;
    const parent = data.tasks.find((task) => task.taskId === id);
    const subtask: Subtask = { subtaskId: `s${data.seq++}`, taskId: id!, title: text("title"), description: text("description"), done: false, due, linked: undefined, pending: !!parent?.linked || !!parent?.pending, deleting: false, notice: undefined, repeats: undefined, replaced: undefined, below: [] };
    data.subtasks.push(subtask);
    return { status: 200, body: subtask };
  }
  if (kind === "tasks") {
    const task = data.tasks.find((each) => each.taskId === id);
    if (!task) return notFound("task-not-found");
    if (method === "DELETE") {
      data.tasks.splice(data.tasks.indexOf(task), 1);
      data.subtasks = data.subtasks.filter((subtask) => subtask.taskId !== id);
      // A Linked Task is hidden until Todoist answers: the answer says so.
      return { status: 200, body: task.linked ? { ...task, deleting: true, pending: true } : task };
    }
    if (method === "PUT" && action === "done") {
      task.done = body.done === true;
      if (task.done) data.subtasks.filter((subtask) => subtask.taskId === id).forEach((subtask) => (subtask.done = true));
      return { status: 200, body: task };
    }
    return undefined;
  }
  const subtask = data.subtasks.find((each) => each.subtaskId === id);
  if (!subtask) return notFound("subtask-not-found");
  if (method === "DELETE") {
    data.subtasks.splice(data.subtasks.indexOf(subtask), 1);
    return { status: 200, body: subtask.linked ? { ...subtask, deleting: true, pending: true } : subtask };
  }
  if (method === "PUT" && action === "done") {
    subtask.done = body.done === true;
    return { status: 200, body: subtask };
  }
  if (method === "PUT" && action === "position") {
    const own = data.subtasks.filter((each) => each.taskId === subtask.taskId);
    own.splice(own.indexOf(subtask), 1);
    own.splice(Number(body.position), 0, subtask);
    data.subtasks = [...data.subtasks.filter((each) => each.taskId !== subtask.taskId), ...own];
    return { status: 200, body: own };
  }
  if (method === "PUT" && !action) {
    if (!text("title")) return blank;
    Object.assign(subtask, { title: text("title"), description: text("description"), due });
    return { status: 200, body: subtask };
  }
  return undefined;
}

/** A create_project or create_task the user allowed in a Session, as the model asked for it. Other writes are not faked. */
export function applyTaskWrite(data: TaskData, tool: string, raw: string): void {
  const args = JSON.parse(raw) as Record<string, unknown>;
  const text = (key: string) => (typeof args[key] === "string" ? args[key].trim() : "");
  if (tool === "create_project") answerTasks(data, "POST", "/projects", JSON.stringify({ title: text("title"), description: "" }));
  if (tool === "create_task") {
    const project = data.projects.find((each) => each.title.toLowerCase() === text("project").toLowerCase());
    answerTasks(data, "POST", "/tasks", JSON.stringify({ title: text("title"), description: "", projectId: project?.projectId, due: text("due") || undefined }));
  }
}
