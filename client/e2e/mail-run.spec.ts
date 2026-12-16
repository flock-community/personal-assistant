import { expect, test, type Locator, type Page } from "@playwright/test";

// The Run view of the Mail tab (ADR 0074), against the fake backend: Run now, Archive, Keep and Skip.

async function openRunView(page: Page) {
  await page.goto("/");
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: /^Mail/ }).click();
  const mail = page.getByRole("region", { name: "Mail" });
  await mail.getByRole("tab", { name: "Inbox run" }).first().click();
  return mail.getByRole("region", { name: "Inbox run" });
}

/** The next `count` calls to `url` are taken at once and answered after `ms`, as a slow mailbox would. */
async function answerNextLate(page: Page, url: string, ms: number, count = 1) {
  let late = count;
  await page.route(url, async (route) => {
    if (late === 0) return route.continue();
    late--;
    const response = await route.fetch();
    setTimeout(() => void route.fulfill({ response }).catch(() => undefined), ms);
  });
}

const answerNextReportLate = (page: Page, ms: number) => answerNextLate(page, "**/mail/runs/latest", ms);

test.use({ viewport: { width: 1600, height: 1000 } });

test.beforeEach(async ({ page }) => {
  await page.request.post("/__dev/backend/approvals-reset");
  await page.emulateMedia({ reducedMotion: "reduce" });
});

test.afterEach(async ({ page }) => {
  await page.request.post("/__dev/backend/approvals-reset");
});

test("Run now fills the report; Keep and Skip close rows, and Archive asks before it archives", async ({ page }) => {
  const run = await openRunView(page);
  await expect(run).toContainText("No run yet");

  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  await expect(rows.getByRole("listitem")).toHaveCount(5);
  await expect(run).toContainText("5 open");
  await expect(run).toContainText("does not process this mail");

  const spam = rows.getByRole("listitem").filter({ hasText: "Newsletter" });
  await expect(spam.getByRole("button", { name: "Archive", exact: true })).toBeVisible();
  await expect(spam.getByRole("button", { name: "Keep" })).toHaveCount(0);

  const anna = rows.getByRole("listitem").filter({ hasText: "Viewing on Thursday" });
  await anna.getByRole("button", { name: "Keep" }).click();
  await expect(anna).toContainText("Kept");
  await expect(run).toContainText("4 open");

  const sam = rows.getByRole("listitem").filter({ hasText: "Book club" });
  await expect(sam.getByRole("button", { name: "Keep" })).toHaveCount(0);
  await sam.getByRole("button", { name: "Skip" }).click();
  await expect(sam).toContainText("Skipped");

  const passport = rows.getByRole("listitem").filter({ hasText: "new passport" });
  // The row has Tasks: its Archive is the checkbox of the form, and Apply with no Task ticked only archives.
  await passport.getByRole("checkbox", { name: "Task", exact: true }).uncheck();
  await passport.getByRole("checkbox", { name: "Waiting for" }).uncheck();
  await passport.getByRole("button", { name: "Apply", exact: true }).click();
  await passport.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();
  await expect(passport).toContainText("Archived");
});

test("keys move between open rows, Archive asks first and offers Undo in a toast, and the focus follows to the next open row", async ({
  page,
}) => {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  await expect(rows.getByRole("listitem")).toHaveCount(5);
  const current = rows.locator("[aria-current=true]");

  await page.keyboard.press("j");
  await expect(current).toContainText("Newsletter");
  await page.keyboard.press("e");
  const spam = rows.getByRole("listitem").filter({ hasText: "Newsletter" });
  await spam.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();

  await expect(spam).toContainText("Archived");
  await expect(current).toContainText("Sam");
  const toast = run.getByRole("status").filter({ hasText: "Archived." });
  await expect(toast.getByRole("button", { name: "Undo" })).toBeVisible();

  await page.keyboard.press("s");
  await expect(rows.getByRole("listitem").filter({ hasText: "Book club" })).toContainText("Skipped");
  await expect(current).toContainText("new passport");
  await page.keyboard.press("l");
  await expect(rows.getByRole("listitem").filter({ hasText: "new passport" })).toContainText("Kept");
  await expect(current).toContainText("Viewing on Thursday");
  await expect(run).toContainText("2 open");

  await toast.getByRole("button", { name: "Undo" }).click();
  await spam.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();
  await expect(spam).not.toContainText("Archived");
});

test("G, then S, opens Settings and is not the run's Skip", async ({ page }) => {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  await expect(rows.getByRole("listitem")).toHaveCount(5);
  await page.keyboard.press("j");
  await page.keyboard.press("j");
  await expect(rows.locator("[aria-current=true]")).toContainText("Book club");

  await page.keyboard.press("g");
  await page.keyboard.press("s");
  await expect(page.getByRole("article", { name: "Settings" })).toBeVisible();

  const again = await openRunView(page);
  await expect(again.getByRole("list", { name: "Inbox run mails" }).getByRole("listitem").filter({ hasText: "Book club" })).not.toContainText(
    "Skipped",
  );
});

test("a row opened with the mouse is the row the keys act on", async ({ page }) => {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  await expect(rows.getByRole("listitem")).toHaveCount(5);

  await rows.getByRole("listitem").filter({ hasText: "Viewing on Thursday" }).getByRole("button", { name: /Viewing/ }).click();
  await page.keyboard.press("s");

  await expect(rows.getByRole("listitem").filter({ hasText: "Viewing on Thursday" })).toContainText("Skipped");
  await expect(rows.getByRole("listitem").filter({ hasText: "new passport" })).not.toContainText("Skipped");
});

test("Archive in the reading pane archives the row, opens the next open mail and leaves the row without its Archive button", async ({
  page,
}) => {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  await expect(rows.getByRole("listitem")).toHaveCount(5);
  const passport = rows.getByRole("listitem").filter({ hasText: "new passport" });
  const pane = page.getByRole("article", { name: "Message" });

  await passport.getByRole("button", { name: /passport/ }).click();
  await expect(pane.getByRole("heading", { level: 2 })).toContainText("passport");
  await pane.getByRole("button", { name: "Archive", exact: true }).first().click();
  await pane.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();

  await expect(passport).toContainText("Archived");
  await expect(passport.getByRole("button", { name: "Archive", exact: true })).toHaveCount(0);
  await expect(passport.getByRole("button", { name: "Move to inbox" })).toBeVisible();
  await expect(pane.getByRole("heading", { level: 2 })).toContainText("Viewing on Thursday");
});

test("the reading pane of a run row offers Next and Keep", async ({ page }) => {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  await expect(rows.getByRole("listitem")).toHaveCount(5);
  const pane = page.getByRole("article", { name: "Message" });
  const group = page.getByRole("group", { name: "Run row" });

  await rows.getByRole("listitem").filter({ hasText: "Book club" }).getByRole("button", { name: /Book club/ }).click();
  await expect(group.getByRole("button", { name: "Keep" })).toHaveCount(0); // an instructing mail has no Proposal
  await group.getByRole("button", { name: "Next", exact: true }).click();
  await expect(pane.getByRole("heading", { level: 2 })).toContainText("passport");

  await group.getByRole("button", { name: "Keep" }).click();
  await expect(rows.getByRole("listitem").filter({ hasText: "new passport" })).toContainText("Kept");
  await expect(pane.getByRole("heading", { level: 2 })).toContainText("Viewing on Thursday");
});

