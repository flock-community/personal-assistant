import { describe, expect, it } from "vitest";
import type { Project, Task } from "../capture/port";
import { close, failed, initialTasksState, listedProjects, listedTasks, moveTo, open, taskProblem } from "./tasks";

const work: Project = { projectId: "p1", title: "Work", description: "" };
const home: Project = { projectId: "p2", title: "Home", description: "Weekends" };
const report: Task = { taskId: "t1", projectId: "p1", title: "Report", description: "" };

describe("the Projects list", () => {
  it("opens no Project by itself, also not after a reorder", () => {
    const listed = listedProjects(initialTasksState, [work, home]);
    expect(listed.opened).toBeUndefined();
    expect(listedProjects(listed, [home, work]).opened).toBeUndefined();
  });

  it("keeps the opened Project while it is listed, and closes it when it is gone", () => {
    const onHome = listedTasks(open(listedProjects(initialTasksState, [work, home]), "p2"), "p2", []);
    expect(listedProjects(onHome, [home, work])).toEqual({ projects: [home, work], opened: "p2", tasks: [], problem: undefined });
    expect(listedProjects(onHome, [work])).toEqual({ projects: [work], opened: undefined, tasks: undefined, problem: undefined });
  });

  it("goes back to the list without the Tasks", () => {
    const onWork = listedTasks(open(initialTasksState, "p1"), "p1", [report]);
    expect(close(onWork)).toEqual({ opened: undefined, tasks: undefined, problem: undefined });
  });

  it("drops Tasks read for a Project the user left", () => {
    const onHome = open(listedProjects(initialTasksState, [work, home]), "p2");
    expect(listedTasks(onHome, "p1", [report]).tasks).toBeUndefined();
    expect(listedTasks(close(onHome), "p2", []).tasks).toBeUndefined();
    expect(listedTasks(onHome, "p2", []).tasks).toEqual([]);
  });

  it("clears the last problem when the list is read again", () => {
    expect(listedProjects(failed(initialTasksState, "x"), [work]).problem).toBeUndefined();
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
    expect(taskProblem("other", "described")).toBe("described");
  });
});
