import type { Problem, Subtask, Task } from "../src/generated/model/index.ts";

/** Throwaway Tasks and Subtasks for the fake backend, enough for the e2e tests: no Projects, a Task kept in the order made. */
export interface TaskData {
  tasks: Task[];
  subtasks: Subtask[];
  seq: number;
}

export type Answer = { status: number; body: unknown };

export function createTaskData(): TaskData {
  return { tasks: [], subtasks: [], seq: 1 };
}

const notFound = (code: string): Answer => ({ status: 404, body: { code, description: undefined } satisfies Problem });
const blank: Answer = { status: 400, body: { code: "invalid-fields", description: "title" } satisfies Problem };

/** The answer to a Tasks, Projects or Subtasks route, or undefined for any other. */
export function answerTasks(data: TaskData, method: string, url: string, raw: string): Answer | undefined {
  const body = raw ? (JSON.parse(raw) as Record<string, unknown>) : {};
  const text = (key: string) => String(body[key] ?? "").trim();
  const due = typeof body.due === "string" ? body.due : undefined;
  const route = /^\/(tasks|subtasks)(?:\/([^/]+))?(?:\/(done|position|subtasks))?$/.exec(url);
  if (method === "GET" && url === "/projects") return { status: 200, body: [] };
  if (!route) return undefined;
  const [, kind, id, action] = route;
  if (method === "GET" && !id) return { status: 200, body: kind === "tasks" ? data.tasks : data.subtasks };
  if (kind === "tasks" && method === "POST" && !id) {
    if (!text("title")) return blank;
    const task: Task = { taskId: `t${data.seq++}`, projectId: undefined, title: text("title"), description: text("description"), done: false, due };
    data.tasks.push(task);
    return { status: 200, body: task };
  }
  if (kind === "tasks" && method === "POST" && action === "subtasks") {
    if (!data.tasks.some((task) => task.taskId === id)) return notFound("task-not-found");
    if (!text("title")) return blank;
    const subtask: Subtask = { subtaskId: `s${data.seq++}`, taskId: id!, title: text("title"), description: text("description"), done: false, due };
    data.subtasks.push(subtask);
    return { status: 200, body: subtask };
  }
  if (kind === "tasks") {
    const task = data.tasks.find((each) => each.taskId === id);
    if (!task) return notFound("task-not-found");
    if (method === "DELETE") {
      data.tasks.splice(data.tasks.indexOf(task), 1);
      data.subtasks = data.subtasks.filter((subtask) => subtask.taskId !== id);
      return { status: 200, body: task };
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
    return { status: 200, body: subtask };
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