test("j and k open the row they move to, so the reading pane shows the row the keys act on", async ({ page }) => {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  await expect(rows.getByRole("listitem")).toHaveCount(5);
  const pane = page.getByRole("article", { name: "Message" });

  await rows.getByRole("listitem").filter({ hasText: "Newsletter" }).getByRole("button", { name: /Newsletter/ }).click();
  await expect(pane).toContainText("Newsletter");
  await page.keyboard.press("j");
  await expect(pane.getByRole("heading", { level: 2 })).toContainText("Book club");
  await page.keyboard.press("k");
  await expect(pane).toContainText("Newsletter");
});

test("Archive in the reading pane shows the Undo toast of the Run view", async ({ page }) => {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  await expect(rows.getByRole("listitem")).toHaveCount(5);
  const passport = rows.getByRole("listitem").filter({ hasText: "new passport" });
  const pane = page.getByRole("article", { name: "Message" });

  await passport.getByRole("button", { name: /passport/ }).click();
  await pane.getByRole("button", { name: "Archive", exact: true }).first().click();
  await pane.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();
  const toast = run.getByRole("status").filter({ hasText: "Archived." });
  await expect(toast.getByRole("button", { name: "Undo" })).toBeVisible();

  await toast.getByRole("button", { name: "Undo" }).click();
  await passport.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();
  await expect(passport).not.toContainText("Archived");
});

test.describe("in a narrow window", () => {
  test.use({ viewport: { width: 1000, height: 900 } });

  test("a key act does not start an Archive whose Approval card is in the hidden list", async ({ page }) => {
    const run = await openRunView(page);
    await run.getByRole("button", { name: "Run now" }).click();
    const rows = run.getByRole("list", { name: "Inbox run mails" });
    await expect(rows.getByRole("listitem")).toHaveCount(5);

    await rows.getByRole("listitem").filter({ hasText: "new passport" }).getByRole("button", { name: /passport/ }).click();
    await expect(page.getByRole("article", { name: "Message" }).getByRole("heading", { level: 2 })).toContainText("passport");
    await page.keyboard.press("e");
    await page.keyboard.press("s");

    await expect(page.locator("[aria-label='Approval request']")).toHaveCount(0);
    await page.getByRole("button", { name: "Back" }).click();
    await expect(rows.getByRole("listitem").filter({ hasText: "new passport" })).not.toContainText("Skipped");
  });
});

test("the toast's Undo of an Archive in the reading pane works while the report is still being read", async ({ page }) => {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  await expect(rows.getByRole("listitem")).toHaveCount(5);
  const passport = rows.getByRole("listitem").filter({ hasText: "new passport" });
  const pane = page.getByRole("article", { name: "Message" });

  await passport.getByRole("button", { name: /passport/ }).click();
  await answerNextReportLate(page, 4000); // the read after the Archive answers late
  await pane.getByRole("button", { name: "Archive", exact: true }).first().click();
  await pane.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();
  const toast = run.getByRole("status").filter({ hasText: "Archived." });
  await toast.getByRole("button", { name: "Undo" }).click();

  await expect(passport.getByRole("region", { name: "Approval request" })).toBeVisible({ timeout: 2000 });
});

test("the Undo toast of an Archive in the reading pane is gone when the Run view is left and opened again", async ({ page }) => {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  await expect(rows.getByRole("listitem")).toHaveCount(5);
  const pane = page.getByRole("article", { name: "Message" });

  await rows.getByRole("listitem").filter({ hasText: "new passport" }).getByRole("button", { name: /passport/ }).click();
  await pane.getByRole("button", { name: "Archive", exact: true }).first().click();
  await pane.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();
  await expect(run.getByRole("status").filter({ hasText: "Archived." })).toBeVisible();

  const mail = page.getByRole("region", { name: "Mail" });
  await mail.getByRole("tab", { name: "Inbox", exact: true }).first().click();
  await mail.getByRole("tab", { name: "Inbox run" }).first().click();

  await expect(mail.getByRole("region", { name: "Inbox run" })).toBeVisible();
  await expect(mail.getByRole("status").filter({ hasText: "Archived." })).toHaveCount(0);
});

test("Undo in the reading pane takes the toast away", async ({ page }) => {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  await expect(rows.getByRole("listitem")).toHaveCount(5);
  const passport = rows.getByRole("listitem").filter({ hasText: "new passport" });
  const pane = page.getByRole("article", { name: "Message" });

  await passport.getByRole("button", { name: /passport/ }).click();
  await pane.getByRole("button", { name: "Archive", exact: true }).first().click();
  await pane.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();
  await expect(run.getByRole("status").filter({ hasText: "Archived." })).toBeVisible();

  await passport.getByRole("button", { name: /passport/ }).click();
  await pane.getByRole("button", { name: "Move to inbox" }).click();
  await pane.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();

  await expect(run.getByRole("status").filter({ hasText: "Archived." })).toHaveCount(0, { timeout: 3000 });
});

test("a report answer that is older than the last one does not overwrite it", async ({ page }) => {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  await expect(rows.getByRole("listitem")).toHaveCount(5);
  const passport = rows.getByRole("listitem").filter({ hasText: "new passport" });
  const pane = page.getByRole("article", { name: "Message" });

  // Keep on Anna reads the report again; that answer is taken before the Archive below and
  // arrives after it.
  await rows.getByRole("listitem").filter({ hasText: "Viewing on Thursday" }).getByRole("button", { name: /Viewing/ }).click();
  await answerNextReportLate(page, 3000);
  await page.getByRole("group", { name: "Run row" }).getByRole("button", { name: "Keep" }).click();
  await rows.getByRole("listitem").filter({ hasText: "new passport" }).getByRole("button", { name: /passport/ }).click();
  await expect(pane.getByRole("heading", { level: 2 })).toContainText("passport");
  await pane.getByRole("button", { name: "Archive", exact: true }).first().click();
  await pane.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();
  await expect(passport.getByRole("button", { name: "Move to inbox" })).toBeVisible();

  await page.waitForTimeout(3600);
  await expect(passport.getByRole("button", { name: "Move to inbox" })).toBeVisible();
  await expect(passport.getByRole("button", { name: "Archive", exact: true })).toHaveCount(0);
});

test("a slow Keep answer does not overwrite the report read after a later Archive", async ({ page }) => {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  await expect(rows.getByRole("listitem")).toHaveCount(5);
  const passport = rows.getByRole("listitem").filter({ hasText: "new passport" });
  const anna = rows.getByRole("listitem").filter({ hasText: "Viewing on Thursday" });

  await answerNextLate(page, "**/mail/runs/mails/*/close", 3000);
  await anna.getByRole("button", { name: "Keep" }).click();
  // The row has Tasks: its Archive is the checkbox of the form, and Apply with no Task ticked only archives.
  await passport.getByRole("checkbox", { name: "Task", exact: true }).uncheck();
  await passport.getByRole("checkbox", { name: "Waiting for" }).uncheck();
  await passport.getByRole("button", { name: "Apply", exact: true }).click();
  await passport.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();
  await expect(passport).toContainText("Archived");

  await page.waitForTimeout(3600);
  await expect(passport).toContainText("Archived");
  await expect(passport.getByRole("button", { name: "Archive", exact: true })).toHaveCount(0);
});

