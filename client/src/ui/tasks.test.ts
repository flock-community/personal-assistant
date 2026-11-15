import { describe, expect, it } from "vitest";
import type { Project, Task } from "../capture/port";
import { failed, initialTasksState, listedProjects, listedTasks, select, stepTo, taskProblem } from "./tasks";

const work: Project = { projectId: "p1", title: "Work", description: "" };
const home: Project = { projectId: "p2", title: "Home", description: "Weekends" };
const report: Task = { taskId: "t1", projectId: "p1", title: "Report", description: "" };

describe("the Projects list", () => {
  it("selects the first Project, and keeps the selection while it is listed", () => {
    const first = listedProjects(initialTasksState, [work, home]);
    expect(first.selected).toBe("p1");
    const onHome = listedTasks(select(first, "p2"), "p2", []);
    expect(listedProjects(onHome, [home, work])).toEqual({ projects: [home, work], selected: "p2", tasks: [], problem: undefined });
    expect(listedProjects(onHome, [work]).selected).toBe("p1");
    expect(listedProjects(onHome, [work]).tasks).toBeUndefined();
    expect(listedProjects(initialTasksState, []).selected).toBeUndefined();
  });

  it("drops Tasks read for a Project the user moved away from", () => {
    const onHome = select(listedProjects(initialTasksState, [work, home]), "p2");
    expect(onHome.tasks).toBeUndefined();
    expect(listedTasks(onHome, "p1", [report]).tasks).toBeUndefined();
    expect(listedTasks(onHome, "p2", []).tasks).toEqual([]);
  });

  it("clears the last problem when the list is read again", () => {
    expect(listedProjects(failed(initialTasksState, "x"), [work]).problem).toBeUndefined();
  });
});

describe("moving up and down", () => {
  it("steps one place and not past either end", () => {
    expect(stepTo(1, -1, 3)).toBe(0);
    expect(stepTo(1, 1, 3)).toBe(2);
    expect(stepTo(0, -1, 3)).toBeUndefined();
    expect(stepTo(2, 1, 3)).toBeUndefined();
  });

  it("puts the Problem codes in words", () => {
    expect(taskProblem("invalid-fields", "title")).toBe("Give it a title.");
    expect(taskProblem("project-not-found")).toContain("no longer there");
    expect(taskProblem("other", "described")).toBe("described");
  });
});
