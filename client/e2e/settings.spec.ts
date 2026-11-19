import { expect, test } from "@playwright/test";

test.use({ viewport: { width: 1280, height: 800 } });

test.afterEach(async ({ page }) => {
  await page.request.delete("/harness");
});

test("opens the settings with the gear, saves a change and keeps it after a reload", async ({ page }) => {
  await page.goto("/");
  const gear = page.getByRole("button", { name: "Settings" });
  await gear.click();
  await expect(gear).toHaveAttribute("aria-pressed", "true");
  const settings = page.getByRole("article", { name: "Settings" });

  const window = settings.getByLabel("Window", { exact: true });
  await expect(window).toBeHidden();
  await settings.getByText("Advanced settings").click();
  await expect(window).toHaveValue("16000");
  await window.fill("24000");
  await settings.getByRole("switch", { name: "Backstory" }).uncheck();
  await settings.getByRole("button", { name: "Save 2 changes" }).click();

  await expect(settings.getByRole("form", { name: "Harness Settings" }).getByRole("status")).toHaveText("Saved. They apply from the next reply.");
  await expect(settings.getByRole("button", { name: "Use the default for Window" })).toBeVisible();
  await expect(settings.getByLabel("Secrets")).toBeHidden();
  await settings.getByText("Diagnostics").click();
  await expect(settings.getByLabel("Secrets")).toContainText("OMLX_API_KEY");

  await page.reload();
  await page.getByRole("button", { name: "Settings" }).click();
  const reloaded = page.getByRole("article", { name: "Settings" });
  await expect(reloaded.getByText("· 2 changed")).toBeVisible();
  await expect(reloaded.getByLabel("Window", { exact: true })).toBeVisible();
  await expect(reloaded.getByLabel("Window", { exact: true })).toHaveValue("24000");
  await expect(reloaded.getByRole("switch", { name: "Backstory" })).not.toBeChecked();
});

test("a value the backend refuses is named next to its field and nothing is saved", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Settings" }).click();
  const settings = page.getByRole("article", { name: "Settings" });

  await settings.getByText("Advanced settings").click();
  await settings.getByLabel("Maximum vector distance").fill("1.5");
  await page.route("**/harness", (route) =>
    route.request().method() === "PUT"
      ? route.fulfill({ status: 400, body: JSON.stringify({ code: "invalid-setting", description: "context.recall.max_distance: must be from 0 to 2" }) })
      : route.continue(),
  );
  await settings.getByRole("button", { name: "Save", exact: true }).click();

  await expect(settings.getByRole("alert")).toHaveText("must be from 0 to 2");
  expect((await (await page.request.get("/harness")).json()).overridden).toEqual([]);
});

test("a setting that applies at a restart says so, and the gear closes the page", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Settings" }).click();
  const settings = page.getByRole("article", { name: "Settings" });

  await settings.getByRole("switch", { name: "Web search" }).check();
  await settings.getByRole("button", { name: "Save", exact: true }).click();

  await expect(settings.getByText("Saved; applies when the backend restarts.")).toBeVisible();
  await page.getByRole("button", { name: "Settings" }).click();
  await expect(settings).toBeHidden();
});

test("the settings page renames the assistant through the assistant's own route", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Settings" }).click();
  const assistant = page.getByRole("article", { name: "Settings" }).getByRole("region", { name: "Assistant" });

  await assistant.getByLabel("Assistant name").fill("Juno");
  await assistant.getByRole("button", { name: "Rename" }).click();

  // Rename is disabled once the field holds the current name.
  await expect(assistant.getByRole("button", { name: "Rename" })).toBeDisabled();
  expect(await (await page.request.get("/assistant")).json()).toMatchObject({ name: "Juno" });
  await page.request.put("/assistant/name", { data: { name: "Milo" } });
});

test("the prefetch's own settings appear when its switch is turned on and go when it is turned off, before any save", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Settings" }).click();
  const settings = page.getByRole("article", { name: "Settings" });
  const every = settings.getByLabel("Prefetch every", { exact: true });
  const mails = settings.getByLabel("Mails per prefetch", { exact: true });
  await expect(every).toHaveCount(0);
  await expect(mails).toHaveCount(0);

  await settings.getByRole("switch", { name: "Prefetch", exact: true }).check();
  await expect(every).toHaveValue("1");
  await expect(mails).toHaveValue("25");
  await expect(settings.getByRole("button", { name: "Save", exact: true })).toBeEnabled();

  await settings.getByText("Advanced settings").click();
  await mails.fill("");
  await settings.getByRole("switch", { name: "Prefetch", exact: true }).uncheck();
  await expect(every).toHaveCount(0);
  await expect(mails).toHaveCount(0);
  await expect(settings.getByRole("button", { name: "Save", exact: true })).toBeDisabled();
});