test("a report read that was sent before Run now does not replace the report of the run", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: /^Mail/ }).click();
  const mail = page.getByRole("region", { name: "Mail" });
  await answerNextLate(page, "**/mail/runs/latest", 1500, 2); // the reads of the Run view on mount (two in dev) find no run and answer late
  await mail.getByRole("tab", { name: "Inbox run" }).first().click();
  const run = mail.getByRole("region", { name: "Inbox run" });
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });

  await page.waitForTimeout(2000);
  await expect(run).not.toContainText("No run yet");
  await expect(rows.getByRole("listitem")).toHaveCount(5);
});

test("a refused Run now does not hide the report the first read brought, even when that read answers late", async ({ page }) => {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  await expect(run.getByRole("list", { name: "Inbox run mails" }).getByRole("listitem")).toHaveCount(5);

  await page.reload();
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: /^Mail/ }).click();
  const mail = page.getByRole("region", { name: "Mail" });
  await answerNextLate(page, "**/mail/runs/latest", 1500, 2); // the reads on mount (two in dev) answer late
  await page.route("**/mail/runs", (route) =>
    route.request().method() === "POST"
      ? route.fulfill({ status: 409, contentType: "application/json", body: JSON.stringify({ code: "mail-run-running" }) })
      : route.continue(),
  );
  await mail.getByRole("tab", { name: "Inbox run" }).first().click();
  const view = mail.getByRole("region", { name: "Inbox run" });
  await view.getByRole("button", { name: "Run now" }).click();
  await expect(view.getByRole("alert")).toContainText("A run is going");

  await page.waitForTimeout(2000); // the late reads have answered
  await expect(view).not.toContainText("No run yet");
  await expect(view.getByRole("list", { name: "Inbox run mails" }).getByRole("listitem")).toHaveCount(5);
});

test("a Run now answer that a Keep made out of date is read again, and the run's results show when it ends", async ({ page }) => {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  await expect(rows.getByRole("listitem")).toHaveCount(5);

  // The second Run now reaches the server late, as when the inbox is long to page.
  let held = true;
  await page.route("**/mail/runs", async (route) => {
    if (route.request().method() === "POST" && held) {
      held = false;
      await new Promise((resolve) => setTimeout(resolve, 1500));
    }
    await route.continue();
  });
  await run.getByRole("button", { name: "Run now" }).click();
  await rows.getByRole("listitem").filter({ hasText: "Viewing on Thursday" }).getByRole("button", { name: "Keep" }).click();

  await expect(run).toContainText("Run finished", { timeout: 9000 });
});

test("a poll read that a Keep made out of date does not stop the polling", async ({ page }) => {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  await expect(rows.getByRole("listitem")).toHaveCount(5);

  await page.request.post("/__dev/backend/mail-run-hold");
  await run.getByRole("button", { name: "Run now" }).click();
  await expect(run).toContainText("Reading your inbox");
  // The first poll reaches the server only after the run ended; the Keep is answered while the run still goes.
  let held = true;
  await page.route("**/mail/runs/latest", async (route) => {
    if (held) {
      held = false;
      await new Promise((resolve) => setTimeout(resolve, 3000));
    }
    await route.continue();
  });
  await page.waitForRequest((request) => request.url().endsWith("/mail/runs/latest"));
  await rows.getByRole("listitem").filter({ hasText: "Viewing on Thursday" }).getByRole("button", { name: "Keep" }).click();
  await page.request.post("/__dev/backend/mail-run-release");

  await expect(run).toContainText("Run finished", { timeout: 12000 });
});

test("Apply makes the ticked Tasks first and asks the Archive its own Approval; a denied archive leaves the Tasks, and Undo all removes them", async ({
  page,
}) => {
  await page.request.post("/__dev/backend/tasks-reset");
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  const passport = rows.getByRole("listitem").filter({ hasText: "new passport" });
  await expect(passport.getByRole("form", { name: "Apply Proposals" })).toBeVisible();

  // The user changes the title and the due day before Apply.
  await passport.getByRole("textbox", { name: "Task title" }).fill("Find the old passport");
  await passport.getByLabel("Task due day").fill("2026-10-05");
  await passport.getByRole("button", { name: "Apply", exact: true }).click();

  // The Tasks exist before the Approval is answered.
  const approval = passport.getByRole("region", { name: "Approval request" });
  await expect(approval).toBeVisible();
  const made = (await (await page.request.get("/tasks")).json()) as { title: string; description: string; due?: string }[];
  expect(made.map((task) => task.title).sort()).toEqual(["Find the old passport", "Waiting for Passport office"]);
  expect(made.every((task) => task.description === "#/mail/m2")).toBe(true);
  expect(made.find((task) => task.title === "Find the old passport")?.due).toBe("2026-10-05");

  await approval.getByRole("button", { name: "Deny" }).click();
  await expect(passport).toContainText("Applied");
  await expect(passport).toContainText("Made Waiting for, Task");
  await expect(passport.getByRole("button", { name: "Archive", exact: true })).toBeVisible();
  // Report spam would replace the Undo all of the Tasks (ADR 0078).
  await expect(passport.getByRole("button", { name: "Report spam" })).toHaveCount(0);

  await passport.getByRole("button", { name: "Undo all" }).click();
  await expect(passport).not.toContainText("Applied");
  await expect(passport.getByRole("form", { name: "Apply Proposals" })).toBeVisible();
  expect(await (await page.request.get("/tasks")).json()).toEqual([]);
});

test("Undo all of an applied and archived mail asks the Approval of the unarchive and then removes the Task", async ({ page }) => {
  await page.request.post("/__dev/backend/tasks-reset");
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  const passport = rows.getByRole("listitem").filter({ hasText: "new passport" });
  await passport.getByRole("checkbox", { name: "Waiting for" }).uncheck();

  await passport.getByRole("button", { name: "Apply", exact: true }).click();
  await passport.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();
  await expect(passport).toContainText("Archived");
  expect(((await (await page.request.get("/tasks")).json()) as unknown[]).length).toBe(1);

  await passport.getByRole("button", { name: "Undo all" }).click();
  await passport.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();

  await expect(passport.getByRole("button", { name: "Undo all" })).toHaveCount(0);
  await expect(passport).not.toContainText("Archived");
  expect(await (await page.request.get("/tasks")).json()).toEqual([]);
});

