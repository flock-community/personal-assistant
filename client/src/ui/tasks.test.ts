import { describe, expect, it } from "vitest";
import type { Project, Subtask, Task } from "../capture/port";
import { close, failed, globalMove, origin, overdue, today, visible, replaced, unassigned, initialTasksState, listedArchivedTasks, listedProjects, listedSubtasks, listedTasks, shownProjects, moveTo, open, showTab, taskProblem, tasksOf, changeable, completedNotice, completedWith, answerIsStale, mayRefetch, notSent, deleteTaskQuestion, replacedSubtask, subtasksOf, withSubtasksOf } from "./tasks";

const work: Project = { projectId: "p1", title: "Work", description: "", archived: false };
const home: Project = { projectId: "p2", title: "Home", description: "Weekends", archived: false };
const task = (taskId: string, projectId?: string): Task => ({ taskId, projectId, title: taskId, description: "", done: false });

describe("the Projects list", () => {
  it("opens no Project by itself, also not after a reorder", () => {
    const listed = listedProjects(initialTasksState, [work, home]);
    expect(listed.opened).toBeUndefined();
    expect(listedProjects(listed, [home, work]).opened).toBeUndefined();
  });

  it("keeps the opened Project while it is listed, and closes it when it is gone", () => {
    const onHome = open(listedProjects(initialTasksState, [work, home]), "p2");
    expect(listedProjects(onHome, [home, work]).opened).toBe("p2");
    expect(listedProjects(onHome, [work]).opened).toBeUndefined();
  });

  it("opens a Project on the Projects tab and goes back to the list", () => {
    const onWork = open(showTab(initialTasksState, "all"), "p1");
    expect(onWork.tab).toBe("projects");
    expect(close(onWork).opened).toBeUndefined();
  });

  it("clears the last problem when the list is read again", () => {
    expect(listedProjects(failed(initialTasksState, "x"), [work]).problem).toBeUndefined();
    expect(listedTasks(failed(initialTasksState, "x"), []).problem).toBeUndefined();
  });
});

describe("moving to a position", () => {
  it("moves the item and shifts the others to close the gap", () => {
    expect(moveTo(["a", "b", "c", "d"], 3, 0)).toEqual(["d", "a", "b", "c"]);
    expect(moveTo(["a", "b", "c", "d"], 0, 2)).toEqual(["b", "c", "a", "d"]);
    expect(moveTo(["a", "b", "c"], 1, 2)).toEqual(["a", "c", "b"]);
  });

  it("leaves the list as it is for a move in place or out of range", () => {
    const items = ["a", "b"];
    expect(moveTo(items, 1, 1)).toBe(items);
    expect(moveTo(items, 0, 2)).toBe(items);
    expect(moveTo(items, -1, 0)).toBe(items);
  });

  it("puts the Problem codes in words", () => {
    expect(taskProblem("invalid-fields", "title")).toBe("Give it a title.");
    expect(taskProblem("project-not-found")).toContain("no longer there");
    expect(taskProblem("project-archived")).toContain("Bring it back");
    expect(taskProblem("other", "described")).toBe("described");
  });
});

describe("a move in a Project's backlog", () => {
  const [a1, b1, a2, b2, a3] = [task("a1", "p1"), task("b1", "p2"), task("a2", "p1"), task("b2", "p2"), task("a3", "p1")];
  const ranked = [b1, a1, b2, a2, a3];

  function moved(tasks: Task[], projectId: string, from: number, to: number): string[] {
    const move = globalMove(tasks, tasksOf(tasks, projectId), from, to);
    if (!move) throw new Error("no move");
    return moveTo(tasks, move.from, move.to).map((t) => t.taskId);
  }

  it("goes to the top of the Project, just above its first Task, not to the top of the global rank", () => {
    expect(moved(ranked, "p1", 2, 0)).toEqual(["b1", "a3", "a1", "b2", "a2"]);
  });

  it("goes to the bottom of the Project, just below its last Task", () => {
    expect(moved([a1, b1, a2, b2, a3], "p1", 0, 2)).toEqual(["b1", "a2", "b2", "a3", "a1"]);
  });

  it("lands next to the Task it is dropped on, after it moving down and before it moving up", () => {
    expect(moved(ranked, "p1", 0, 1)).toEqual(["b1", "b2", "a2", "a1", "a3"]);
    expect(moved(ranked, "p1", 2, 1)).toEqual(["b1", "a1", "b2", "a3", "a2"]);
  });

  it("orders the backlog as the same move in the backlog alone would", () => {
    const own = tasksOf(ranked, "p1");
    for (let from = 0; from < own.length; from++) {
      for (let to = 0; to < own.length; to++) {
        if (from === to) continue;
        const move = globalMove(ranked, tasksOf(ranked, "p1"), from, to)!;
        expect(tasksOf(moveTo(ranked, move.from, move.to), "p1")).toEqual(moveTo(own, from, to));
        expect(tasksOf(moveTo(ranked, move.from, move.to), "p2")).toEqual([b1, b2]);
      }
    }
  });

  it("is no move in place or out of range", () => {
    expect(globalMove(ranked, tasksOf(ranked, "p1"), 1, 1)).toBeUndefined();
    expect(globalMove(ranked, tasksOf(ranked, "p1"), 0, 3)).toBeUndefined();
  });
});