test("an invalid advanced value is counted on Advanced settings, also while it is closed", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Settings" }).click();
  const settings = page.getByRole("article", { name: "Settings" });
  const summary = settings.getByText("Advanced settings");

  await summary.click();
  await settings.getByLabel("Window", { exact: true }).fill("");
  await expect(settings.getByText("· 1 to fix")).toBeVisible();
  await summary.click();
  await expect(settings.getByLabel("Window", { exact: true })).toBeHidden();
  await expect(settings.getByText("· 1 to fix")).toBeVisible();
  await expect(settings.getByRole("button", { name: "Save", exact: true })).toBeDisabled();
  await settings.getByRole("form", { name: "Harness Settings" }).getByRole("button", { name: "Discard changes" }).click();
  await expect(settings.getByText("· 1 to fix")).toHaveCount(0);
});

test.describe("Todoist", () => {
  const view = (patch: object) => ({
    id: "todoist",
    name: "Todoist",
    tokenSet: true,
    connected: false,
    changesApproved: false,
    syncedAt: null,
    problem: null,
    deletesWaiting: 0,
    intervalMinutes: 5,
    keepAll: false,
    keptIds: [],
    running: false,
    projects: [
      { projectId: "a", name: "Shopping List", chosen: false },
      { projectId: "b", name: "Inbox", chosen: false },
    ],
    ...patch,
  });

  test("with no token the section asks for one and offers no connect; the token is saved, the field is emptied and the token can be removed", async ({ page }) => {
    await page.goto("/");
    await page.getByRole("button", { name: "Settings" }).click();
    const section = page.getByRole("region", { name: "Todoist" });

    await expect(section).toContainText("Todoist needs a token. The token is stored in the assistant's database and is not shown again.");
    await expect(section.getByRole("button", { name: /Connect/ })).toHaveCount(0);
    const field = section.getByLabel("API token");
    await expect(field).toHaveAttribute("type", "password");
    await expect(field).toHaveAttribute("autocomplete", "new-password");

    await field.fill("secret-value");
    await section.getByRole("button", { name: "Save token" }).click();

    await expect(section.getByRole("button", { name: "Connect Todoist" })).toBeVisible();
    await expect(section.getByRole("button", { name: "Remove token" })).toBeVisible();
    await expect(section.getByLabel("API token")).toHaveCount(0);
    await expect(page.getByText("secret-value")).toHaveCount(0);

    await section.getByRole("button", { name: "Remove token" }).click();

    await expect(section.getByLabel("API token")).toHaveValue("");
    await expect(section.getByRole("button", { name: /Connect/ })).toHaveCount(0);
  });

  test("the user connects Todoist, chooses a project and sets the interval", async ({ page }) => {
    let current = view({});
    const requests: string[] = [];
    let saved: unknown;
    // Not a glob: "**/sync**" would also catch the module /src/ui/sync.ts of the dev server.
    await page.route((url) => /^\/sync(\/|$)/.test(url.pathname), async (route) => {
      const request = route.request();
      const path = new URL(request.url()).pathname;
      requests.push(`${request.method()} ${path}`);
      if (path === "/sync/todoist/connect") current = view({ connected: true, changesApproved: true, syncedAt: "2026-11-19T08:00:00Z" });
      if (path === "/sync/todoist/settings") {
        saved = request.postDataJSON();
        const { projectIds, intervalMinutes } = saved as { projectIds: string[]; intervalMinutes: number };
        current = view({
          connected: true,
          changesApproved: true,
          intervalMinutes,
          keptIds: projectIds,
          projects: [
            { projectId: "a", name: "Shopping List", chosen: projectIds.includes("a") },
            { projectId: "b", name: "Inbox", chosen: projectIds.includes("b") },
          ],
        });
      }
      await route.fulfill({ json: route.request().method() === "GET" ? [current] : current });
    });
    await page.goto("/");
    await page.getByRole("button", { name: "Settings" }).click();
    const section = page.getByRole("region", { name: "Todoist" });

    await section.getByRole("button", { name: "Connect Todoist" }).click();
    const dialog = page.getByRole("dialog", { name: "Connect Todoist" });
    await expect(dialog).toContainText("It reads:");
    await expect(dialog).toContainText("It changes: a task you complete or reopen here is completed or reopened at Todoist. The title, description and due day you change here are changed at Todoist");
    await expect(dialog).toContainText("A task or sub-task you add to a kept project here is added at Todoist, and one you delete here is deleted at Todoist");
    await dialog.getByRole("button", { name: "Cancel" }).click();
    await expect(section.getByRole("button", { name: "Connect Todoist" })).toBeFocused();
    expect(requests.filter((r) => r.startsWith("POST"))).toEqual([]);
    await section.getByRole("button", { name: "Connect Todoist" }).click();
    await dialog.getByRole("button", { name: "Connect", exact: true }).click();

    await expect(section.getByRole("radio", { name: "No projects" })).toBeChecked();
    expect(requests.filter((r) => r === "POST /sync/todoist/connect")).toHaveLength(1);
    await section.getByRole("radio", { name: "These projects" }).check();
    await section.getByRole("checkbox", { name: "Shopping List" }).check();
    await section.getByLabel("Minutes between two Syncs").fill("10");
    await section.getByRole("button", { name: "Save", exact: true }).click();

    await expect(section.getByRole("checkbox", { name: "Shopping List" })).toBeChecked();
    expect(saved).toEqual({ keepAll: false, projectIds: ["a"], intervalMinutes: 10 });
    await expect(section.getByText(/Last Sync:/)).toBeVisible();
  });
});

