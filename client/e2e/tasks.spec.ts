import { expect, test, type Page } from "@playwright/test";

test.beforeEach(async ({ page }) => {
  await page.request.post("/__dev/backend/tasks-reset");
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto("/");
  await page.getByRole("button", { name: "Tasks" }).click();
  await page.getByRole("tab", { name: "All tasks" }).click();
});

async function addTask(page: Page, title: string) {
  await page.getByRole("button", { name: "New task" }).click();
  await page.getByRole("form", { name: "New task" }).getByLabel("Title").fill(title);
  await page.getByRole("form", { name: "New task" }).getByRole("button", { name: "Add" }).click();
  await expect(page.getByRole("listitem").filter({ hasText: title }).first()).toBeVisible();
}

/** A Task is one line until it is opened; its controls and Subtasks are in the open Task. */
async function openTask(page: Page, title: string) {
  const toggle = page.getByRole("button", { name: title, exact: true });
  if ((await toggle.getAttribute("aria-expanded")) === "false") await toggle.click();
  await expect(toggle).toHaveAttribute("aria-expanded", "true");
}

async function addSubtask(page: Page, task: string, title: string) {
  await openTask(page, task);
  const form = page.getByRole("form", { name: `New subtask of ${task}` });
  if (!(await form.isVisible())) await page.getByRole("button", { name: `Add subtask to ${task}` }).click();
  await form.getByLabel("Title").fill(title);
  await form.getByRole("button", { name: "Add" }).click();
  await expect(page.getByRole("list", { name: `Subtasks of ${task}` }).getByText(title)).toBeVisible();
}

test("the user adds Subtasks to a Task and sees them under it, not among the Tasks", async ({ page }) => {
  await addTask(page, "Paint the hall");
  await addSubtask(page, "Paint the hall", "Buy paint");
  await addSubtask(page, "Paint the hall", "Sand the walls");

  const subtasks = page.getByRole("list", { name: "Subtasks of Paint the hall" });
  await expect(subtasks.getByRole("listitem")).toHaveText([/Buy paint/, /Sand the walls/]);
  await expect(page.getByRole("list", { name: "All tasks by priority" }).getByRole("listitem")).toHaveCount(1 + 2);
  await expect(page.getByRole("heading", { name: "All tasks · 1" })).toBeVisible();
});

test("a Task is one line that says what it holds, and one Task is open at a time", async ({ page }) => {
  await addTask(page, "Paint the hall");
  await page.getByRole("form", { name: "New task" }).getByRole("button", { name: "Done" }).click();
  await addTask(page, "Water the plants");
  await page.getByRole("form", { name: "New task" }).getByRole("button", { name: "Done" }).click();
  const hall = page.getByRole("button", { name: "Paint the hall", exact: true });
  const plants = page.getByRole("button", { name: "Water the plants", exact: true });
  const row = page.getByRole("list", { name: "All tasks by priority" }).getByRole("listitem").first();
  await expect(page.getByRole("button", { name: /^(Add subtask|Edit|Delete)/ })).toHaveCount(0);
  expect((await row.boundingBox())!.height).toBeLessThanOrEqual(36);

  await addSubtask(page, "Paint the hall", "Buy paint");
  await page.getByRole("checkbox", { name: "Mark Buy paint done" }).click();
  await plants.click();
  await expect(plants).toHaveAttribute("aria-expanded", "true");
  await expect(hall).toHaveAttribute("aria-expanded", "false");
  await expect(row).toContainText("1 of 1 subtask done");
  await expect(page.getByRole("list", { name: "Subtasks of Paint the hall" })).toHaveCount(0);

  await plants.focus();
  await page.keyboard.press("Enter");
  await expect(plants).toHaveAttribute("aria-expanded", "false");
});

test("on a phone the actions of a Subtask are in one menu", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 800 });
  await addTask(page, "Paint the hall");
  await addSubtask(page, "Paint the hall", "Buy paint");
  await addSubtask(page, "Paint the hall", "Sand");
  await expect(page.getByRole("button", { name: "Move Sand up" })).toHaveCount(0);

  await page.getByRole("button", { name: "Actions for Sand" }).click();
  await page.getByRole("group", { name: "Actions for Sand" }).getByRole("button", { name: "Move up" }).click();
  await expect(page.getByRole("list", { name: "Subtasks of Paint the hall" }).getByRole("listitem")).toHaveText([/Sand/, /Buy paint/]);
});