test("a row with Tasks shows Archive once, flags a blank title, and the focus goes to the next open row after Apply", async ({ page }) => {
  await page.request.post("/__dev/backend/tasks-reset");
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  const passport = rows.getByRole("listitem").filter({ hasText: "new passport" });
  const current = rows.locator("[aria-current=true]");
  await expect(passport.getByRole("form", { name: "Apply Proposals" })).toBeVisible();

  // Archive is the checkbox of the form; the panel does not offer the button as well.
  await expect(passport.getByRole("checkbox", { name: "Archive" })).toBeVisible();
  await expect(passport.getByRole("button", { name: "Archive", exact: true })).toHaveCount(0);

  const title = passport.getByRole("textbox", { name: "Task title" });
  await title.fill("");
  await expect(title).toHaveAttribute("aria-invalid", "true");
  await expect(passport).toContainText("Give each ticked Task a title.");
  await expect(passport.getByRole("button", { name: "Apply", exact: true })).toHaveAttribute("aria-disabled", "true");
  await title.fill("Find the old passport");
  await expect(title).not.toHaveAttribute("aria-invalid", "true");

  await passport.getByRole("checkbox", { name: "Archive" }).uncheck();
  await passport.getByRole("button", { name: "Apply", exact: true }).click();

  await expect(passport).toContainText("Applied");
  await expect(current).toContainText("Viewing on Thursday");
});

test("e on a row with a ticked Task applies the Tasks first and then asks the Archive; a denied archive says the Tasks were made", async ({
  page,
}) => {
  await page.request.post("/__dev/backend/tasks-reset");
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  const passport = rows.getByRole("listitem").filter({ hasText: "new passport" });
  const current = rows.locator("[aria-current=true]");
  await expect(passport.getByRole("form", { name: "Apply Proposals" })).toBeVisible();
  for (const name of ["Newsletter", "Book club", "new passport"]) {
    await page.keyboard.press("j");
    await expect(current).toContainText(name);
  }

  await page.keyboard.press("e");

  const approval = passport.getByRole("region", { name: "Approval request" });
  await expect(approval).toBeVisible();
  expect(((await (await page.request.get("/tasks")).json()) as unknown[]).length).toBe(2);
  await approval.getByRole("button", { name: "Deny" }).click();
  await expect(passport).toContainText("The Tasks were made. The mail stays in the inbox.");
});

test("a failed Apply says that no Task was kept and reads the report again", async ({ page }) => {
  await page.request.post("/__dev/backend/tasks-reset");
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  const passport = rows.getByRole("listitem").filter({ hasText: "new passport" });
  await expect(passport.getByRole("form", { name: "Apply Proposals" })).toBeVisible();
  await page.route("**/mail/runs/mails/m2/apply", (route) =>
    route.fulfill({ status: 500, contentType: "application/json", body: JSON.stringify({ code: "mail-run-apply-failed" }) }),
  );
  let reads = 0;
  page.on("request", (request) => {
    if (request.url().endsWith("/mail/runs/latest")) reads++;
  });

  await passport.getByRole("button", { name: "Apply", exact: true }).click();

  await expect(passport.getByRole("alert")).toContainText("none was kept");
  await expect.poll(() => reads).toBeGreaterThan(0);
});

/** The passport row (Task, Waiting-for and Archive) of a fresh run, and the row with the keys' focus. */
async function passportRow(page: Page) {
  await page.request.post("/__dev/backend/tasks-reset");
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  const passport = rows.getByRole("listitem").filter({ hasText: "new passport" });
  await expect(passport.getByRole("form", { name: "Apply Proposals" })).toBeVisible();
  return { passport, current: rows.locator("[aria-current=true]") };
}

async function focusPassportWithKeys(page: Page, current: Locator) {
  for (const name of ["Newsletter", "Book club", "new passport"]) {
    await page.keyboard.press("j");
    await expect(current).toContainText(name);
  }
}

test("e pressed again while Apply is out does not archive ahead of the Tasks", async ({ page }) => {
  const { passport, current } = await passportRow(page);
  await focusPassportWithKeys(page, current);
  await answerNextLate(page, "**/mail/runs/mails/m2/apply", 1500);

  await page.keyboard.press("e");
  await page.keyboard.press("e");

  await page.waitForTimeout(600);
  await expect(passport.getByRole("region", { name: "Approval request" })).toHaveCount(0);
  await expect(passport.getByRole("region", { name: "Approval request" })).toBeVisible({ timeout: 5000 });
  expect(((await (await page.request.get("/tasks")).json()) as unknown[]).length).toBe(2);
});

test("the note about a denied archive is announced and is gone once Undo all removed the Tasks", async ({ page }) => {
  const { passport, current } = await passportRow(page);
  await focusPassportWithKeys(page, current);
  await page.keyboard.press("e");
  await passport.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Deny" }).click();
  const note = passport.getByRole("status").filter({ hasText: "The Tasks were made. The mail stays in the inbox." });
  await expect(note).toBeVisible();

  await passport.getByRole("button", { name: "Undo all" }).click();

  await expect(passport.getByRole("form", { name: "Apply Proposals" })).toBeVisible();
  await expect(note).toHaveCount(0);
});

test("after Undo all by the keyboard the focus stays on the row", async ({ page }) => {
  const { passport, current } = await passportRow(page);
  await focusPassportWithKeys(page, current);
  await page.keyboard.press("e");
  await passport.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Deny" }).click();
  await expect(passport.getByRole("status").filter({ hasText: "Denied." })).toBeVisible();
  await passport.getByRole("button", { name: "Undo all" }).focus();

  await page.keyboard.press("Enter");

  await expect(passport.getByRole("form", { name: "Apply Proposals" })).toBeVisible();
  await expect(passport).toBeFocused();
});

test("after Undo all by the mouse the row is the row the keys act on", async ({ page }) => {
  const { passport, current } = await passportRow(page);
  await passport.getByRole("checkbox", { name: "Archive" }).uncheck();
  await passport.getByRole("button", { name: "Apply", exact: true }).click();
  await expect(passport).toContainText("Applied");
  await expect(current).not.toContainText("new passport");

  await passport.getByRole("button", { name: "Undo all" }).click();

  await expect(passport.getByRole("form", { name: "Apply Proposals" })).toBeVisible();
  await expect(current).toContainText("new passport");
});

test("Undo all is not offered while the Archive of the same Apply asks its Approval", async ({ page }) => {
  const { passport } = await passportRow(page);
  await passport.getByRole("button", { name: "Apply", exact: true }).click();
  const approval = passport.getByRole("region", { name: "Approval request" });
  await expect(approval).toBeVisible();
  await expect(passport.getByRole("button", { name: "Undo all" })).toHaveCount(0);

  await approval.getByRole("button", { name: "Deny" }).click();

  await expect(passport.getByRole("button", { name: "Undo all" })).toBeVisible();
});

test("Undo all of a Task in an archived Project says to bring the Project back", async ({ page }) => {
  const { passport } = await passportRow(page);
  await passport.getByRole("checkbox", { name: "Archive" }).uncheck();
  await passport.getByRole("button", { name: "Apply", exact: true }).click();
  await expect(passport).toContainText("Applied");
  await page.route("**/mail/runs/mails/m2/undo", (route) =>
    route.fulfill({ status: 409, contentType: "application/json", body: JSON.stringify({ code: "mail-run-undo-archived" }) }),
  );

  await passport.getByRole("button", { name: "Undo all" }).click();

  await expect(passport.getByRole("alert")).toContainText("Bring the Project back");
});

