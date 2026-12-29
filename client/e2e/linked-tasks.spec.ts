import { expect, test, type Page } from "@playwright/test";

const shopping = { projectId: "p1", title: "Shopping", description: "", archived: false, linked: "todoist" };
const home = { projectId: "p2", title: "Home", description: "", archived: false };
const water = { taskId: "t1", projectId: "p1", title: "Water the plants", description: "", done: false, due: "2026-11-20", linked: "todoist", pending: false, repeats: "every day" };
const mine = { taskId: "t2", projectId: "p2", title: "Paint the hall", description: "", done: false };
const eggs = { taskId: "t3", projectId: "p1", title: "Eggs", description: "", done: false };
const can = { subtaskId: "s1", taskId: "t1", title: "Fill the can", description: "", done: false, linked: "todoist", pending: false };
const bread = { taskId: "t4", projectId: "p1", title: "Buy bread", description: "", done: false, due: "2026-11-25", linked: "todoist", pending: false };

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
  await page.getByRole("tab", { name: "All tasks" }).click();
}

/** A Task is one line until it is opened; its controls and Subtasks are in the open Task. */
async function openTask(page: Page, title: string) {
  const toggle = page.getByRole("button", { name: title, exact: true });
  if ((await toggle.getAttribute("aria-expanded")) === "false") await toggle.click();
  await expect(toggle).toHaveAttribute("aria-expanded", "true");
}