test("a connection made under the earlier text asks the user to confirm the new one, and confirming connects again", async ({ page }) => {
  let current = {
    id: "todoist",
    name: "Todoist",
    tokenSet: true,
    connected: true,
    changesApproved: false,
    syncedAt: "2026-11-19T08:00:00Z",
    problem: null,
    deletesWaiting: 0,
    intervalMinutes: 5,
    keepAll: true,
    keptIds: [],
    running: false,
    projects: [{ projectId: "a", name: "Shopping List", chosen: true }],
  };
  const requests: string[] = [];
  await page.route((url) => /^\/sync(\/|$)/.test(url.pathname), async (route) => {
    const path = new URL(route.request().url()).pathname;
    if (route.request().method() === "POST") requests.push(path);
    if (path === "/sync/todoist/connect") current = { ...current, changesApproved: true };
    await route.fulfill({ json: route.request().method() === "GET" ? [current] : current });
  });
  await page.goto("/");
  await page.getByRole("button", { name: "Settings" }).click();
  const section = page.getByRole("region", { name: "Todoist" });

  await expect(section).toContainText("changes you make to Todoist tasks here wait and are not sent");
  await expect(section).toContainText("a task or sub-task you add to a kept project here is now added at Todoist, and one you delete here is deleted at Todoist");
  await section.getByRole("button", { name: "Confirm what Todoist changes" }).click();
  const dialog = page.getByRole("dialog", { name: "Confirm Todoist" });
  await expect(dialog).toContainText("It changes: a task you complete or reopen here is completed or reopened at Todoist. The title, description and due day you change here are changed at Todoist");
  expect(requests).toEqual([]);
  await dialog.getByRole("button", { name: "Confirm", exact: true }).click();

  await expect(section).not.toContainText("wait and are not sent");
  expect(requests).toEqual(["/sync/todoist/connect"]);
});

test("the user stops keeping a project and chooses to keep its tasks", async ({ page }) => {
  const connected = {
    id: "todoist",
    name: "Todoist",
    tokenSet: true,
    connected: true,
    changesApproved: true,
    syncedAt: "2026-11-19T08:00:00Z",
    problem: null,
    deletesWaiting: 0,
    intervalMinutes: 5,
    keepAll: false,
    keptIds: ["a"],
    running: false,
    projects: [
      { projectId: "a", name: "Shopping List", chosen: true },
      { projectId: "b", name: "Inbox", chosen: false },
    ],
  };
  const saved: unknown[] = [];
  await page.route((url) => /^\/sync(\/|$)/.test(url.pathname), async (route) => {
    if (route.request().method() === "PUT") saved.push(route.request().postDataJSON());
    await route.fulfill({ json: route.request().method() === "GET" ? [connected] : connected });
  });
  await page.goto("/");
  await page.getByRole("button", { name: "Settings" }).click();
  const section = page.getByRole("region", { name: "Todoist" });

  await section.getByRole("checkbox", { name: "Shopping List" }).uncheck();
  await section.getByRole("button", { name: "Save", exact: true }).click();

  const dialog = page.getByRole("dialog", { name: "Stop keeping projects" });
  await expect(dialog).toContainText("You stop keeping Shopping List. Todoist keeps everything.");
  await dialog.getByRole("button", { name: "Cancel" }).click();
  expect(saved).toEqual([]);
  await section.getByRole("button", { name: "Save", exact: true }).click();
  await dialog.getByRole("button", { name: "Keep the tasks here, not linked" }).click();

  await expect.poll(() => saved).toEqual([{ keepAll: false, projectIds: [], intervalMinutes: 5, unkept: "keep" }]);
});

test("saving only the interval keeps the kept projects when the list of projects is empty", async ({ page }) => {
  const erased = {
    id: "todoist",
    name: "Todoist",
    tokenSet: true,
    connected: true,
    syncedAt: null,
    problem: null,
    deletesWaiting: 0,
    intervalMinutes: 5,
    keepAll: false,
    keptIds: ["a"],
    running: false,
    projects: [],
  };
  const saved: unknown[] = [];
  await page.route((url) => /^\/sync(\/|$)/.test(url.pathname), async (route) => {
    if (route.request().method() === "PUT") saved.push(route.request().postDataJSON());
    await route.fulfill({ json: route.request().method() === "GET" ? [erased] : erased });
  });
  await page.goto("/");
  await page.getByRole("button", { name: "Settings" }).click();
  const section = page.getByRole("region", { name: "Todoist" });

  await section.getByLabel("Minutes between two Syncs").fill("10");
  await section.getByRole("button", { name: "Save", exact: true }).click();

  await expect.poll(() => saved).toEqual([{ keepAll: false, projectIds: ["a"], intervalMinutes: 10 }]);
});
