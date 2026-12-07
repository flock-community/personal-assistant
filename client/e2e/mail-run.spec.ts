import { expect, test, type Page } from "@playwright/test";

// The Run view of the Mail tab (ADR 0074), against the fake backend: Run now, Archive, Keep and Skip.

async function openRunView(page: Page) {
  await page.goto("/");
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: /^Mail/ }).click();
  const mail = page.getByRole("region", { name: "Mail" });
  await mail.getByRole("button", { name: "Inbox run" }).first().click();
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
  await expect(rows.getByRole("listitem")).toHaveCount(4);
  await expect(run).toContainText("4 open");
  await expect(run).toContainText("does not process this mail");

  const spam = rows.getByRole("listitem").filter({ hasText: "Newsletter" });
  await expect(spam.getByRole("button", { name: "Archive", exact: true })).toBeVisible();
  await expect(spam.getByRole("button", { name: "Keep" })).toHaveCount(0);

  const anna = rows.getByRole("listitem").filter({ hasText: "Viewing on Thursday" });
  await anna.getByRole("button", { name: "Keep" }).click();
  await expect(anna).toContainText("Kept");
  await expect(run).toContainText("3 open");

  const sam = rows.getByRole("listitem").filter({ hasText: "Book club" });
  await expect(sam.getByRole("button", { name: "Keep" })).toHaveCount(0);
  await sam.getByRole("button", { name: "Skip" }).click();
  await expect(sam).toContainText("Skipped");

  const passport = rows.getByRole("listitem").filter({ hasText: "new passport" });
  await passport.getByRole("button", { name: "Archive", exact: true }).click();
  await passport.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();
  await expect(passport).toContainText("Archived");
});

test("keys move between open rows, Archive asks first and offers Undo in a toast, and the focus follows to the next open row", async ({
  page,
}) => {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  await expect(rows.getByRole("listitem")).toHaveCount(4);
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
  await expect(run).toContainText("1 open");

  await toast.getByRole("button", { name: "Undo" }).click();
  await spam.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();
  await expect(spam).not.toContainText("Archived");
});

test("a row opened with the mouse is the row the keys act on", async ({ page }) => {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  await expect(rows.getByRole("listitem")).toHaveCount(4);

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
  await expect(rows.getByRole("listitem")).toHaveCount(4);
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
  await expect(rows.getByRole("listitem")).toHaveCount(4);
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
  await expect(rows.getByRole("listitem")).toHaveCount(4);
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
  await expect(rows.getByRole("listitem")).toHaveCount(4);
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
    await expect(rows.getByRole("listitem")).toHaveCount(4);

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
  await expect(rows.getByRole("listitem")).toHaveCount(4);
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
  await expect(rows.getByRole("listitem")).toHaveCount(4);
  const pane = page.getByRole("article", { name: "Message" });

  await rows.getByRole("listitem").filter({ hasText: "new passport" }).getByRole("button", { name: /passport/ }).click();
  await pane.getByRole("button", { name: "Archive", exact: true }).first().click();
  await pane.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();
  await expect(run.getByRole("status").filter({ hasText: "Archived." })).toBeVisible();

  const mail = page.getByRole("region", { name: "Mail" });
  await mail.getByRole("button", { name: "Inbox", exact: true }).first().click();
  await mail.getByRole("button", { name: "Inbox run" }).first().click();

  await expect(mail.getByRole("region", { name: "Inbox run" })).toBeVisible();
  await expect(mail.getByRole("status").filter({ hasText: "Archived." })).toHaveCount(0);
});

test("Undo in the reading pane takes the toast away", async ({ page }) => {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  await expect(rows.getByRole("listitem")).toHaveCount(4);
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
  await expect(rows.getByRole("listitem")).toHaveCount(4);
  const passport = rows.getByRole("listitem").filter({ hasText: "new passport" });
  const pane = page.getByRole("article", { name: "Message" });

  // Keep on Anna reads the report again and opens the passport mail; that answer is taken before the Archive below and
  // arrives after it.
  await rows.getByRole("listitem").filter({ hasText: "Viewing on Thursday" }).getByRole("button", { name: /Viewing/ }).click();
  await answerNextReportLate(page, 3000);
  await page.getByRole("group", { name: "Run row" }).getByRole("button", { name: "Keep" }).click();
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
  await expect(rows.getByRole("listitem")).toHaveCount(4);
  const passport = rows.getByRole("listitem").filter({ hasText: "new passport" });
  const anna = rows.getByRole("listitem").filter({ hasText: "Viewing on Thursday" });

  await answerNextLate(page, "**/mail/runs/mails/*/close", 3000);
  await anna.getByRole("button", { name: "Keep" }).click();
  await passport.getByRole("button", { name: "Archive", exact: true }).click();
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
  await mail.getByRole("button", { name: "Inbox run" }).first().click();
  const run = mail.getByRole("region", { name: "Inbox run" });
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });

  await page.waitForTimeout(2000);
  await expect(run).not.toContainText("No run yet");
  await expect(rows.getByRole("listitem")).toHaveCount(4);
});

test("a refused Run now does not hide the report the first read brought, even when that read answers late", async ({ page }) => {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  await expect(run.getByRole("list", { name: "Inbox run mails" }).getByRole("listitem")).toHaveCount(4);

  await page.reload();
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: /^Mail/ }).click();
  const mail = page.getByRole("region", { name: "Mail" });
  await answerNextLate(page, "**/mail/runs/latest", 1500, 2); // the reads on mount (two in dev) answer late
  await page.route("**/mail/runs", (route) =>
    route.request().method() === "POST"
      ? route.fulfill({ status: 409, contentType: "application/json", body: JSON.stringify({ code: "mail-run-running" }) })
      : route.continue(),
  );
  await mail.getByRole("button", { name: "Inbox run" }).first().click();
  const view = mail.getByRole("region", { name: "Inbox run" });
  await view.getByRole("button", { name: "Run now" }).click();
  await expect(view.getByRole("alert")).toContainText("A run is going");

  await page.waitForTimeout(2000); // the late reads have answered
  await expect(view).not.toContainText("No run yet");
  await expect(view.getByRole("list", { name: "Inbox run mails" }).getByRole("listitem")).toHaveCount(4);
});

test("a Run now answer that a Keep made out of date is read again, and the run's results show when it ends", async ({ page }) => {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  await expect(rows.getByRole("listitem")).toHaveCount(4);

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
  await expect(rows.getByRole("listitem")).toHaveCount(4);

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