// Report spam (ADR 0078): a button act that offers once and deny only, for a flagged and an unflagged mail alike.
test("Report spam on a flagged and on an unflagged row asks with once and deny only, says 30 days, closes the row and offers Undo", async ({
  page,
}) => {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  await expect(rows.getByRole("listitem")).toHaveCount(5);

  for (const [title, after] of [
    ["Newsletter", "4 open"],
    ["Viewing on Thursday", "3 open"],
  ] as const) {
    const row = rows.getByRole("listitem").filter({ hasText: title });
    await row.getByRole("button", { name: "Report spam" }).click();
    const approval = row.getByRole("region", { name: "Approval request" });
    await expect(approval).toContainText("report_spam");
    await expect(approval).toContainText("Gmail deletes mail in Spam after 30 days.");
    await expect(approval).toContainText("Always allow is not offered for this act.");
    await expect(approval.getByRole("button", { name: "Always allow" })).toHaveCount(0);
    await expect(approval.getByRole("button", { name: "Allow once" })).toBeVisible();
    await approval.getByRole("button", { name: "Allow once" }).click();
    await expect(row).toContainText("Reported as spam");
    await expect(run).toContainText(after);
    await expect(row.getByRole("button", { name: "Report spam" })).toHaveCount(0);
  }

  const newsletter = rows.getByRole("listitem").filter({ hasText: "Newsletter" });
  await newsletter.getByRole("button", { name: "Undo" }).click();
  await newsletter.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();
  await expect(newsletter).not.toContainText("Reported as spam");
  await expect(newsletter.getByRole("button", { name: "Report spam" })).toBeVisible();
});

test("Deny on Report spam leaves the row open, and the toast after Report spam offers Undo", async ({ page }) => {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  await expect(rows.getByRole("listitem")).toHaveCount(5);
  const anna = rows.getByRole("listitem").filter({ hasText: "Viewing on Thursday" });

  await anna.getByRole("button", { name: "Report spam" }).click();
  await anna.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Deny" }).click();
  await expect(anna).not.toContainText("Reported as spam");
  await expect(run).toContainText("5 open");

  await anna.getByRole("button", { name: "Report spam" }).click();
  await anna.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();
  const toast = run.getByRole("status").filter({ hasText: "Reported as spam." });
  await toast.getByRole("button", { name: "Undo" }).click();
  const undo = anna.getByRole("region", { name: "Approval request" });
  await expect(undo).toContainText("unreport_spam");
  await undo.getByRole("button", { name: "Allow once" }).click();
  await expect(anna).not.toContainText("Reported as spam");
});

test("a flagged mail proposes Archive or Report spam, and a kept row offers Report spam but no Archive, an archived row neither", async ({
  page,
}) => {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  await expect(rows.getByRole("listitem")).toHaveCount(5);
  await expect(rows.getByRole("listitem").filter({ hasText: "Newsletter" })).toContainText("Archive or Report spam");
  await expect(rows.getByRole("listitem").filter({ hasText: "new passport" })).not.toContainText("Report spam.");

  const anna = rows.getByRole("listitem").filter({ hasText: "Viewing on Thursday" });
  await anna.getByRole("button", { name: "Keep" }).click();
  await expect(anna).toContainText("Kept");
  await expect(anna.getByRole("button", { name: "Archive", exact: true })).toHaveCount(0);
  await anna.getByRole("button", { name: "Report spam" }).click();
  await anna.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();
  await expect(anna).toContainText("Reported as spam");

  const newsletter = rows.getByRole("listitem").filter({ hasText: "Newsletter" });
  await newsletter.getByRole("button", { name: "Archive", exact: true }).click();
  await newsletter.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();
  await expect(newsletter).toContainText("Archived");
  await expect(newsletter.getByRole("button", { name: "Report spam" })).toHaveCount(0);
});

test("Not spam on a row whose mail already left Spam says nothing was changed and asks no Approval", async ({ page }) => {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  await expect(rows.getByRole("listitem")).toHaveCount(5);
  const anna = rows.getByRole("listitem").filter({ hasText: "Viewing on Thursday" });
  await anna.getByRole("button", { name: "Report spam" }).click();
  await anna.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();
  await expect(anna).toContainText("Reported as spam");
  // The mail leaves Spam elsewhere, for example in Gmail; the open report does not know yet.
  await page.request.post("/mail/m1/unspam", { data: { choice: "ONCE" } });

  await anna.getByRole("button", { name: "Undo" }).click();

  await expect(anna.getByRole("alert")).toContainText("Nothing was changed: the mail is not in Spam.");
  await expect(anna.getByRole("region", { name: "Approval request" })).toHaveCount(0);
  await expect(anna.getByRole("button", { name: "Retry" })).toHaveCount(0);
});

test("a mail in Spam shows Not spam in the reading pane, and Not spam moves it back to the inbox", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: /^Mail/ }).click();
  const mail = page.getByRole("region", { name: "Mail" });
  await mail.getByRole("searchbox", { name: "Search mail" }).fill("in:spam");
  await page.keyboard.press("Enter");
  await mail.getByRole("button", { name: /You won a prize/ }).click();
  const pane = page.getByRole("article", { name: "Message" });

  await expect(pane.getByRole("button", { name: "Archive", exact: true })).toHaveCount(0);
  await expect(pane.getByRole("button", { name: "Report spam" })).toHaveCount(0);
  await pane.getByRole("button", { name: "Not spam" }).click();
  const approval = pane.getByRole("region", { name: "Approval request" });
  await expect(approval).toContainText("unreport_spam");
  await expect(approval.getByRole("button", { name: "Always allow" })).toHaveCount(0);
  await approval.getByRole("button", { name: "Allow once" }).click();

  await expect(pane.getByRole("status").filter({ hasText: "Back in the inbox." })).toBeVisible();
  await expect(pane.getByRole("button", { name: "Archive", exact: true }).first()).toBeVisible();
});

test("a mail with an unsubscribe link shows its host and opens the link in a new window; no other row offers it, and the app asks the backend for nothing", async ({
  page,
  context,
}) => {
  await context.route("https://lists.example.org/**", (route) => route.fulfill({ body: "unsubscribed" }));
  const backendCalls: string[] = [];
  page.on("request", (request) => {
    if (/unsubscribe/i.test(request.url()) && !request.url().startsWith("https://lists.example.org/")) backendCalls.push(request.url());
  });
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  await expect(rows.getByRole("listitem")).toHaveCount(5);

  const anna = rows.getByRole("listitem").filter({ hasText: "Viewing on Thursday" });
  await expect(anna).toContainText("Unsubscribe · opens lists.example.org in your browser");
  const link = anna.getByRole("link", { name: "Unsubscribe" });
  await expect(link).toHaveAttribute("href", "https://lists.example.org/unsubscribe?u=42");
  await expect(link).toHaveAttribute("target", "_blank");
  await expect(link).toHaveAttribute("rel", "noopener noreferrer");
  await expect(rows.getByRole("link", { name: "Unsubscribe" })).toHaveCount(1);

  const popup = context.waitForEvent("page");
  await link.click();
  expect((await popup).url()).toBe("https://lists.example.org/unsubscribe?u=42");
  expect(backendCalls).toEqual([]);

  // The link stays on a kept row, as the line about it does.
  await anna.getByRole("button", { name: "Keep" }).click();
  await expect(anna).toContainText("Kept");
  await expect(anna.getByRole("link", { name: "Unsubscribe" })).toHaveAttribute("href", "https://lists.example.org/unsubscribe?u=42");

  await anna.getByRole("button", { name: "Report spam" }).click();
  await anna.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();
  await expect(anna).toContainText("Reported as spam");
  await expect(anna.getByRole("link", { name: "Unsubscribe" })).toHaveCount(0);
});