describe("done Tasks", () => {
  const [a, b, c] = [task("a"), { ...task("b"), done: true }, task("c")];

  it("are hidden until asked for, the others keeping their order", () => {
    expect(visible([a, b, c], false)).toEqual([a, c]);
    expect(visible([a, b, c], true)).toEqual([a, b, c]);
  });

  it("keep their place when a Task is moved past them in a list that hides them", () => {
    const ranked = [a, b, c];
    const move = globalMove(ranked, visible(ranked, false), 1, 0)!;
    expect(moveTo(ranked, move.from, move.to).map((t) => t.taskId)).toEqual(["c", "a", "b"]);
  });
});

describe("a due day", () => {
  it("is today in local time as YYYY-MM-DD", () => {
    expect(today(new Date(2026, 0, 5, 23, 30))).toBe("2026-01-05");
  });

  it("is overdue once passed, not on the day itself, and never for a done Task", () => {
    const due = { ...task("rent"), due: "2026-11-20" };
    expect(overdue(due, "2026-11-21")).toBe(true);
    expect(overdue(due, "2026-11-20")).toBe(false);
    expect(overdue({ ...due, done: true }, "2026-12-01")).toBe(false);
    expect(overdue(task("loose"), "2026-12-01")).toBe(false);
  });

  it("malformed is put in words", () => {
    expect(taskProblem("invalid-fields", "due")).toBe("Give the due date as a day.");
  });
});

describe("putting a Task in a Project", () => {
  const [a, loose, b] = [task("a", "p1"), task("loose"), task("b", "p2")];

  it("keeps its place in the global rank", () => {
    expect(replaced([a, loose, b], { ...loose, projectId: "p1" }).map((t) => [t.taskId, t.projectId])).toEqual([
      ["a", "p1"],
      ["loose", "p1"],
      ["b", "p2"],
    ]);
  });

  it("adds it to the new Project's backlog and takes it out of the old one's", () => {
    const moved = replaced([a, loose, b], { ...b, projectId: "p1" });
    expect(tasksOf(moved, "p1").map((t) => t.taskId)).toEqual(["a", "b"]);
    expect(tasksOf(moved, "p2")).toEqual([]);
    expect(tasksOf(replaced(moved, { ...a, projectId: null }), "p1").map((t) => t.taskId)).toEqual(["b"]);
  });

  it("leaves the list as it is for an unknown Task", () => {
    expect(replaced([a, b], task("other", "p1"))).toEqual([a, b]);
  });
});

describe("deleting a Project", () => {
  it("leaves its Tasks in no Project at their places in the rank, and the others as they are", () => {
    const tasks = [task("a", "p1"), task("b", "p2"), task("c", "p1"), task("d")];
    expect(unassigned(tasks, "p1")).toEqual([task("a"), task("b", "p2"), task("c"), task("d")]);
  });
});

