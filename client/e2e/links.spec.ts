import { expect, test, type Page } from "@playwright/test";

// Links under a reply and in a Discuss Session open the mail or the task (ADR 0071). The fake backend links every
// Task for "todo", the inbox for "inbox", and a Task and a mail that do not exist for "gone".

async function send(page: Page, text: string) {
  await page.getByPlaceholder(/^Message/).fill(text);
  await page.getByRole("button", { name: "Send" }).click();
  await expect(page.getByText("Stored.")).toHaveCount(1);
}

test.beforeEach(async ({ page }) => {
  await page.request.post("/__dev/backend/reply-delay/0");
  await page.request.post("/__dev/backend/tasks-reset");
  await page.request.post("/tasks", { data: { title: "Call the notary", description: "" } });
  const report = await (await page.request.post("/tasks", { data: { title: "Send the report", description: "" } })).json();
  await page.request.put(`/tasks/${report.taskId}/done`, { data: { done: true } });
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto("/");
});

test.afterEach(async ({ page }) => {
  await page.request.post("/__dev/backend/reply-delay/1500");
});

test("a mail link under a reply opens that mail in the Mail tab, also after a reload", async ({ page }) => {
  await send(page, "what is in my inbox?");
  const links = page.getByRole("list", { name: "Links" });

  await links.getByRole("link", { name: "Mail: Your appointment for a new passport" }).click();

  const message = page.locator('article[aria-label="Message"]');
  // A screen reader lands on the subject of the mail the link opened.
  await expect(message.getByRole("heading", { name: "Your appointment for a new passport" })).toBeFocused();
  await expect(page).toHaveURL(/#\/mail\/m2$/);
  await page.reload();
  await expect(page.locator('article[aria-label="Message"]')).toContainText("Your appointment for a new passport");
});

test("a task link opens the Tasks tab on that task, shows it when it is done, and survives a reload", async ({ page }) => {
  await send(page, "what is on my todo list?");

  await page.getByRole("link", { name: "Task: Send the report" }).click();

  const all = page.getByRole("region", { name: "All tasks" });
  const row = all.locator("[aria-current]");
  await expect(row).toHaveText("Send the report");
  await expect(row).toBeFocused();
  await expect(all).toContainText("Call the notary");
  await page.reload();
  await expect(page.getByRole("region", { name: "All tasks" }).locator("[aria-current]")).toHaveText("Send the report");
});

test("a link to a task or a mail that is gone says so and the tab still works", async ({ page }) => {
  await send(page, "what is gone?");

  await page.getByRole("link", { name: "Task: A deleted task" }).click();
  const goneTask = page.getByRole("status").filter({ hasText: "That task no longer exists." });
  await expect(goneTask).toBeFocused();
  await page.getByRole("tab", { name: "All tasks" }).click();
  await expect(page.getByRole("region", { name: "All tasks" })).toContainText("Call the notary");
  // The message goes when the user goes on.
  await expect(goneTask).toHaveCount(0);

  await page.goto("/#/mail/mail-gone");
  await expect(page.getByRole("alert").filter({ hasText: "That mail could not be read." })).toBeFocused();
  await page.setViewportSize({ width: 600, height: 800 });
  await page.getByRole("button", { name: "Back to Inbox", exact: true }).click();
  await expect(page.getByRole("list", { name: "Messages" })).toContainText("Viewing on Thursday at 14:00");
});

test("a Discuss Session links to its mail until the mail is removed, and leaving the tab drops the address", async ({ page }) => {
  await page.goto("/#/mail/m1");
  await page.getByRole("button", { name: "Discuss in chat" }).click();
  const open = page.getByRole("link", { name: "Open the mail" });
  await expect(open).toBeVisible();
  await expect(page).not.toHaveURL(/#\/mail/);

  await open.focus();
  await page.keyboard.press("Enter");
  await expect(page.locator('article[aria-label="Message"]')).toContainText("Viewing on Thursday at 14:00");

  await page.goBack();
  await expect(page).not.toHaveURL(/#\/mail/);
  await page.getByRole("button", { name: "Remove mail from this chat" }).click();
  await page.getByRole("group", { name: "Confirm remove" }).getByRole("button", { name: "Remove" }).click();
  await expect(page.getByText("The mail was removed from this chat.")).toBeVisible();
  await expect(page.getByRole("link", { name: "Open the mail" })).toHaveCount(0);
});

test("a reply that lists more than 5 tasks shows the first 5 links and a button that shows all", async ({ page }) => {
  for (const title of ["Three", "Four", "Five", "Six", "Seven"]) await page.request.post("/tasks", { data: { title, description: "" } });
  await send(page, "what is on my todo list?");
  const links = page.getByRole("list", { name: "Links" });
  await expect(links.getByRole("link")).toHaveCount(5);

  await page.getByRole("button", { name: "Show all 7" }).click();

  await expect(links.getByRole("link")).toHaveCount(7);
  await expect(links.getByRole("link").nth(5)).toBeFocused();
  await expect(page.getByRole("button", { name: "Show all 7" })).toHaveCount(0);
});

test("a mail opened in the Mail tab sets its address, and closing it or changing folder leaves the address of the Mail tab", async ({ page }) => {
  await page.setViewportSize({ width: 1600, height: 1000 });
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: /^Mail/ }).click();
  const mail = page.getByRole("region", { name: "Mail" });
  const row = mail.getByRole("list", { name: "Messages" }).getByRole("button", { name: /Your appointment for a new passport/ });

  await row.click();
  await expect(page).toHaveURL(/#\/mail\/m2$/);
  await page.reload();
  await expect(page.locator('article[aria-label="Message"]')).toContainText("Your appointment for a new passport");

  await page.keyboard.press("Escape");
  await expect(page).toHaveURL(/#\/mail$/);
  await expect(page.locator('article[aria-label="Message"]')).toContainText("Select a mail to read it.");
  await expect(page.getByRole("region", { name: "Mail" })).toBeVisible();

  // Enter opens the selected mail again after Escape closed it.
  await page.keyboard.press("j");
  const subject = page.locator('article[aria-label="Message"]').getByRole("heading", { level: 2 });
  await expect(subject).toBeVisible();
  const first = await subject.textContent();
  await page.keyboard.press("Enter");
  await page.keyboard.press("Escape");
  await expect(subject).toHaveCount(0);
  await page.keyboard.press("Enter");
  await expect(subject).toHaveText(first ?? "");
  await expect(page).toHaveURL(/#\/mail\/m\d+$/);

  await page.getByRole("region", { name: "Mail" }).getByRole("list", { name: "Messages" }).getByRole("button", { name: /Your appointment for a new passport/ }).click();
  await expect(page).toHaveURL(/#\/mail\/m2$/);
  await page.getByRole("navigation", { name: "Folders" }).getByRole("tab", { name: "Sent" }).click();
  await expect(page).toHaveURL(/#\/mail$/);
  await expect(page.getByRole("region", { name: "Mail" })).toBeVisible();
  // The Mail tab keeps its own address, so a reload stays on Mail.
  await page.reload();
  await expect(page.getByRole("region", { name: "Mail" })).toBeVisible();
});

test("a mail opened from its address says Loading until it is read", async ({ page }) => {
  let release = () => {};
  const held = new Promise<void>((resolve) => (release = resolve));
  await page.route("**/mail/m2", async (route) => {
    await held;
    await route.continue();
  });

  await page.goto("/#/mail/m2");

  const message = page.locator('article[aria-label="Message"]');
  await expect(message.getByRole("status")).toHaveText("Loading…");
  await expect(message).not.toContainText("Select a mail to read it.");
  release();
  await expect(message).toContainText("Your appointment for a new passport");
});

for (const [how, leave] of [
  ["Escape", (page: Page) => page.keyboard.press("Escape")],
  ["a folder change", (page: Page) => page.getByRole("navigation", { name: "Folders" }).getByRole("tab", { name: "Sent" }).click()],
] as const) {
  test(`a read that lands after ${how} does not put the mail back`, async ({ page }) => {
    await page.setViewportSize({ width: 1600, height: 1000 });
    let release = () => {};
    const held = new Promise<void>((resolve) => (release = resolve));
    await page.route("**/mail/m2", async (route) => {
      await held;
      await route.continue();
    });
    const requested = page.waitForRequest("**/mail/m2");
    await page.goto("/#/mail/m2");
    const message = page.locator('article[aria-label="Message"]');
    await expect(message.getByRole("status")).toHaveText("Loading…");
    // The view takes the focus once its effects ran, which also start Mail's keys.
    await expect(page.getByRole("region", { name: "Mail" })).toBeFocused();
    await requested; // the address first reads the report of the run; Escape before the read starts is tested in mail-run.spec.ts

    await leave(page);
    await expect(page).toHaveURL(/#\/mail$/);
    const landed = page.waitForResponse("**/mail/m2");
    release();
    await (await landed).finished();

    await expect(message).toContainText("Select a mail to read it.");
    await expect(message).not.toContainText("Your appointment for a new passport");
  });
}