test("a Subtask is completed, reopened, edited, moved and deleted", async ({ page }) => {
  await addTask(page, "Paint the hall");
  await addSubtask(page, "Paint the hall", "Buy paint");
  await addSubtask(page, "Paint the hall", "Sand");
  const subtasks = page.getByRole("list", { name: "Subtasks of Paint the hall" });

  await page.getByRole("checkbox", { name: "Mark Buy paint done" }).click();
  await expect(page.getByRole("checkbox", { name: "Mark Buy paint done" })).toBeChecked();
  await page.getByRole("checkbox", { name: "Mark Buy paint done" }).click();
  await expect(page.getByRole("checkbox", { name: "Mark Buy paint done" })).not.toBeChecked();

  await page.getByRole("button", { name: "Edit Buy paint" }).click();
  const edit = page.getByRole("form", { name: "Edit Buy paint" });
  await edit.getByLabel("Title").fill("Buy grey paint");
  await edit.getByLabel("Due date").fill("2026-12-01");
  await edit.getByRole("button", { name: "Save" }).click();
  await expect(subtasks.getByRole("listitem").first()).toContainText("Buy grey paint");
  await expect(subtasks.getByRole("listitem").first()).toContainText("Due");

  await page.getByRole("button", { name: "Move Buy grey paint down" }).click();
  await expect(subtasks.getByRole("listitem")).toHaveText([/Sand/, /Buy grey paint/]);
  await expect(page.getByRole("button", { name: "Move Sand up" })).toBeDisabled();

  await page.getByRole("button", { name: "Delete Sand" }).click();
  await page.getByRole("group", { name: "Confirm delete" }).getByRole("button", { name: "Delete" }).click();
  await expect(subtasks.getByRole("listitem")).toHaveCount(1);
});

test("completing a Task says it completed its open Subtasks, and deleting it names how many go with it", async ({ page }) => {
  await addTask(page, "Paint the hall");
  await addSubtask(page, "Paint the hall", "Buy paint");
  await addSubtask(page, "Paint the hall", "Sand");
  await page.getByRole("checkbox", { name: "Mark Buy paint done" }).click();

  await page.getByRole("checkbox", { name: "Mark Paint the hall done" }).click();
  await expect(page.getByRole("status").filter({ hasText: "Marked Paint the hall done, and its 1 open subtask with it." })).toBeVisible();
  await page.getByRole("button", { name: "Show done (1)" }).click();
  await expect(page.getByRole("checkbox", { name: "Mark Sand done" })).toBeChecked();
  await page.getByRole("button", { name: "Move Sand up" }).click();
  await expect(page.getByRole("status").filter({ hasText: "Marked Paint the hall done" })).toHaveCount(0);

  await page.getByRole("checkbox", { name: "Mark Paint the hall done" }).click();
  await expect(page.getByRole("checkbox", { name: "Mark Sand done" })).toBeChecked();

  await page.getByRole("button", { name: "Delete Paint the hall" }).click();
  await expect(page.getByRole("group", { name: "Confirm delete" })).toContainText("Delete Paint the hall? Its 2 subtasks are deleted with it.");
  await page.getByRole("group", { name: "Confirm delete" }).getByRole("button", { name: "Delete" }).click();
  await expect(page.getByRole("list", { name: "All tasks by priority" })).toHaveCount(0);
  await page.reload();
  await page.getByRole("button", { name: "Tasks" }).click();
  await page.getByRole("tab", { name: "All tasks" }).click();
  await expect(page.getByText("No tasks yet.")).toBeVisible();
});

test("a completed Task stays checked and crossed off for a moment, leaves the list, and Undo brings it back with the Subtasks completed with it", async ({ page }) => {
  await addTask(page, "Paint the hall");
  await addSubtask(page, "Paint the hall", "Buy paint");
  await addSubtask(page, "Paint the hall", "Sand");
  await page.getByRole("checkbox", { name: "Mark Buy paint done" }).click();
  const box = page.getByRole("checkbox", { name: "Mark Paint the hall done" });

  // Unticked while it is still in the list.
  await box.click();
  await expect(box).toBeChecked();
  await expect(page.locator(".task-toggle > s")).toHaveText("Paint the hall");
  await box.click();
  await expect(box).not.toBeChecked();
  await expect(page.getByRole("checkbox", { name: "Mark Sand done" })).not.toBeChecked();
  await page.waitForTimeout(2500);
  await expect(box).toBeVisible();

  // Undone after it has left.
  await box.click();
  await expect(box).toHaveCount(0);
  await expect(page.getByText("All done. Show done to see them again.")).toBeVisible();
  await page.getByRole("button", { name: "Undo" }).click();
  await expect(box).not.toBeChecked();
  await expect(page.getByRole("checkbox", { name: "Mark Sand done" })).not.toBeChecked();
  await expect(page.getByRole("checkbox", { name: "Mark Buy paint done" })).toBeChecked();
  await expect(page.getByRole("button", { name: "Undo" })).toHaveCount(0);
});

test("a completion the backend refuses leaves the Task in the list, not done, and says why", async ({ page }) => {
  await addTask(page, "Paint the hall");
  await page.route((url) => url.pathname.endsWith("/done"), (route) => route.fulfill({ status: 404, json: { code: "task-not-found", description: "" } }));
  const box = page.getByRole("checkbox", { name: "Mark Paint the hall done" });
  await box.click();
  await expect(page.getByRole("alert")).toBeVisible();
  await expect(box).not.toBeChecked();
  await expect(page.getByRole("button", { name: "Undo" })).toHaveCount(0);
});