test("a Reply row shows the draft read-only with Archive unticked; Apply opens the mail on its saved draft, and Undo all removes it", async ({ page }) => {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  const anna = rows.getByRole("listitem").filter({ hasText: "Viewing on Thursday" });
  const form = anna.getByRole("form", { name: "Apply Proposals" });
  await expect(form.getByLabel("Draft text")).toContainText("Yes, Thursday works for me.");
  await expect(form.getByRole("checkbox", { name: "Reply draft" })).toBeChecked();
  await expect(form.getByRole("checkbox", { name: "Archive" })).not.toBeChecked();
  // The mail is open in the reading pane already: Apply must not move on to the next mail.
  await anna.getByRole("button", { name: /Viewing on Thursday/ }).click();
  await expect(page.getByRole("heading", { name: "Viewing on Thursday" })).toBeVisible();

  await anna.getByRole("button", { name: "Apply", exact: true }).click();

  await expect(anna).toContainText("Made Reply draft");
  // Nothing is left to apply, and the Archive of the row is not in a form: its panel button and key work.
  await expect(anna.getByRole("form", { name: "Apply Proposals" })).toHaveCount(0);
  await expect(anna.getByRole("button", { name: "Archive", exact: true })).toBeVisible();
  // The reading pane is on Anna's mail, with the draft in the editor and in view.
  const editor = page.getByRole("textbox", { name: "Draft", exact: true });
  await expect(editor).toHaveValue(/Yes, Thursday works for me\./);
  await expect(editor).toBeInViewport();
  expect(((await (await page.request.get("/mail/drafts")).json()) as { messages: { id: string }[] }).messages.map((m) => m.id)).toContain("m1");

  await anna.getByRole("button", { name: "Undo all" }).click();
  await expect(anna.getByRole("form", { name: "Apply Proposals" })).toBeVisible();
  expect(((await (await page.request.get("/mail/drafts")).json()) as { messages: { id: string }[] }).messages.map((m) => m.id)).not.toContain("m1");
});

test("at the draft cap Apply refuses the whole set, deletes nothing and links to Draft replies", async ({ page }) => {
  await page.request.put("/harness", { data: { mailAssist: { draft: { cap: 0, ttlDays: 60 } } } });
  try {
    const run = await openRunView(page);
    await run.getByRole("button", { name: "Run now" }).click();
    const rows = run.getByRole("list", { name: "Inbox run mails" });
    const anna = rows.getByRole("listitem").filter({ hasText: "Viewing on Thursday" });

    await anna.getByRole("button", { name: "Apply", exact: true }).click();

    await expect(anna.getByRole("alert")).toContainText("Nothing was made: the drafts are at their cap");
    await expect(anna.getByRole("form", { name: "Apply Proposals" })).toBeVisible();
    await anna.getByRole("button", { name: "Open Draft replies" }).click();
    await expect(page.getByRole("tab", { name: "Draft replies" }).first()).toHaveAttribute("aria-selected", "true");
  } finally {
    await page.request.put("/harness", { data: { mailAssist: { draft: { cap: 100, ttlDays: 60 } } } });
  }
});

test.describe("on a phone", () => {
  // A short screen, so the editor under the mail is below the fold unless the pane scrolls to it.
  test.use({ viewport: { width: 390, height: 560 } });

  test("Apply of a Reply scrolls the pane to the saved draft once; opening the mail later does not scroll again", async ({ page }) => {
    await page.goto("/");
    await page.getByRole("banner").getByRole("button", { name: "Sessions" }).click();
    await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: /^Mail/ }).click();
    const mail = page.getByRole("region", { name: "Mail" });
    await mail.getByRole("tab", { name: "Inbox run" }).first().click();
    const run = mail.getByRole("region", { name: "Inbox run" });
    await run.getByRole("button", { name: "Run now" }).click();
    const rows = run.getByRole("list", { name: "Inbox run mails" });
    const anna = rows.getByRole("listitem").filter({ hasText: "Viewing on Thursday" });
    const editor = page.getByRole("textbox", { name: "Draft", exact: true });

    await anna.getByRole("button", { name: "Apply", exact: true }).click();

    // The editor is below the fold: only the scroll brings it into view.
    await expect(editor).toHaveValue(/Yes, Thursday works for me\./);
    await expect(editor).toBeInViewport();

    // Another mail, then this one again from the list: a plain open, with no scroll to the draft.
    await page.getByRole("button", { name: "Back to Inbox run" }).click();
    await rows.getByRole("listitem").filter({ hasText: "new passport" }).getByRole("button", { name: /passport/ }).click();
    await page.getByRole("button", { name: "Back to Inbox run" }).click();
    await anna.getByRole("button", { name: /Viewing on Thursday/ }).click();
    await expect(page.getByRole("article", { name: "Message" }).getByRole("heading", { level: 2 })).toContainText("Viewing");
    await expect(editor).toHaveValue(/Yes, Thursday works for me\./);
    await expect(editor).not.toBeInViewport();
  });
});

test("the reading pane drops the draft Undo all deleted, and after a refused Apply shows the mail without it", async ({ page }) => {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  const anna = rows.getByRole("listitem").filter({ hasText: "Viewing on Thursday" });
  const editor = page.getByRole("textbox", { name: "Draft", exact: true });
  const pane = page.getByRole("article", { name: "Message" });

  await anna.getByRole("button", { name: "Apply", exact: true }).click();
  await expect(editor).toHaveValue(/Yes, Thursday works for me\./);
  await expect(pane).toContainText("Kept until");

  await anna.getByRole("button", { name: "Undo all" }).click();
  await expect(anna.getByRole("form", { name: "Apply Proposals" })).toBeVisible();
  // The draft is gone from the store, so the pane shows the mail with an empty editor: a Save there is a new draft.
  await expect(editor).toHaveValue("");
  await expect(pane).not.toContainText("Kept until");

  await page.request.put("/harness", { data: { mailAssist: { draft: { cap: 0, ttlDays: 60 } } } });
  try {
    await anna.getByRole("button", { name: "Apply", exact: true }).click();
    await expect(anna.getByRole("alert")).toContainText("Nothing was made");
    await expect(editor).toHaveValue("");
    await expect(pane).not.toContainText("Kept until");
  } finally {
    await page.request.put("/harness", { data: { mailAssist: { draft: { cap: 100, ttlDays: 60 } } } });
  }
});

test.describe("on a laptop screen", () => {
  // Short enough that Apply scrolls the pane down to the saved draft.
  test.use({ viewport: { width: 1440, height: 900 } });

  test("after Undo all the pane is back at its top, with the Keep and Next bar in view", async ({ page }) => {
    const run = await openRunView(page);
    await run.getByRole("button", { name: "Run now" }).click();
    const rows = run.getByRole("list", { name: "Inbox run mails" });
    const anna = rows.getByRole("listitem").filter({ hasText: "Viewing on Thursday" });
    const pane = page.getByRole("article", { name: "Message" });

    await anna.getByRole("button", { name: "Apply", exact: true }).click();
    await expect(pane).toContainText("Kept until");
    await anna.getByRole("button", { name: "Undo all" }).click();

    await expect(anna.getByRole("form", { name: "Apply Proposals" })).toBeVisible();
    await expect(page.getByRole("group", { name: "Run row" })).toBeInViewport();
  });
});

