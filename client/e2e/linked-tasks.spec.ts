import { expect, test, type Page } from "@playwright/test";

const shopping = { projectId: "p1", title: "Shopping", description: "", archived: false, linked: "todoist" };
const home = { projectId: "p2", title: "Home", description: "", archived: false, linked: null };
const water = { taskId: "t1", projectId: "p1", title: "Water the plants", description: "", done: false, due: null, linked: "todoist", repeats: "every day" };
const mine = { taskId: "t2", projectId: "p2", title: "Paint the hall", description: "", done: false, due: null, linked: null, repeats: null };
const eggs = { taskId: "t3", projectId: "p1", title: "Eggs", description: "", done: false, due: null, linked: null, repeats: null };
const can = { subtaskId: "s1", taskId: "t1", title: "Fill the can", description: "", done: false, due: null, linked: "todoist", repeats: null };

/** Answers the reads of the lists; `tasks` is called for each read of /tasks. */
async function listing(page: Page, tasks: () => unknown[]) {
  await page.route((url) => ["/projects", "/tasks", "/subtasks", "/archived-tasks"].includes(url.pathname), async (route) => {
    if (route.request().method() !== "GET") return route.continue();
    const path = new URL(route.request().url()).pathname;
    const body = path === "/projects" ? [shopping, home] : path === "/tasks" ? tasks() : path === "/subtasks" ? [can] : [];
    await route.fulfill({ json: body });
  });
}

async function openAllTasks(page: Page) {
  await page.goto("/");
  await page.getByRole("button", { name: "Tasks" }).click();
  await page.getByRole("button", { name: "All tasks" }).click();
}

test("a Linked Task is marked from Todoist, shows its rule, and has no edit, delete or done control", async ({ page }) => {
  await listing(page, () => [water, mine]);
  await openAllTasks(page);
  const linked = page.getByRole("listitem").filter({ hasText: "Water the plants" }).first();
  const own = page.getByRole("listitem").filter({ hasText: "Paint the hall" });

  await expect(linked).toContainText("from Todoist");
  await expect(linked).toContainText("Repeats: every day");
  await expect(page.getByRole("button", { name: "Edit Water the plants" })).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Delete Water the plants" })).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Add subtask to Water the plants" })).toHaveCount(0);
  await expect(page.getByRole("checkbox", { name: "Mark Water the plants done" })).toBeDisabled();
  await expect(page.getByRole("combobox", { name: "Project of Water the plants" })).toBeDisabled();
  await expect(page.getByRole("button", { name: "Edit Fill the can" })).toHaveCount(0);
  await expect(page.getByRole("checkbox", { name: "Mark Fill the can done" })).toBeDisabled();
  await expect(page.getByRole("button", { name: "Reorder Water the plants" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Edit Paint the hall" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Delete Paint the hall" })).toBeVisible();
  await expect(page.getByRole("checkbox", { name: "Mark Paint the hall done" })).toBeEnabled();
  await expect(own).not.toContainText("from Todoist");
});

test("a Task the user made in a linked Project is marked not yet sent and can be changed", async ({ page }) => {
  await listing(page, () => [water, eggs]);
  await openAllTasks(page);
  const row = page.getByRole("listitem").filter({ hasText: "Eggs" });

  await expect(row).toContainText("not yet sent to Todoist");
  await expect(row).not.toContainText("from Todoist");
  await expect(page.getByRole("button", { name: "Edit Eggs" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Delete Eggs" })).toBeVisible();
  await expect(page.getByRole("checkbox", { name: "Mark Eggs done" })).toBeEnabled();
});

test("a change made by a Sync shows without a reload", async ({ page }) => {
  await page.clock.install();
  let title = "Buy Milk";
  await listing(page, () => [{ ...water, title }]);
  await openAllTasks(page);
  await expect(page.getByRole("list", { name: "All tasks by priority" })).toContainText("Buy Milk");

  title = "Buy oat milk";
  await page.clock.fastForward(16_000);

  await expect(page.getByRole("list", { name: "All tasks by priority" })).toContainText("Buy oat milk");
});