describe("Subtasks", () => {
  const sub = (subtaskId: string, taskId: string, done = false): Subtask => ({ subtaskId, taskId, title: subtaskId, description: "", done });
  const all = [sub("a", "t1"), sub("b", "t1", true), sub("c", "t2")];

  it("lists those of one Task in their order and keeps them out of the Tasks", () => {
    expect(subtasksOf(all, "t1").map((s) => s.subtaskId)).toEqual(["a", "b"]);
    expect(listedSubtasks(initialTasksState, all).tasks).toBeUndefined();
    expect(visible([task("t1")], false)).toHaveLength(1);
  });

  it("replaces one Subtask, and the Subtasks of one Task after a move, leaving the others", () => {
    expect(replacedSubtask(all, { ...sub("a", "t1"), title: "x" }).map((s) => s.title)).toEqual(["x", "b", "c"]);
    const moved = withSubtasksOf(all, "t1", [sub("b", "t1", true), sub("a", "t1")]);
    expect(subtasksOf(moved, "t1").map((s) => s.subtaskId)).toEqual(["b", "a"]);
    expect(subtasksOf(moved, "t2")).toEqual([sub("c", "t2")]);
  });

  it("completes the Subtasks of a completed Task only", () => {
    const completed = completedWith(all, "t1");
    expect(completed.map((s) => s.done)).toEqual([true, true, false]);
  });

  it("says how many open Subtasks a completed Task took with it, and how many a deleted Task loses", () => {
    expect(completedNotice(task("t1"), 0)).toBe("");
    expect(completedNotice(task("t1"), 1)).toBe("Marked t1 done, and its 1 open subtask with it.");
    expect(completedNotice(task("t1"), 2)).toBe("Marked t1 done, and its 2 open subtasks with it.");
    expect(deleteTaskQuestion(task("t1"), 0)).toBe("Delete t1?");
    expect(deleteTaskQuestion(task("t1"), 1)).toBe("Delete t1? Its 1 subtask is deleted with it.");
    expect(deleteTaskQuestion(task("t1"), 3)).toBe("Delete t1? Its 3 subtasks are deleted with it.");
  });

  it("words a Subtask that is gone", () => {
    expect(taskProblem("subtask-not-found")).toBe("That subtask is no longer there.");
  });
});

describe("archived Projects", () => {
  const old: Project = { ...home, archived: true };

  it("hides archived Projects until asked for, in their place in the order", () => {
    expect(shownProjects([work, old], false)).toEqual([work]);
    expect(shownProjects([work, old], true)).toEqual([work, old]);
  });

  it("keeps the Tasks of archived Projects apart from the Tasks of all", () => {
    const listed = listedArchivedTasks(listedTasks(initialTasksState, [task("a")]), [task("b", "p2")]);
    expect(listed.tasks).toEqual([task("a")]);
    expect(listed.archivedTasks).toEqual([task("b", "p2")]);
  });

  it("moves a Project shown next to the one now at the target, past the archived ones hidden between", () => {
    const projects = [work, old, { ...home, projectId: "p3" }];
    const shown = shownProjects(projects, false);
    expect(globalMove(projects, shown, 0, 1)).toEqual({ from: 0, to: 2 });
    expect(globalMove(projects, shown, 1, 0)).toEqual({ from: 2, to: 0 });
  });
});

describe("a linked item", () => {
  it("a linked Task and a linked Project are labelled with the Connector they come from", () => {
    expect(origin({ linked: "todoist" })).toBe("from Todoist");
    expect(origin({})).toBeUndefined();
    expect(origin({ linked: null })).toBeUndefined();
  });
});

describe("what is linked", () => {
  const linkedProject: Project = { ...work, projectId: "p3", linked: "todoist" };

  it("a Linked Task, a linked Subtask and a linked Project are not changeable", () => {
    const linkedTask: Task = { ...task("t1", "p3"), linked: "todoist" };
    const linkedSubtask: Subtask = { subtaskId: "s1", taskId: "t1", title: "Oat", description: "", done: false, linked: "todoist" };

    expect([linkedTask, linkedSubtask, linkedProject].map(changeable)).toEqual([false, false, false]);
    expect([task("t2"), { ...task("t3"), linked: null }, work].map(changeable)).toEqual([true, true, true]);
  });

  it("a Task that is not linked in a linked Project is not yet sent", () => {
    expect(notSent(task("t1", "p3"), [work, linkedProject])).toBe(true);
    expect(notSent({ ...task("t1", "p3"), linked: "todoist" }, [work, linkedProject])).toBe(false);
    expect(notSent(task("t2", "p1"), [work, linkedProject])).toBe(false);
    expect(notSent(task("t3"), [work, linkedProject])).toBe(false);
  });

  it("the lists are read again only while nothing is in progress", () => {
    const idle = { visible: true, busy: false, editing: false, confirming: false, drafting: false, dragging: false };

    expect(mayRefetch(idle)).toBe(true);
    for (const flag of ["busy", "editing", "confirming", "drafting", "dragging"] as const) {
      expect(mayRefetch({ ...idle, [flag]: true }), flag).toBe(false);
    }
    expect(mayRefetch({ ...idle, visible: false })).toBe(false);
  });

  it("drops the answer of a background read sent before the user's last change", () => {
    expect(answerIsStale(3, 3)).toBe(false);
    expect(answerIsStale(3, 4)).toBe(true);
  });

  it("says in words that a Linked item cannot be changed here", () => {
    for (const code of ["linked-task", "linked-subtask", "linked-project"]) {
      expect(taskProblem(code)).toBe("That comes from Todoist and cannot be changed here yet.");
    }
  });
});