test("a mail opened while Undo all is out shows no draft once Undo all is done", async ({ page }) => {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  const anna = rows.getByRole("listitem").filter({ hasText: "Viewing on Thursday" });
  const editor = page.getByRole("textbox", { name: "Draft", exact: true });
  await anna.getByRole("button", { name: "Apply", exact: true }).click();
  await expect(editor).toHaveValue(/Yes, Thursday works for me\./);
  // Another mail is in the pane when Undo all is clicked; the undo itself is sent late.
  await rows.getByRole("listitem").filter({ hasText: "new passport" }).getByRole("button", { name: /passport/ }).click();
  await expect(page.getByRole("article", { name: "Message" }).getByRole("heading", { level: 2 })).toContainText("passport");
  let release!: () => void;
  const held = new Promise<void>((resolve) => (release = resolve));
  await page.route("**/mail/runs/mails/*/undo", async (route) => {
    await held;
    await route.continue();
  });

  await anna.getByRole("button", { name: "Undo all" }).click();
  await anna.getByRole("button", { name: /Viewing on Thursday/ }).click();
  await expect(editor).toHaveValue(/Yes, Thursday works for me\./);
  release();

  await expect(anna.getByRole("form", { name: "Apply Proposals" })).toBeVisible();
  await expect(editor).toHaveValue("");
});

// Inform (ADR 0081): text from the stored summary into a Vault note the run picks, on the Vault's own Approval.

const KERKSTRAAT = "# Kerkstraat\n\nThe flat we look at.\n";

async function vaultNotes(page: Page): Promise<Record<string, string>> {
  return (await (await page.request.get("/__dev/backend/vault-notes")).json()) as Record<string, string>;
}

async function viewingRow(page: Page) {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  const viewing = rows.getByRole("listitem").filter({ hasText: "Inspection report" });
  await expect(viewing.getByRole("textbox", { name: "Inform note" })).toHaveValue("Projects/Kerkstraat.md");
  return { run, viewing };
}

test("Inform shows the note and the text, the user changes the text, nothing is written before Allow once, and Undo all takes only that text out under an Approval", async ({
  page,
}) => {
  const { viewing } = await viewingRow(page);
  await expect(viewing.getByRole("textbox", { name: "Inform text" })).toHaveValue(/Harm confirms the inspection/);
  await viewing.getByRole("textbox", { name: "Inform text" }).fill("Viewing is on Thursday at 14:00.");
  await viewing.getByRole("checkbox", { name: "Archive" }).uncheck();

  await viewing.getByRole("button", { name: "Apply", exact: true }).click();

  const approval = viewing.getByRole("region", { name: "Approval request" });
  await expect(approval).toContainText("vault");
  await expect(approval.getByLabel("Arguments sent")).toContainText("Viewing is on Thursday at 14:00.");
  await expect(approval.getByRole("button", { name: "Allow always" })).toHaveCount(0);
  expect((await vaultNotes(page))["Projects/Kerkstraat.md"]).toBe(KERKSTRAAT);

  await approval.getByRole("button", { name: "Allow once" }).click();
  await expect(viewing).toContainText("Applied");
  await expect(viewing).toContainText("Made Inform in Projects/Kerkstraat.md");
  expect((await vaultNotes(page))["Projects/Kerkstraat.md"]).toBe(`${KERKSTRAAT}\nViewing is on Thursday at 14:00.\n`);

  // The user wrote in the note meanwhile: Undo all takes out only what Inform wrote.
  await page.request.post("/__dev/backend/vault-notes-append", { data: "My own line.\n" });
  await viewing.getByRole("button", { name: "Undo all" }).click();
  await expect(approval).toBeVisible();
  await expect(approval.getByLabel("Arguments sent")).toContainText("Viewing is on Thursday at 14:00.");
  await approval.getByRole("button", { name: "Allow once" }).click();
  await expect(viewing).not.toContainText("Applied");
  expect((await vaultNotes(page))["Projects/Kerkstraat.md"]).toBe(`${KERKSTRAAT}My own line.\n`);
});

test("a denied Inform writes nothing and sends no Archive, and a new note name makes a new note", async ({ page }) => {
  const { viewing } = await viewingRow(page);
  await viewing.getByRole("button", { name: "Apply", exact: true }).click();
  await viewing.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Deny" }).click();

  await expect(viewing.getByRole("form", { name: "Apply Proposals" })).toBeVisible();
  await expect(viewing.getByRole("alert")).toContainText("Inform was denied");
  await expect(viewing).not.toContainText("Applied");
  await expect(viewing.getByRole("region", { name: "Approval request" })).toHaveCount(0);
  expect(await vaultNotes(page)).toEqual({ "Projects/Kerkstraat.md": KERKSTRAAT });

  await viewing.getByRole("textbox", { name: "Inform note" }).fill("Journal/Viewings");
  await viewing.getByRole("checkbox", { name: "Archive" }).uncheck();
  await viewing.getByRole("button", { name: "Apply", exact: true }).click();
  const approval = viewing.getByRole("region", { name: "Approval request" });
  await expect(approval).toContainText("write");
  await approval.getByRole("button", { name: "Allow once" }).click();
  await expect(viewing).toContainText("Made Inform");
  expect(Object.keys(await vaultNotes(page)).sort()).toEqual(["Journal/Viewings.md", "Projects/Kerkstraat.md"]);

  await viewing.getByRole("button", { name: "Undo all" }).click();
  await approval.getByRole("button", { name: "Allow once" }).click();
  await expect(viewing).not.toContainText("Applied");
  expect(Object.keys(await vaultNotes(page))).toEqual(["Projects/Kerkstraat.md"]);
});

test("Inform and Archive apply as a set: the Vault asks first, then the mailbox", async ({ page }) => {
  const { viewing } = await viewingRow(page);
  await viewing.getByRole("button", { name: "Apply", exact: true }).click();

  const approval = viewing.getByRole("region", { name: "Approval request" });
  await expect(approval).toContainText("vault");
  await approval.getByRole("button", { name: "Allow once" }).click();
  await expect(approval).toContainText("gmail");
  expect((await vaultNotes(page))["Projects/Kerkstraat.md"]).toContain("Harm confirms the inspection");
  await approval.getByRole("button", { name: "Allow once" }).click();
  await expect(viewing).toContainText("Archived");
});

test("the Approval says what Inform does, the note fits its text, and Undo all of an archived row explains its two Approvals", async ({ page }) => {
  const { viewing } = await viewingRow(page);
  await expect(viewing.getByRole("textbox", { name: "Inform text" })).toHaveAttribute("rows", /^([5-9]|1[0-6])$/);
  await viewing.getByRole("button", { name: "Apply", exact: true }).click();
  const approval = viewing.getByRole("region", { name: "Approval request" });
  await expect(approval.getByLabel("Arguments sent")).toContainText("Adds the text to the end of the note");
  await approval.getByRole("button", { name: "Allow once" }).click();
  await approval.getByRole("button", { name: "Allow once" }).click();
  await expect(viewing).toContainText("Archived");
  await expect(viewing).toContainText("Undo all asks two Approvals");
});