test("a Linked Task is marked from Todoist, shows its rule, and has edit, delete and add-subtask controls, can be ticked and cannot change Project", async ({ page }) => {
  await listing(page, () => [water, mine]);
  await openAllTasks(page);
  const linked = page.getByRole("listitem").filter({ hasText: "Water the plants" }).first();
  const own = page.getByRole("listitem").filter({ hasText: "Paint the hall" });

  await openTask(page, "Water the plants");
  await expect(linked).toContainText("from Todoist");
  await expect(linked).toContainText("Repeats: every day");
  await expect(page.getByRole("button", { name: "Edit Water the plants" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Delete Water the plants" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Delete Fill the can" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Add subtask to Water the plants" })).toBeVisible();
  await expect(page.getByRole("checkbox", { name: "Mark Water the plants done" })).toBeEnabled();
  await expect(page.getByRole("combobox", { name: "Project of Water the plants" })).toBeDisabled();
  await expect(page.getByRole("button", { name: "Edit Fill the can" })).toBeVisible();
  await expect(page.getByRole("checkbox", { name: "Mark Fill the can done" })).toBeEnabled();
  await expect(page.getByRole("button", { name: "Reorder Water the plants" })).toBeVisible();
  await openTask(page, "Paint the hall");
  await expect(page.getByRole("button", { name: "Edit Paint the hall" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Delete Paint the hall" })).toBeVisible();
  await expect(page.getByRole("checkbox", { name: "Mark Paint the hall done" })).toBeEnabled();
  await expect(own).not.toContainText("from Todoist");
});

test("ticking a Linked Task shows it done and not sent to Todoist yet, and a Sync that sent it shows what Todoist returned", async ({ page }) => {
  await page.clock.install();
  let listed: unknown = water;
  const bodies: unknown[] = [];
  await listing(page, () => [listed]);
  await page.route((url) => url.pathname === "/tasks/t1/done", async (route) => {
    bodies.push(route.request().postDataJSON());
    listed = { ...water, done: true, pending: true };
    await route.fulfill({ json: listed });
  });
  await openAllTasks(page);
  const row = page.getByRole("listitem").filter({ hasText: "Water the plants" }).first();
  await expect(row).not.toContainText("not sent to Todoist yet");

  await page.getByRole("checkbox", { name: "Mark Water the plants done" }).click();

  expect(bodies).toEqual([{ done: true }]);
  // A done Task is hidden until asked for; it waits there, marked.
  await expect(row).toHaveCount(0);
  await page.getByRole("button", { name: "Show done (1)" }).click();
  await expect(row).toContainText("not sent to Todoist yet");
  await expect(page.getByRole("checkbox", { name: "Mark Water the plants done" })).toBeChecked();

  // The Sync sent it: Todoist moved the due day of the repeating task and left it not done.
  listed = { ...water, done: false, due: "2026-11-21", pending: false };
  await page.clock.fastForward(16_000);

  await expect(row).not.toContainText("not sent to Todoist yet");
  await expect(page.getByRole("checkbox", { name: "Mark Water the plants done" })).not.toBeChecked();
  await expect(row.locator("time")).toHaveAttribute("datetime", "2026-11-21");
});

test("ticking a linked Subtask sends its done mark and marks it not sent to Todoist yet", async ({ page }) => {
  await listing(page, () => [water]);
  const bodies: unknown[] = [];
  await page.route((url) => url.pathname === "/subtasks/s1/done", async (route) => {
    bodies.push(route.request().postDataJSON());
    await route.fulfill({ json: { ...can, done: true, pending: true } });
  });
  await openAllTasks(page);

  await openTask(page, "Water the plants");
  await page.getByRole("checkbox", { name: "Mark Fill the can done" }).click();

  expect(bodies).toEqual([{ done: true }]);
  await expect(page.getByRole("listitem").filter({ hasText: "Fill the can" }).last()).toContainText("not sent to Todoist yet");
});

test("a Task with no link in a linked Project, made before Tasks were added at Todoist, is marked only here and can be changed", async ({ page }) => {
  await listing(page, () => [water, eggs]);
  await openAllTasks(page);
  const row = page.getByRole("listitem").filter({ hasText: "Eggs" });

  await expect(row).toContainText("only here, not in Todoist");
  await expect(row).not.toContainText("not sent to Todoist yet");
  await openTask(page, "Eggs");
  await expect(row).toContainText("only here, not in Todoist");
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

test("the title and due day of a Linked Task are edited and it shows not sent to Todoist yet, and a task that repeats keeps its due day", async ({ page }) => {
  let listed: unknown[] = [water, bread];
  const bodies: unknown[] = [];
  await listing(page, () => listed);
  await page.route((url) => url.pathname === "/tasks/t4", async (route) => {
    bodies.push(route.request().postDataJSON());
    listed = [water, { ...bread, title: "Buy rye bread", due: "2026-12-01", pending: true }];
    await route.fulfill({ json: listed[1] });
  });
  await openAllTasks(page);

  // One that repeats: its due day is shown and cannot be changed, with the reason.
  await openTask(page, "Water the plants");
  await page.getByRole("button", { name: "Edit Water the plants" }).click();
  const repeating = page.getByRole("form", { name: "Edit Water the plants" });
  await expect(repeating.getByLabel("Due date")).toBeDisabled();
  await expect(repeating).toContainText("Change the due day in Todoist.");
  await repeating.getByRole("button", { name: "Cancel" }).click();

  await openTask(page, "Buy bread");
  await page.getByRole("button", { name: "Edit Buy bread" }).click();
  const form = page.getByRole("form", { name: "Edit Buy bread" });
  await expect(form.getByLabel("Due date")).toBeEnabled();
  await form.getByLabel("Title").fill("Buy rye bread");
  await form.getByLabel("Due date").fill("2026-12-01");
  await form.getByRole("button", { name: "Save" }).click();

  // The body carries the values the form was opened with, so the backend keeps what a Sync changed meanwhile.
  expect(bodies).toEqual([{ title: "Buy rye bread", description: "", due: "2026-12-01", base: { title: "Buy bread", description: "", due: "2026-11-25" } }]);
  const row = page.getByRole("listitem").filter({ hasText: "Buy rye bread" }).first();
  await expect(row).toContainText("not sent to Todoist yet");
  await expect(row.locator("time")).toHaveAttribute("datetime", "2026-12-01");
});

test("a value a Sync replaced with Todoist's is shown with the user's own, and Dismiss clears it", async ({ page }) => {
  let listed: unknown[] = [{ ...bread, title: "Todoist's bread", replaced: { title: "My bread" } }];
  let dismissed = 0;
  await listing(page, () => listed);
  await page.route((url) => url.pathname === "/tasks/t4/replaced", async (route) => {
    dismissed += 1;
    listed = [{ ...bread, title: "Todoist's bread" }];
    await route.fulfill({ json: listed[0] });
  });
  await openAllTasks(page);
  const row = page.getByRole("listitem").filter({ hasText: "Todoist's bread" }).first();

  await expect(row).toContainText('A change here was not kept: Todoist\'s value stands. Yours was: title "My bread".');
  await row.getByRole("button", { name: "Dismiss" }).click();

  expect(dismissed).toBe(1);
  await expect(row).not.toContainText("A change here was not kept");
});

test("a Task added to a linked Project is marked not sent to Todoist yet until a Sync links it, then from Todoist", async ({ page }) => {
  let listed: unknown[] = [water];
  const posted: unknown[] = [];
  await listing(page, () => listed);
  await page.route((url) => url.pathname === "/tasks", async (route) => {
    if (route.request().method() !== "POST") return route.fallback();
    posted.push(route.request().postDataJSON());
    const created = { taskId: "t9", projectId: "p1", title: "Flour", description: "", done: false, pending: true };
    listed = [water, created];
    await route.fulfill({ json: created });
  });
  await page.clock.install();
  await openAllTasks(page);
  await page.getByRole("button", { name: "New task" }).click();
  const form = page.getByRole("form", { name: "New task" });
  await form.getByLabel("Title").fill("Flour");
  await form.getByLabel("Project").selectOption({ label: "Shopping" });
  await form.getByRole("button", { name: "Add" }).click();

  expect(posted).toHaveLength(1);
  await form.getByRole("button", { name: "Done" }).click();
  const row = page.getByRole("listitem").filter({ hasText: "Flour" }).first();
  await expect(row).toContainText("not sent to Todoist yet");
  await expect(row).not.toContainText("only here");

  // The Sync sent it: the next read shows it linked.
  listed = [water, { taskId: "t9", projectId: "p1", title: "Flour", description: "", done: false, linked: "todoist", pending: false }];
  await page.clock.fastForward(16_000);
  await openTask(page, "Flour");
  await expect(row).toContainText("from Todoist");
  await expect(row).not.toContainText("not sent to Todoist yet");
});

test("a Subtask added to a Linked Task is marked not sent to Todoist yet", async ({ page }) => {
  await listing(page, () => [water]);
  await page.route((url) => url.pathname === "/tasks/t1/subtasks", async (route) => {
    await route.fulfill({ json: { subtaskId: "s9", taskId: "t1", title: "Fill the bucket", description: "", done: false, pending: true } });
  });
  await openAllTasks(page);
  await openTask(page, "Water the plants");
  await page.getByRole("button", { name: "Add subtask to Water the plants" }).click();
  const form = page.getByRole("form", { name: "New subtask of Water the plants" });
  await form.getByLabel("Title").fill("Fill the bucket");
  await form.getByRole("button", { name: "Add" }).click();

  await expect(page.getByRole("listitem").filter({ hasText: "Fill the bucket" }).last()).toContainText("not sent to Todoist yet");
});

test("deleting a Linked Task says it is deleted at Todoist too and names its sub-tasks, and it leaves the list at once", async ({ page }) => {
  let listed: unknown[] = [water, mine];
  const deleted: string[] = [];
  await listing(page, () => listed);
  await page.route((url) => url.pathname === "/tasks/t1", async (route) => {
    if (route.request().method() !== "DELETE") return route.fallback();
    deleted.push("t1");
    listed = [mine];
    await route.fulfill({ json: { ...water, deleting: true, pending: true } });
  });
  await openAllTasks(page);

  await openTask(page, "Water the plants");
  await page.getByRole("button", { name: "Delete Water the plants" }).click();
  const confirm = page.getByRole("group", { name: "Confirm delete" });
  await expect(confirm).toContainText("Delete Water the plants? It is deleted at Todoist too, with its 1 sub-task: Fill the can.");
  await confirm.getByRole("button", { name: "Delete" }).click();

  expect(deleted).toEqual(["t1"]);
  await expect(page.getByRole("listitem").filter({ hasText: "Water the plants" })).toHaveCount(0);
  await expect(page.getByRole("listitem").filter({ hasText: "Paint the hall" })).toBeVisible();
});

test("deleting a linked Subtask says it is deleted at Todoist too", async ({ page }) => {
  await listing(page, () => [water]);
  await openAllTasks(page);

  await openTask(page, "Water the plants");
  await page.getByRole("button", { name: "Delete Fill the can" }).click();

  await expect(page.getByRole("group", { name: "Confirm delete" })).toContainText("Delete Fill the can? It is deleted at Todoist too.");
});

test("a delete that was not carried out, and a Task that came back changed, show a note that Dismiss clears", async ({ page }) => {
  let listed: unknown[] = [
    { ...water, notice: "delete-failed" },
    { ...bread, title: "Todoist's bread", notice: "changed-at-connector" },
  ];
  const dismissed: string[] = [];
  await listing(page, () => listed);
  await page.route((url) => /^\/tasks\/t[14]\/replaced$/.test(url.pathname), async (route) => {
    const id = new URL(route.request().url()).pathname.split("/")[2]!;
    dismissed.push(id);
    listed = (listed as { taskId: string }[]).map((task) => (task.taskId === id ? { ...task, notice: undefined } : task));
    await route.fulfill({ json: (listed as { taskId: string }[]).find((task) => task.taskId === id) });
  });
  await openAllTasks(page);
  const failed = page.getByRole("listitem").filter({ hasText: "Water the plants" }).first();
  const changed = page.getByRole("listitem").filter({ hasText: "Todoist's bread" }).first();

  await expect(failed).toContainText("The delete was not carried out: Todoist did not accept it. It is back here.");
  await expect(changed).toContainText("It was changed at Todoist since the last Sync, so it was not deleted. Todoist's version is shown.");
  await failed.getByRole("button", { name: "Dismiss" }).click();

  expect(dismissed).toEqual(["t1"]);
  await expect(failed).not.toContainText("The delete was not carried out");
  await expect(changed).toContainText("It was changed at Todoist");
});