async function addProject(page: Page, title: string) {
  await page.getByRole("button", { name: "New project" }).click();
  await page.getByRole("form", { name: "New project" }).getByLabel("Title").fill(title);
  await page.getByRole("form", { name: "New project" }).getByRole("button", { name: "Add" }).click();
  await expect(page.getByRole("button", { name: title, exact: true })).toBeVisible();
}

async function addPastDueTaskTo(page: Page, project: string, title: string) {
  await page.getByRole("button", { name: project, exact: true }).click();
  await page.getByRole("button", { name: "New task" }).click();
  const form = page.getByRole("form", { name: "New task" });
  await form.getByLabel("Title").fill(title);
  await form.getByLabel("Due date").fill("2020-01-01");
  await form.getByRole("button", { name: "Add" }).click();
  await expect(page.getByRole("listitem").filter({ hasText: title }).first()).toBeVisible();
  await page.getByRole("button", { name: "Projects", exact: true }).click();
}

test("the user archives a Project and its Tasks are hidden, not overdue, and seen on request until it is brought back", async ({ page }) => {
  await page.getByRole("tab", { name: "Projects", exact: true }).click();
  await addProject(page, "Old");
  await addPastDueTaskTo(page, "Old", "Report");
  await page.getByRole("tab", { name: "All tasks" }).click();
  await expect(page.getByRole("listitem").filter({ hasText: "Report" }).first()).toContainText("(overdue)");

  await page.getByRole("tab", { name: "Projects", exact: true }).click();
  await page.getByRole("button", { name: "Actions for Old" }).click();
  await page.getByRole("group", { name: "Actions for Old" }).getByRole("button", { name: "Archive" }).click();
  await expect(page.getByRole("button", { name: "Old", exact: true })).toHaveCount(0);
  await page.getByRole("tab", { name: "All tasks" }).click();
  await expect(page.getByText("No tasks yet.")).toBeVisible();
  await expect(page.getByText("(overdue)")).toHaveCount(0);

  await page.getByRole("tab", { name: "Projects", exact: true }).click();
  const show = page.getByRole("button", { name: "Show archived (1)" });
  await expect(show).toHaveAttribute("aria-pressed", "false");
  await show.click();
  await expect(show).toHaveAttribute("aria-pressed", "true");
  await page.getByRole("button", { name: "Old", exact: true }).click();
  const archived = page.getByRole("list", { name: "Archived tasks" });
  await expect(archived.getByRole("listitem")).toHaveText([/Report/]);
  await expect(page.getByText("(overdue)")).toHaveCount(0);
  await expect(page.getByRole("checkbox")).toHaveCount(0);
  await expect(page.getByRole("button", { name: "New task" })).toHaveCount(0);

  await page.getByRole("button", { name: "Bring back" }).click();
  await expect(page.getByRole("region", { name: "Backlog" })).toContainText("Report");
  await page.getByRole("button", { name: "Projects", exact: true }).click();
  await page.getByRole("tab", { name: "All tasks" }).click();
  await expect(page.getByRole("listitem").filter({ hasText: "Report" }).first()).toBeVisible();
});

test("deleting an archived Project leaves its Tasks in no Project, listed with the others again", async ({ page }) => {
  await page.getByRole("tab", { name: "Projects", exact: true }).click();
  await addProject(page, "Old");
  await addPastDueTaskTo(page, "Old", "Report");
  await page.getByRole("button", { name: "Actions for Old" }).click();
  await page.getByRole("group", { name: "Actions for Old" }).getByRole("button", { name: "Archive" }).click();
  await page.getByRole("button", { name: "Show archived (1)" }).click();

  await page.getByRole("button", { name: "Actions for Old" }).click();
  await page.getByRole("group", { name: "Actions for Old" }).getByRole("button", { name: "Delete" }).click();
  await expect(page.getByRole("group", { name: "Confirm delete" })).toContainText("Its 1 task stay, without a project.");
  await page.getByRole("group", { name: "Confirm delete" }).getByRole("button", { name: "Delete" }).click();
  await expect(page.getByRole("button", { name: "Old", exact: true })).toHaveCount(0);

  await page.getByRole("tab", { name: "All tasks" }).click();
  await openTask(page, "Report");
  await expect(page.getByLabel("Project of Report")).toHaveValue("");
});

test("the Projects and All tasks tabs move with the arrow keys, one tab stop for the pair", async ({ page }) => {
  const all = page.getByRole("tab", { name: "All tasks" });
  const projects = page.getByRole("tab", { name: "Projects", exact: true });
  await expect(all).toHaveAttribute("aria-selected", "true");
  await expect(projects).toHaveAttribute("tabindex", "-1");
  await all.focus();
  await page.keyboard.press("ArrowLeft");
  await expect(projects).toHaveAttribute("aria-selected", "true");
  await expect(projects).toBeFocused();
  await expect(page.getByRole("region", { name: "Projects" })).toBeVisible();
  await page.keyboard.press("End");
  await expect(all).toHaveAttribute("aria-selected", "true");
});