test("Undo all says the text stays when the user changed it, and goes on", async ({ page }) => {
  const { viewing } = await viewingRow(page);
  await viewing.getByRole("checkbox", { name: "Archive" }).uncheck();
  await viewing.getByRole("button", { name: "Apply", exact: true }).click();
  await viewing.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();
  await expect(viewing).toContainText("Made Inform");
  await page.request.post("/__dev/backend/vault-notes-set", { data: "# Kerkstraat\n\nMy own words now.\n" });

  const undone = page.waitForRequest((request) => request.url().endsWith("/mail/runs/mails/m6/undo"));
  await viewing.getByRole("button", { name: "Undo all" }).click();
  await undone; // the Tasks and the Archive are undone after the text stays

  await expect(viewing.getByRole("status").filter({ hasText: "The text stays in" })).toContainText(
    "The text stays in Projects/Kerkstraat.md.",
  );
  await expect(viewing.getByRole("textbox", { name: "Inform note" })).toHaveCount(0);
  await expect(viewing).not.toContainText("Made Inform");
  expect((await vaultNotes(page))["Projects/Kerkstraat.md"]).toBe("# Kerkstraat\n\nMy own words now.\n");
});

test("Undo all says when the note is no longer there, and goes on", async ({ page }) => {
  const { viewing } = await viewingRow(page);
  await viewing.getByRole("checkbox", { name: "Archive" }).uncheck();
  await viewing.getByRole("button", { name: "Apply", exact: true }).click();
  await viewing.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();
  await expect(viewing).toContainText("Made Inform");
  await page.request.post("/__dev/backend/vault-notes-remove");

  await viewing.getByRole("button", { name: "Undo all" }).click();

  await expect(viewing.getByRole("status").filter({ hasText: "no longer there" })).toContainText(
    "Projects/Kerkstraat.md: The note is no longer there. If you moved it, the text is still in it.",
  );
  await expect(viewing).not.toContainText("Made Inform");
});

test("with no Vault in use Undo all undoes the rest now, keeps Inform, and takes the text out once a Vault is back", async ({
  page,
}) => {
  const { viewing } = await viewingRow(page);
  await viewing.getByRole("checkbox", { name: "Archive" }).uncheck();
  await viewing.getByRole("button", { name: "Apply", exact: true }).click();
  await viewing.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();
  await expect(viewing).toContainText("Made Inform");
  await page.request.post("/__dev/backend/vault-off", { data: "off" });
  const undone = page.waitForRequest((request) => request.url().endsWith("/mail/runs/mails/m6/undo"));

  await viewing.getByRole("button", { name: "Undo all" }).click();

  await undone; // the Tasks and the Archive are undone without waiting for the Vault
  await expect(viewing.getByRole("status").filter({ hasText: "No Vault is in use" })).toContainText(
    "the text Inform added to Projects/Kerkstraat.md is still there",
  );
  await expect(viewing).toContainText("Made Inform in Projects/Kerkstraat.md");
  expect((await vaultNotes(page))["Projects/Kerkstraat.md"]).toContain("Harm confirms the inspection");

  await page.request.post("/__dev/backend/vault-off", { data: "on" });
  await viewing.getByRole("button", { name: "Undo all" }).click();
  await viewing.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();
  await expect(viewing).not.toContainText("Made Inform");
  expect((await vaultNotes(page))["Projects/Kerkstraat.md"]).toBe(KERKSTRAAT);
});

async function reopenRun(page: Page) {
  const run = await openRunView(page);
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  return rows.getByRole("listitem").filter({ hasText: "Inspection report" });
}

test("the Approval box wraps the does and text lines instead of cutting them at the right edge", async ({ page }) => {
  const { viewing } = await viewingRow(page);
  await viewing.getByRole("textbox", { name: "Inform text" }).fill(`Viewing ${"is on Thursday at 14:00 and ".repeat(12)}end.`);
  await viewing.getByRole("checkbox", { name: "Archive" }).uncheck();

  await viewing.getByRole("button", { name: "Apply", exact: true }).click();

  const sent = viewing.getByRole("region", { name: "Approval request" }).getByLabel("Arguments sent");
  await expect(sent).toContainText("end.");
  const fits = await sent.evaluate((el) => el.scrollWidth <= el.clientWidth);
  expect(fits).toBe(true);
});

test("after a reload Undo all brings the row back with its form", async ({ page }) => {
  const { viewing } = await viewingRow(page);
  await viewing.getByRole("checkbox", { name: "Archive" }).uncheck();
  await viewing.getByRole("button", { name: "Apply", exact: true }).click();
  await viewing.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();
  await expect(viewing).toContainText("Made Inform");

  const reloaded = await reopenRun(page);
  await expect(reloaded).toContainText("Made Inform in Projects/Kerkstraat.md");
  await reloaded.getByRole("button", { name: "Undo all" }).click();
  await reloaded.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();

  await expect(reloaded.getByRole("textbox", { name: "Inform note" })).toHaveValue("Projects/Kerkstraat.md");
  expect((await vaultNotes(page))["Projects/Kerkstraat.md"]).toBe(KERKSTRAAT);
});

test("after the text stays and a reload, Apply of Inform is refused in plain words", async ({ page }) => {
  const { viewing } = await viewingRow(page);
  await viewing.getByRole("checkbox", { name: "Archive" }).uncheck();
  await viewing.getByRole("button", { name: "Apply", exact: true }).click();
  await viewing.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();
  await expect(viewing).toContainText("Made Inform");
  const current = (await vaultNotes(page))["Projects/Kerkstraat.md"]!;
  await page.request.post("/__dev/backend/vault-notes-set", { data: `${current}${current.slice(KERKSTRAAT.length)}` }); // the text twice: it cannot be taken out
  await viewing.getByRole("button", { name: "Undo all" }).click();
  await expect(viewing.getByRole("status").filter({ hasText: "The text stays in" })).toBeVisible();

  const reloaded = await reopenRun(page);
  await reloaded.getByRole("button", { name: "Apply", exact: true }).click();

  await expect(reloaded.getByRole("alert")).toContainText("Inform was refused");
});

test("Undo all of an archived row asks the unarchive first and then says the text stays", async ({
  page,
}) => {
  const { viewing } = await viewingRow(page);
  await viewing.getByRole("button", { name: "Apply", exact: true }).click();
  const approval = viewing.getByRole("region", { name: "Approval request" });
  await approval.getByRole("button", { name: "Allow once" }).click();
  await approval.getByRole("button", { name: "Allow once" }).click();
  await expect(viewing).toContainText("Archived");
  const current = (await vaultNotes(page))["Projects/Kerkstraat.md"]!;
  await page.request.post("/__dev/backend/vault-notes-set", { data: `${current}${current.slice(KERKSTRAAT.length)}` });

  await viewing.getByRole("button", { name: "Undo all" }).click();
  await approval.getByRole("button", { name: "Allow once" }).click(); // the unarchive
  const stays = viewing.getByRole("status").filter({ hasText: "The text stays in" });
  await expect(stays).toBeVisible();
});
