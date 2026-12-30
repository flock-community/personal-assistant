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

/** Opens the mail of a card with Read mail and returns the reading pane inside the card. */
async function readMail(card: Locator) {
  await card.getByRole("button", { name: "Read mail" }).click();
  return card.getByRole("article", { name: "Message" });
}

const ARCHIVE_TOAST = /^Archived .+\.\s*Undo$/;

/** Archives a card that has no form (the Newsletter) by its own Archive button and its Approval. */
async function archiveNewsletter(rows: Locator) {
  const card = rows.getByRole("listitem").filter({ hasText: "Newsletter" });
  await card.getByRole("button", { name: "Archive", exact: true }).click();
  await card.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();
  return card;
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
  const toast = run.getByRole("status").filter({ hasText: ARCHIVE_TOAST });
  await expect(toast.getByRole("button", { name: "Undo" })).toBeVisible();

  await page.keyboard.press("s");
  await expect(rows.getByRole("listitem").filter({ hasText: "Book club" })).toContainText("Skipped");
  await expect(current).toContainText("new passport");
  await page.keyboard.press("l");
  await expect(rows.getByRole("listitem").filter({ hasText: "new passport" })).toContainText("Kept");
  await expect(current).toContainText("Viewing on Thursday");
  await expect(run).toContainText("2 open");
  await expect(toast).toHaveCount(0); // a Skip of another mail closed the toast

  await spam.getByRole("button", { name: "Undo", exact: true }).click();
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

  await readMail(rows.getByRole("listitem").filter({ hasText: "Viewing on Thursday" }));
  await page.keyboard.press("s");

  await expect(rows.getByRole("listitem").filter({ hasText: "Viewing on Thursday" })).toContainText("Skipped");
  await expect(rows.getByRole("listitem").filter({ hasText: "new passport" })).not.toContainText("Skipped");
});

test("Archive on a card whose mail is open archives the row, the card has the Archive button once, and the keys' focus moves on", async ({
  page,
}) => {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  await expect(rows.getByRole("listitem")).toHaveCount(5);
  const newsletter = rows.getByRole("listitem").filter({ hasText: "Newsletter" });
  await readMail(newsletter);

  await expect(newsletter.getByRole("button", { name: "Archive", exact: true })).toHaveCount(1);
  await archiveNewsletter(rows);

  await expect(newsletter).toContainText("Archived");
  await expect(newsletter.getByRole("button", { name: "Archive", exact: true })).toHaveCount(0);
  await expect(newsletter.getByRole("button", { name: "Undo", exact: true })).toBeVisible();
  await expect(rows.locator("[aria-current=true]")).toContainText("Sam");
});

test("Read mail opens the mail in its card, Hide mail closes it, and Keep is on the card", async ({ page }) => {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  await expect(rows.getByRole("listitem")).toHaveCount(5);
  const sam = rows.getByRole("listitem").filter({ hasText: "Book club" });

  await expect(sam.getByRole("button", { name: "Keep" })).toHaveCount(0); // an instructing mail has no Proposal
  const pane = await readMail(sam);
  await expect(pane.getByRole("heading", { level: 2 })).toContainText("Book club");
  await sam.getByRole("button", { name: "Hide mail" }).click();
  await expect(pane).toHaveCount(0);

  await rows.getByRole("listitem").filter({ hasText: "new passport" }).getByRole("button", { name: "Keep" }).click();
  await expect(rows.getByRole("listitem").filter({ hasText: "new passport" })).toContainText("Kept");
});

test("j and k move the focus mark, and Enter and Escape open and close the mail of the card the keys act on", async ({ page }) => {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  await expect(rows.getByRole("listitem")).toHaveCount(5);
  const current = rows.locator("[aria-current=true]");

  await page.keyboard.press("j");
  await expect(current).toContainText("Newsletter");
  await page.keyboard.press("Enter");
  await expect(current.getByRole("article", { name: "Message" })).toContainText("Newsletter");
  await page.keyboard.press("Escape");
  await expect(current.getByRole("article", { name: "Message" })).toHaveCount(0);
  await page.keyboard.press("j");
  await expect(current).toContainText("Book club");
  await page.keyboard.press("k");
  await expect(current).toContainText("Newsletter");
});

test("Archive on a card shows the Undo toast of the Run view, which names the mail", async ({ page }) => {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  await expect(rows.getByRole("listitem")).toHaveCount(5);
  const newsletter = await archiveNewsletter(rows);
  const toast = run.getByRole("status").filter({ hasText: ARCHIVE_TOAST });
  await expect(toast).toContainText("Archived Newsletter.");

  await toast.getByRole("button", { name: "Undo" }).click();
  await newsletter.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();
  await expect(newsletter).not.toContainText("Archived");
});

test.describe("in a narrow window", () => {
  test.use({ viewport: { width: 1000, height: 900 } });

  test("a key act asks its Approval in the card, which is on screen", async ({ page }) => {
    const run = await openRunView(page);
    await run.getByRole("button", { name: "Run now" }).click();
    const rows = run.getByRole("list", { name: "Inbox run mails" });
    await expect(rows.getByRole("listitem")).toHaveCount(5);
    const passport = rows.getByRole("listitem").filter({ hasText: "new passport" });

    await readMail(passport);
    await page.keyboard.press("e");

    await expect(passport.getByRole("region", { name: "Approval request" })).toBeVisible();
  });
});

test("the toast's Undo of an Archive works while the report is still being read", async ({ page }) => {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  await expect(rows.getByRole("listitem")).toHaveCount(5);
  await answerNextReportLate(page, 4000); // the read after the Archive answers late
  const newsletter = await archiveNewsletter(rows);
  const toast = run.getByRole("status").filter({ hasText: ARCHIVE_TOAST });
  await toast.getByRole("button", { name: "Undo" }).click();

  await expect(newsletter.getByRole("region", { name: "Approval request" })).toBeVisible({ timeout: 2000 });
});

test("the Undo toast is gone when the Run view is left and opened again", async ({ page }) => {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  await expect(rows.getByRole("listitem")).toHaveCount(5);
  await archiveNewsletter(rows);
  await expect(run.getByRole("status").filter({ hasText: ARCHIVE_TOAST })).toBeVisible();

  const mail = page.getByRole("region", { name: "Mail" });
  await mail.getByRole("tab", { name: "Inbox", exact: true }).first().click();
  await mail.getByRole("tab", { name: "Inbox run" }).first().click();

  await expect(mail.getByRole("region", { name: "Inbox run" })).toBeVisible();
  await expect(mail.getByRole("status").filter({ hasText: ARCHIVE_TOAST })).toHaveCount(0);
});

test("Undo on the card takes the toast away", async ({ page }) => {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  await expect(rows.getByRole("listitem")).toHaveCount(5);
  const newsletter = await archiveNewsletter(rows);
  await expect(run.getByRole("status").filter({ hasText: ARCHIVE_TOAST })).toBeVisible();

  await newsletter.getByRole("button", { name: "Undo", exact: true }).click();
  await newsletter.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();

  await expect(run.getByRole("status").filter({ hasText: ARCHIVE_TOAST })).toHaveCount(0, { timeout: 3000 });
});

test("a report answer that is older than the last one does not overwrite it", async ({ page }) => {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  await expect(rows.getByRole("listitem")).toHaveCount(5);
  const passport = rows.getByRole("listitem").filter({ hasText: "new passport" });

  // Keep on Anna reads the report again; that answer is taken before the Archive below and
  // arrives after it.
  await answerNextReportLate(page, 3000);
  await rows.getByRole("listitem").filter({ hasText: "Viewing on Thursday" }).getByRole("button", { name: "Keep" }).click();
  await passport.getByRole("checkbox", { name: "Task", exact: true }).uncheck();
  await passport.getByRole("checkbox", { name: "Waiting for" }).uncheck();
  await passport.getByRole("button", { name: "Apply", exact: true }).click();
  await passport.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();
  await expect(passport.getByRole("button", { name: "Undo", exact: true })).toBeVisible();

  await page.waitForTimeout(3600);
  await expect(passport.getByRole("button", { name: "Undo", exact: true })).toBeVisible();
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

/** Holds the answer of every call to `url` until `gate` opens; the server has handled the call by then. */
async function holdAnswer(page: Page, url: string, gate: Promise<void>, method = "POST") {
  await page.route(url, async (route) => {
    if (route.request().method() !== method) return route.continue();
    const response = await route.fetch();
    await gate;
    await route.fulfill({ response });
  });
}

const closeResponse = (page: Page) =>
  page.waitForResponse((response) => /\/mail\/runs\/mails\/[^/]+\/close$/.test(response.url()) && response.request().method() === "POST");

test("a Run now answer that a Keep made out of date is read again, and the run's results show when it ends", async ({ page }) => {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  await expect(rows.getByRole("listitem")).toHaveCount(5);

  // The second Run now reaches the server and is held there; its answer is kept back until the Keep was answered, and
  // the run ended before the Keep: the Keep's answer says no run goes, the Run now answer is older and is dropped.
  await page.request.post("/__dev/backend/mail-run-hold");
  let open!: () => void;
  await holdAnswer(page, "**/mail/runs", new Promise<void>((resolve) => (open = resolve)));
  await run.getByRole("button", { name: "Run now" }).click();
  await page.request.post("/__dev/backend/mail-run-release");
  await expect.poll(async () => ((await (await page.request.get("/mail/runs/latest")).json()) as { running: boolean }).running).toBe(false);
  const kept = closeResponse(page);
  await rows.getByRole("listitem").filter({ hasText: "Viewing on Thursday" }).getByRole("button", { name: "Keep" }).click();
  await kept;
  open();

  await expect(run).toContainText("Run finished. 4 open.");

  // The count in the line follows a later close.
  await rows.getByRole("listitem").filter({ hasText: "Book club" }).getByRole("button", { name: "Skip" }).click();
  await expect(run).toContainText("Run finished. 3 open.");
});

test("a poll read that a Keep made out of date does not stop the polling", async ({ page }) => {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  await expect(rows.getByRole("listitem")).toHaveCount(5);

  await page.request.post("/__dev/backend/mail-run-hold");
  await run.getByRole("button", { name: "Run now" }).click();
  await expect(run).toContainText("Reading your inbox");
  // The first poll is held at the server until the Keep was answered and the run has ended: its answer says no run goes
  // and is older than the Keep's, so it is dropped and the polling must go on.
  let open!: () => void;
  await holdAnswer(page, "**/mail/runs/latest", new Promise<void>((resolve) => (open = resolve)), "GET");
  await page.waitForRequest((request) => request.url().endsWith("/mail/runs/latest"));
  const kept = closeResponse(page);
  await rows.getByRole("listitem").filter({ hasText: "Viewing on Thursday" }).getByRole("button", { name: "Keep" }).click();
  await kept;
  await page.request.post("/__dev/backend/mail-run-release");
  open();

  await expect(run).toContainText("Run finished", { timeout: 12000 });
});

test("a polled run that took nothing says so", async ({ page }) => {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  await expect(rows.getByRole("listitem")).toHaveCount(5);
  const latest = await (await page.request.get("/mail/runs/latest")).json();

  // The run ends with the report it started from: the poll finds the same id, running no more.
  await page.request.post("/__dev/backend/mail-run-hold");
  await run.getByRole("button", { name: "Run now" }).click();
  await expect(run).toContainText("Reading your inbox");
  await page.route("**/mail/runs/latest", (route) => route.fulfill({ json: { ...latest, running: false } }));

  await expect(run).toContainText("No new mail to take.", { timeout: 9000 });
});

test("a Run now refused because a run goes reads the report, and the scheduled run is polled", async ({ page }) => {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  await expect(run.getByRole("list", { name: "Inbox run mails" }).getByRole("listitem")).toHaveCount(5);

  await page.request.post("/__dev/backend/mail-run-hold");
  expect((await page.request.post("/mail/runs")).status()).toBe(202); // a run the view does not know of
  await run.getByRole("button", { name: "Run now" }).click();
  await expect(run.getByRole("alert")).toContainText("A run is going");
  await expect(run).toContainText("Reading your inbox");

  await page.request.post("/__dev/backend/mail-run-release");
  await expect(run).toContainText("Run finished", { timeout: 9000 });
  await expect(run.getByRole("alert")).toHaveCount(0); // "A run is going." is done with once that run ended
});

test("a Keep whose answer is older than the report on screen is followed by a read", async ({ page }) => {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  await expect(rows.getByRole("listitem")).toHaveCount(5);
  const anna = rows.getByRole("listitem").filter({ hasText: "Viewing on Thursday" });

  // The Keep reaches the server after the Skip: the Skip's report does not know of the Keep, the Keep's answer is older.
  let open!: () => void;
  const gate = new Promise<void>((resolve) => (open = resolve));
  let first = true;
  await page.route("**/mail/runs/mails/*/close", async (route) => {
    if (!first) return route.continue();
    first = false;
    await gate;
    await route.continue();
  });
  await anna.getByRole("button", { name: "Keep" }).click();
  const skipped = closeResponse(page);
  await rows.getByRole("listitem").filter({ hasText: "Book club" }).getByRole("button", { name: "Skip" }).click();
  await skipped;
  open();

  await expect(anna).toContainText("Kept");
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
  await expect(passport).toContainText("Made");
  await expect(passport).toContainText("Made Waiting for, Task");
  await expect(passport.getByRole("button", { name: "Archive", exact: true })).toBeVisible();
  // Report spam would replace the Undo all of the Tasks (ADR 0078).
  await expect(passport.getByRole("button", { name: "Report spam" })).toHaveCount(0);

  await passport.getByRole("button", { name: "Undo all" }).click();
  await expect(passport).not.toContainText("Made");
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

  await expect(passport).toContainText("Made");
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
  await expect(passport).toContainText("Made");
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
  await expect(passport).toContainText("Made");
  await page.route("**/mail/runs/mails/m2/undo", (route) =>
    route.fulfill({ status: 409, contentType: "application/json", body: JSON.stringify({ code: "mail-run-undo-archived" }) }),
  );

  await passport.getByRole("button", { name: "Undo all" }).click();

  await expect(passport.getByRole("alert")).toContainText("Bring the Project back");
});

test("Undo all that left a Linked Task says it was not removed and keeps Undo all", async ({ page }) => {
  const { passport } = await passportRow(page);
  await passport.getByRole("checkbox", { name: "Archive" }).uncheck();
  await passport.getByRole("button", { name: "Apply", exact: true }).click();
  await expect(passport).toContainText("Made");
  await page.route("**/mail/runs/mails/m2/undo", (route) =>
    route.fulfill({ status: 409, contentType: "application/json", body: JSON.stringify({ code: "mail-run-undo-linked" }) }),
  );

  await passport.getByRole("button", { name: "Undo all" }).click();

  await expect(passport.getByRole("alert")).toContainText("was not removed");
  await expect(passport.getByRole("button", { name: "Undo all" })).toBeVisible();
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
  const toast = run.getByRole("status").filter({ hasText: /^Reported .+ as spam\.\s*Undo$/ });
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
  await expect(rows.getByRole("listitem").filter({ hasText: "Newsletter" })).toContainText("Archive or report spam");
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
  await expect(pane.getByRole("button", { name: "Archive", exact: true })).toBeVisible();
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
  const link = anna.getByRole("link", { name: "Unsubscribe" });
  await expect(link).toHaveText("Unsubscribe · lists.example.org"); // the host is in the text of the link, where a user reads it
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

test("a Reply row shows the draft read-only with Archive unticked; Apply keeps an opened mail on its saved draft, and Undo all removes it", async ({ page }) => {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  const anna = rows.getByRole("listitem").filter({ hasText: "Viewing on Thursday" });
  const form = anna.getByRole("form", { name: "Apply Proposals" });
  await expect(form.getByLabel("Draft text")).toContainText("Yes, Thursday works for me.");
  await expect(form.getByRole("checkbox", { name: "Reply draft" })).toBeChecked();
  await expect(form.getByRole("checkbox", { name: "Archive" })).not.toBeChecked();
  // The mail is open in its card already: Apply keeps it open, on the saved draft.
  await readMail(anna);
  await expect(anna.getByRole("heading", { name: "Viewing on Thursday" })).toBeVisible();

  await anna.getByRole("button", { name: "Apply", exact: true }).click();

  await expect(anna).toContainText("Made Reply draft");
  // Nothing is left to apply, and the Archive of the row is not in a form: its panel button and key work.
  await expect(anna.getByRole("form", { name: "Apply Proposals" })).toHaveCount(0);
  await expect(anna.getByRole("button", { name: "Archive", exact: true })).toBeVisible();
  // The card shows Anna's mail, with the draft in the editor and in view.
  const editor = anna.getByRole("textbox", { name: "Draft", exact: true });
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

test("the reading pane drops the draft Undo all deleted, and after a refused Apply shows the mail without it", async ({ page }) => {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  const anna = rows.getByRole("listitem").filter({ hasText: "Viewing on Thursday" });
  const editor = anna.getByRole("textbox", { name: "Draft", exact: true });
  const pane = anna.getByRole("article", { name: "Message" });

  await anna.getByRole("button", { name: "Apply", exact: true }).click();
  await expect(pane).toHaveCount(0); // the mail does not open by itself
  await readMail(anna);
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

test("a mail opened while Undo all is out shows no draft once Undo all is done", async ({ page }) => {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  const anna = rows.getByRole("listitem").filter({ hasText: "Viewing on Thursday" });
  const editor = anna.getByRole("textbox", { name: "Draft", exact: true });
  await anna.getByRole("button", { name: "Apply", exact: true }).click();
  await readMail(anna);
  await expect(editor).toHaveValue(/Yes, Thursday works for me\./);
  // The undo itself is sent late.
  let release!: () => void;
  const held = new Promise<void>((resolve) => (release = resolve));
  await page.route("**/mail/runs/mails/*/undo", async (route) => {
    await held;
    await route.continue();
  });

  await anna.getByRole("button", { name: "Undo all" }).click();
  await anna.getByRole("button", { name: "Hide mail" }).click();
  await anna.getByRole("button", { name: "Read mail" }).click();
  await expect(editor).toHaveValue(/Yes, Thursday works for me\./);
  release();

  await expect(anna.getByRole("form", { name: "Apply Proposals" })).toBeVisible();
  await expect(editor).toHaveValue("");
});

async function freshRun(page: Page) {
  const run = await openRunView(page);
  await run.getByRole("button", { name: "Run now" }).click();
  const rows = run.getByRole("list", { name: "Inbox run mails" });
  await expect(rows.getByRole("listitem")).toHaveCount(5);
  const card = (text: string) => rows.getByRole("listitem").filter({ hasText: text });
  return { run, rows, card };
}

test("a scheduled run first seen while it goes ends with the finished line, not 'No new mail to take.'", async ({ page }) => {
  const { run } = await freshRun(page);
  const latest = await (await page.request.get("/mail/runs/latest")).json();
  // The real backend shows a run that has taken a mail under its new id; the fake keeps the old id until the run ends.
  let goes = true;
  await page.route("**/mail/runs/latest", (route) => route.fulfill({ json: { ...latest, id: latest.id + 1, running: goes } }));

  const again = await openRunView(page);
  await expect(again).toContainText("Reading your inbox");
  goes = false;

  await expect(again).toContainText("Run finished.", { timeout: 9000 });
  await expect(again).not.toContainText("No new mail to take.");
  expect(run).toBeDefined();
});

test("Escape with no mail open in a card is left to the rest of the app", async ({ page }) => {
  await freshRun(page);
  await page.keyboard.press("j");
  await page.evaluate(() => {
    // Added after the Run view's own handler: it sees the event as that handler left it.
    window.addEventListener("keydown", (event) => {
      if (event.key === "Escape") (window as unknown as { escapePrevented: boolean }).escapePrevented = event.defaultPrevented;
    });
  });

  await page.keyboard.press("Escape");

  expect(await page.evaluate(() => (window as unknown as { escapePrevented: boolean }).escapePrevented)).toBe(false);
});

test("closing the mail with Escape while the focus is inside it puts the focus on the card", async ({ page }) => {
  const { card } = await freshRun(page);
  const passport = card("new passport");
  await readMail(passport);
  await passport.getByRole("button", { name: "Summarise and check" }).focus();

  await page.keyboard.press("Escape");

  await expect(passport.getByRole("article", { name: "Message" })).toHaveCount(0);
  await expect(passport).toBeFocused();
});

test("the Applied count includes a mail whose Apply also archived it", async ({ page }) => {
  await page.request.post("/__dev/backend/tasks-reset");
  const { run, card } = await freshRun(page);
  const count = (label: string) => run.locator("dl > div").filter({ hasText: label }).locator("dd");
  await expect(count("Applied")).toHaveText("0");

  const passport = card("new passport");
  await passport.getByRole("button", { name: "Apply", exact: true }).click();
  await passport.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();

  await expect(passport).toContainText("Archived");
  await expect(count("Applied")).toHaveText("1");
  await expect(count("Archived")).toHaveText("1");
  await expect(count("Read")).toHaveText("5");
});

test("the mail of a card does not open by itself, and the card stays in its place when it is done", async ({ page }) => {
  const { run, rows, card } = await freshRun(page);

  await card("Book club").getByRole("button", { name: "Skip" }).click();

  await expect(card("Book club")).toContainText("Skipped");
  await expect(rows.getByRole("listitem").nth(1)).toContainText("Book club");
  await expect(rows.getByRole("listitem").nth(2)).toContainText("new passport");
  await expect(run).not.toContainText("Done ·");
  await expect(rows.getByRole("article", { name: "Message" })).toHaveCount(0);
});

test("a done card is one slim line", async ({ page }) => {
  const { card } = await freshRun(page);
  const sam = card("Book club");
  const open = (await sam.boundingBox())!.height;

  await sam.getByRole("button", { name: "Skip" }).click();
  await expect(sam).toContainText("Skipped");

  const done = (await sam.boundingBox())!.height;
  expect(done).toBeLessThan(70);
  expect(done).toBeLessThan(open);
});

test("every card has one main row: Apply and Keep are in it, and Keep is in the same place on each card", async ({ page }) => {
  const { card } = await freshRun(page);
  const box = async (text: string, name: string) => (await card(text).getByRole("button", { name, exact: true }).boundingBox())!;
  const keeps = [await box("new passport", "Keep"), await box("Viewing on Thursday", "Keep"), await box("Inspection report", "Keep")];
  const applies = [await box("new passport", "Apply"), await box("Viewing on Thursday", "Apply"), await box("Inspection report", "Apply")];

  for (const [at, keep] of keeps.entries()) {
    expect(Math.abs(keep.y - applies[at]!.y)).toBeLessThan(4);
    expect(keep.x).toBe(keeps[0]!.x);
    expect(applies[at]!.x).toBe(applies[0]!.x);
  }
});

test("every card has a headline, and a single act is not said twice", async ({ page }) => {
  const { card } = await freshRun(page);

  await expect(card("Book club")).toContainText("does not process this mail");
  await expect(card("Book club")).toContainText("Read it yourself, then archive or skip it.");
  await expect(card("Newsletter")).toContainText("Archive or report spam");
  await expect(card("Newsletter")).not.toContainText("Proposal");
  await expect(card("new passport")).toContainText("Add a Waiting for, add a Task, then archive");
});

test("after Apply of a Reply the card says the mail stays in the inbox", async ({ page }) => {
  const { card } = await freshRun(page);
  const anna = card("Viewing on Thursday");

  await anna.getByRole("button", { name: "Apply", exact: true }).click();

  await expect(anna).toContainText("The mail stays in the inbox until you archive it.");
  await expect(anna.getByRole("article", { name: "Message" })).toHaveCount(0);
});

test("the toast names the mail, closes when another mail is kept, skipped or applied, and u undoes it", async ({ page }) => {
  const { run, rows, card } = await freshRun(page);
  const toast = run.getByRole("status").filter({ hasText: ARCHIVE_TOAST });

  await archiveNewsletter(rows);
  await expect(toast).toContainText("Archived Newsletter.");
  await card("Viewing on Thursday").getByRole("button", { name: "Keep" }).click();
  await expect(toast).toHaveCount(0);

  await card("Book club").getByRole("button", { name: "Archive", exact: true }).click();
  await card("Book club").getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();
  await expect(toast).toContainText("Archived Sam.");
  await page.keyboard.press("u");
  await expect(card("Book club").getByRole("region", { name: "Approval request" })).toBeVisible();
  await expect(toast).toHaveCount(0);
});

test("the toast closes when another mail is applied", async ({ page }) => {
  await page.request.post("/__dev/backend/tasks-reset");
  const { run, rows, card } = await freshRun(page);
  await archiveNewsletter(rows);
  await expect(run.getByRole("status").filter({ hasText: ARCHIVE_TOAST })).toBeVisible();

  await card("new passport").getByRole("checkbox", { name: "Archive" }).uncheck();
  await card("new passport").getByRole("button", { name: "Apply", exact: true }).click();

  await expect(card("new passport")).toContainText("Made");
  await expect(run.getByRole("status").filter({ hasText: ARCHIVE_TOAST })).toHaveCount(0);
});

test("the toast does not cover the last card", async ({ page }) => {
  const { run, rows, card } = await freshRun(page);
  await archiveNewsletter(rows);
  const toast = run.getByRole("status").filter({ hasText: ARCHIVE_TOAST });
  await expect(toast).toBeVisible();

  await run.evaluate((view) => view.scrollTo(0, view.scrollHeight));
  const skip = (await card("Inspection report").getByRole("button", { name: "Skip" }).boundingBox())!;
  const covering = (await toast.boundingBox())!;

  expect(skip.y + skip.height).toBeLessThanOrEqual(covering.y);
});

test("an archive is announced once, and the buttons of a card say which mail they are for", async ({ page }) => {
  const { run, rows, card } = await freshRun(page);

  await archiveNewsletter(rows);

  await expect(run.getByRole("status").filter({ hasText: /Archived/ })).toHaveCount(1);
  await expect(card("Book club").getByRole("button", { name: "Skip" })).toHaveAccessibleDescription(/Sam/);
  await expect(card("Book club").getByRole("button", { name: "Read mail" })).toHaveAccessibleDescription(/Sam/);
});

test("Next in an opened mail closes it and opens the next open card's", async ({ page }) => {
  const { card } = await freshRun(page);
  const passport = card("new passport");
  await readMail(passport);

  await passport.getByRole("button", { name: "Next", exact: true }).click();

  await expect(passport.getByRole("article", { name: "Message" })).toHaveCount(0);
  await expect(card("Viewing on Thursday").getByRole("article", { name: "Message" })).toBeVisible();
});

test("opening a card sets the address of its mail, and closing it clears it", async ({ page }) => {
  const { card } = await freshRun(page);
  const passport = card("new passport");

  await readMail(passport);
  await expect(page).toHaveURL(/#\/mail\/m2/);
  await passport.getByRole("button", { name: "Hide mail" }).click();

  await expect(page).not.toHaveURL(/#\/mail\/m2/);
});

test("Undo all of one mail leaves the mail open in another card as it is", async ({ page }) => {
  await page.request.post("/__dev/backend/tasks-reset");
  const { card } = await freshRun(page);
  const passport = card("new passport");
  const harm = card("Inspection report");
  await passport.getByRole("checkbox", { name: "Archive" }).uncheck();
  await passport.getByRole("button", { name: "Apply", exact: true }).click();
  await expect(passport).toContainText("Made");
  await readMail(harm);

  await passport.getByRole("button", { name: "Undo all" }).click();

  await expect(passport.getByRole("form", { name: "Apply Proposals" })).toBeVisible();
  await expect(harm.getByRole("article", { name: "Message" })).toContainText("Inspection report");
});

test.describe("on a phone", () => {
  test.use({ viewport: { width: 390, height: 844 } });

  async function phoneRun(page: Page) {
    await page.goto("/");
    await page.getByRole("banner").getByRole("button", { name: "Sessions" }).click();
    await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: /^Mail/ }).click();
    const mail = page.getByRole("region", { name: "Mail" });
    await mail.getByRole("tab", { name: "Inbox run" }).first().click();
    const run = mail.getByRole("region", { name: "Inbox run" });
    await run.getByRole("button", { name: "Run now" }).click();
    const rows = run.getByRole("list", { name: "Inbox run mails" });
    await expect(rows.getByRole("listitem")).toHaveCount(5);
    return { run, rows };
  }

  test("the title of a Task is wide enough to read, nothing scrolls sideways, and the keys line is not shown", async ({ page }) => {
    const { run, rows } = await phoneRun(page);
    const passport = rows.getByRole("listitem").filter({ hasText: "new passport" });

    const title = (await passport.getByRole("textbox", { name: "Task title" }).boundingBox())!;
    expect(title.width).toBeGreaterThan(220);
    await readMail(passport);
    const overflow = await run.evaluate((view) => ({
      view: view.scrollWidth - view.clientWidth,
      assist: Math.max(...[...view.querySelectorAll(".mail-assist-row")].map((row) => row.scrollWidth - row.clientWidth)),
    }));
    expect(overflow.view).toBeLessThanOrEqual(1);
    expect(overflow.assist).toBeLessThanOrEqual(1);
    await expect(run.getByText("j k move")).toBeHidden();
  });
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
  await expect(viewing).toContainText("Made");
  await expect(viewing).toContainText("Made Inform in Projects/Kerkstraat.md");
  expect((await vaultNotes(page))["Projects/Kerkstraat.md"]).toBe(`${KERKSTRAAT}\nViewing is on Thursday at 14:00.\n`);

  // The user wrote in the note meanwhile: Undo all takes out only what Inform wrote.
  await page.request.post("/__dev/backend/vault-notes-append", { data: "My own line.\n" });
  await viewing.getByRole("button", { name: "Undo all" }).click();
  await expect(approval).toBeVisible();
  await expect(approval.getByLabel("Arguments sent")).toContainText("Viewing is on Thursday at 14:00.");
  await approval.getByRole("button", { name: "Allow once" }).click();
  await expect(viewing).not.toContainText("Made");
  expect((await vaultNotes(page))["Projects/Kerkstraat.md"]).toBe(`${KERKSTRAAT}My own line.\n`);
});

test("a denied Inform writes nothing and sends no Archive, and a new note name makes a new note", async ({ page }) => {
  const { viewing } = await viewingRow(page);
  await viewing.getByRole("button", { name: "Apply", exact: true }).click();
  await viewing.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Deny" }).click();

  await expect(viewing.getByRole("form", { name: "Apply Proposals" })).toBeVisible();
  await expect(viewing.getByRole("alert")).toContainText("Inform was denied");
  await expect(viewing).not.toContainText("Made");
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
  await expect(viewing).not.toContainText("Made");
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
  await expect(viewing).not.toContainText("Undo all asks two Approvals"); // not before Undo all is pressed
  await viewing.getByRole("button", { name: "Undo all" }).click();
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

// Cycle 3 of PER-201: focus, toast, one-line applied rows, the address on a reload, and Inform on a phone.

/** The id of the card that holds the keyboard focus, or "" when the focus is outside every card. */
const focusedCard = (page: Page) =>
  page.evaluate(() => (document.activeElement?.closest("li[data-mail-id]") as HTMLElement | null)?.dataset.mailId ?? "");

const heightOf = async (card: Locator) => (await card.boundingBox())!.height;

async function skipCard(card: Locator) {
  await card.getByRole("button", { name: "Skip" }).click();
}

test("j and k from a done line go to the open card after and before it, not to the first", async ({ page }) => {
  const { card } = await freshRun(page);
  await skipCard(card("new passport")); // the third of m4, m3, m2, m1, m6
  await card("new passport").click(); // the done line is the card the keys act on now
  await expect.poll(() => focusedCard(page)).toBe("m2");

  await page.keyboard.press("j");
  await expect.poll(() => focusedCard(page)).toBe("m1");

  await card("new passport").click();
  await page.keyboard.press("k");
  await expect.poll(() => focusedCard(page)).toBe("m3");
});

test("after Apply of a Reply and after the last open card is skipped, the focus stays in a card", async ({ page }) => {
  const { card } = await freshRun(page);
  await card("Viewing on Thursday").getByRole("button", { name: "Apply", exact: true }).click();
  await expect(card("Viewing on Thursday")).toContainText("Made Reply draft");
  await expect.poll(() => focusedCard(page)).not.toBe("");

  for (const text of ["Newsletter", "Book club", "new passport", "Inspection report"]) await skipCard(card(text));

  await expect(card("Inspection report")).toContainText("Skipped");
  await expect.poll(() => focusedCard(page)).toBe("m6");
});

test("the Undo of the toast puts the focus on the card", async ({ page }) => {
  const { run, rows, card } = await freshRun(page);
  await archiveNewsletter(rows);
  await run.getByRole("status").filter({ hasText: ARCHIVE_TOAST }).getByRole("button", { name: "Undo" }).click();
  await card("Newsletter").getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();

  await expect(card("Newsletter")).toBeFocused();
  await page.keyboard.press("e"); // the card is back in the inbox: e archives it again
  await expect(card("Newsletter").getByRole("region", { name: "Approval request" })).toBeVisible();
});

test("after the Undo of an archived card, no 'Back in the inbox.' line stays on it, and the card has the focus", async ({ page }) => {
  const { rows, card } = await freshRun(page);
  await archiveNewsletter(rows);
  await card("Newsletter").getByRole("button", { name: "Undo", exact: true }).click();
  await card("Newsletter").getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();

  await expect(card("Newsletter").getByRole("button", { name: "Archive", exact: true })).toBeVisible();
  await expect(card("Newsletter").getByText("Back in the inbox.")).toBeHidden(); // text may stay in a hidden node
  await expect(card("Newsletter")).toBeFocused();
});

test("the toast closes when Inform is applied without the archive", async ({ page }) => {
  const { run, rows, card } = await freshRun(page);
  const toast = run.getByRole("status").filter({ hasText: ARCHIVE_TOAST });
  await archiveNewsletter(rows);
  await expect(toast).toBeVisible();

  const harm = card("Inspection report");
  await harm.getByRole("checkbox", { name: "Archive" }).uncheck();
  await harm.getByRole("button", { name: "Apply", exact: true }).click();
  await harm.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();

  await expect(harm).toContainText("Made Inform");
  await expect(toast).toHaveCount(0);
});

test("the toast closes when Undo all of another mail is pressed", async ({ page }) => {
  const { run, rows, card } = await freshRun(page);
  const toast = run.getByRole("status").filter({ hasText: ARCHIVE_TOAST });
  await card("Viewing on Thursday").getByRole("button", { name: "Apply", exact: true }).click();
  await expect(card("Viewing on Thursday")).toContainText("Made Reply draft");
  await archiveNewsletter(rows);
  await expect(toast).toBeVisible();

  await card("Viewing on Thursday").getByRole("button", { name: "Undo all" }).click();

  await expect(toast).toHaveCount(0);
});

test("the toast's live region is in the page before its text, and the status of a run is gone after a few seconds", async ({ page }) => {
  const { run, rows } = await freshRun(page);
  await run.evaluate((view) => view.querySelectorAll("[role=status]").forEach((node) => !node.textContent && node.setAttribute("data-before", "")));

  await archiveNewsletter(rows);

  await expect(run.locator("[role=status][data-before]").filter({ hasText: ARCHIVE_TOAST })).toHaveCount(1);
  // The count of the finished run is not read out again later, when it no longer holds.
  await expect(run.locator("p.sr-only[role=status]").filter({ hasText: /\d+ open/ })).toHaveCount(0, { timeout: 8000 });
});

test("a Reply row that is applied stays closed: the mail does not open by itself", async ({ page }) => {
  const { card } = await freshRun(page);
  const anna = card("Viewing on Thursday");
  await anna.getByRole("button", { name: "Apply", exact: true }).click();
  await expect(anna).toContainText("Made Reply draft");
  await expect.poll(async () => (await (await page.request.get("/mail/drafts")).json()).messages.length).toBeGreaterThan(0);

  await page.waitForTimeout(700); // the saved draft's refresh has come and gone
  await expect(anna.getByRole("article", { name: "Message" })).toHaveCount(0);
});

test("an applied row is one line on a desktop (Anna too, with her Unsubscribe link), with one Undo, and an Approval in it does not cut the title", async ({ page }) => {
  await page.request.post("/__dev/backend/tasks-reset");
  const { card } = await freshRun(page);
  const passport = card("new passport");
  await passport.getByRole("button", { name: "Apply", exact: true }).click();
  await passport.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();
  await expect(passport).toContainText("Archived");
  expect(await heightOf(passport)).toBeLessThan(70);
  await expect(passport.getByRole("button", { name: "Undo all" })).toHaveCount(1);
  await expect(passport.getByRole("button", { name: "Undo", exact: true })).toHaveCount(0);
  await expect(passport.getByRole("button", { name: "Move to inbox" })).toHaveCount(0);
  await expect(passport).not.toContainText("Undo all asks two Approvals");

  const anna = card("Viewing on Thursday");
  await anna.getByRole("button", { name: "Apply", exact: true }).click();
  await expect(anna).toContainText("Made Reply draft");
  expect(await heightOf(anna)).toBeLessThan(70); // one line, with the Unsubscribe link and its host (ADR 0082)
  await expect(anna.getByRole("button", { name: "Undo", exact: true })).toHaveCount(0);

  // An Approval asked in an applied row: the row is a card, its title is whole and no Archive stands disabled.
  await passport.getByRole("button", { name: "Undo all" }).click();
  await expect(passport.getByRole("region", { name: "Approval request" })).toBeVisible();
  const title = passport.getByText("Your appointment for a new passport");
  expect(await title.evaluate((el) => el.scrollWidth <= el.clientWidth + 1)).toBe(true);
  await expect(passport.locator("button[aria-disabled=true], button:disabled").filter({ hasText: "Archive" })).toHaveCount(0);
});

test("the Unsubscribe link names its host on an open and on an applied row, on a desktop and on a phone", async ({ page }) => {
  const { card } = await freshRun(page);
  const anna = card("Viewing on Thursday");
  await expect(anna.getByRole("link", { name: "Unsubscribe" })).toHaveText("Unsubscribe · lists.example.org");
  await anna.getByRole("button", { name: "Apply", exact: true }).click();
  await expect(anna).toContainText("Made Reply draft");
  await expect(anna.getByRole("link", { name: "Unsubscribe" })).toHaveText("Unsubscribe · lists.example.org");
  await expect(anna.getByRole("link", { name: "Unsubscribe" })).toBeVisible();
  await page.setViewportSize({ width: 390, height: 844 });
  await expect(anna.getByRole("link", { name: "Unsubscribe" })).toBeVisible();
});

test("a reload with the address of a mail of the run opens its card; a mail outside the run opens in the Inbox", async ({ page }) => {
  const { card } = await freshRun(page);
  await card("Viewing on Thursday").getByRole("button", { name: "Read mail" }).click();
  await expect(page).toHaveURL(/#\/mail\/m1/);

  await page.reload();

  const mail = page.getByRole("region", { name: "Mail" });
  await expect(mail.getByRole("tab", { name: "Inbox run" }).first()).toHaveAttribute("aria-selected", "true");
  const anna = mail.getByRole("list", { name: "Inbox run mails" }).getByRole("listitem").filter({ hasText: "Viewing on Thursday" });
  await expect(anna.getByRole("article", { name: "Message" })).toBeVisible();

  await page.goto("/#/mail/m5");
  await page.reload();
  await expect(mail.getByRole("tab", { name: "Inbox", exact: true }).first()).toHaveAttribute("aria-selected", "true");
  await expect(mail.getByRole("article", { name: "Message" })).toContainText("claim your prize");
});

test.describe("on a phone, in cycle 3", () => {
  test.use({ viewport: { width: 390, height: 844 } });

  async function phoneCards(page: Page) {
    await page.goto("/");
    await page.getByRole("banner").getByRole("button", { name: "Sessions" }).click();
    await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: /^Mail/ }).click();
    const mail = page.getByRole("region", { name: "Mail" });
    await mail.getByRole("tab", { name: "Inbox run" }).first().click();
    const run = mail.getByRole("region", { name: "Inbox run" });
    await run.getByRole("button", { name: "Run now" }).click();
    const rows = run.getByRole("list", { name: "Inbox run mails" });
    await expect(rows.getByRole("listitem")).toHaveCount(5);
    return (text: string) => rows.getByRole("listitem").filter({ hasText: text });
  }

  test("an applied row is short, Harm's Inform row three lines at most, and the Inform text is not clipped", async ({ page }) => {
    await page.request.post("/__dev/backend/tasks-reset");
    const card = await phoneCards(page);
    const text = card("Inspection report").getByRole("textbox", { name: "Inform text" });
    await text.fill(`Viewing is on Thursday at 14:00. ${"The report is final and belongs with the notes on the flat. ".repeat(4)}`);
    expect(await text.evaluate((el) => el.scrollHeight <= el.clientHeight + 1)).toBe(true);

    const anna = card("Viewing on Thursday");
    await anna.getByRole("button", { name: "Apply", exact: true }).click();
    await expect(anna).toContainText("Made Reply draft");
    expect(await heightOf(anna)).toBeLessThan(150); // the Unsubscribe link with its host stays on the row (ADR 0082)
    const passport = card("new passport");
    await passport.getByRole("button", { name: "Apply", exact: true }).click();
    await passport.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();
    await expect(passport).toContainText("Archived");
    expect(await heightOf(passport)).toBeLessThan(130);
    const harm = card("Inspection report");
    await harm.getByRole("checkbox", { name: "Archive" }).uncheck();
    await harm.getByRole("button", { name: "Apply", exact: true }).click();
    await harm.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();
    await expect(harm).toContainText("Made Inform");
    expect(await heightOf(harm)).toBeLessThan(150); // three lines: the note name shows from its start (c6)
  });
});

test("Escape while the report of an address is read cancels the open", async ({ page }) => {
  await page.setViewportSize({ width: 1600, height: 1000 });
  let release = () => {};
  const held = new Promise<void>((resolve) => (release = resolve));
  await page.route("**/mail/runs/latest", async (route) => {
    await held;
    await route.continue();
  });
  await page.goto("/#/mail/m5");
  await expect(page.getByRole("status").filter({ hasText: "Loading…" })).toBeVisible();
  // The view takes the focus once its effects ran, which also start Mail's keys.
  await expect(page.getByRole("region", { name: "Mail" })).toBeFocused();

  await page.keyboard.press("Escape");
  const landed = page.waitForResponse("**/mail/runs/latest");
  release();
  await (await landed).finished();

  await expect(page).toHaveURL(/#\/mail$/);
  await expect(page.waitForRequest("**/mail/m5", { timeout: 1000 })).rejects.toThrow(); // the cancelled open sends no read
  await expect(page.locator('article[aria-label="Message"]')).not.toContainText("claim your prize");
});

test("an address that arrives while the Run folder shows opens that card, and its going closes it", async ({ page }) => {
  const { card } = await freshRun(page);
  await expect(card("Book club").getByRole("article", { name: "Message" })).toHaveCount(0);

  await page.evaluate(() => (location.hash = "#/mail/m3"));
  await expect(card("Book club").getByRole("article", { name: "Message" })).toBeVisible();

  await page.evaluate(() => (location.hash = "#/mail"));
  await expect(card("Book club").getByRole("article", { name: "Message" })).toHaveCount(0);
});

test("Undo all of an archived row dismisses the toast of its mail", async ({ page }) => {
  await page.request.post("/__dev/backend/tasks-reset");
  const { run, card } = await freshRun(page);
  const toast = run.getByRole("status").filter({ hasText: ARCHIVE_TOAST });
  const passport = card("new passport");
  await passport.getByRole("button", { name: "Apply", exact: true }).click();
  await passport.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();
  await expect(toast).toBeVisible();

  await passport.getByRole("button", { name: "Undo all" }).click();

  await expect(passport.getByRole("region", { name: "Approval request" })).toBeVisible();
  await expect(toast).toHaveCount(0);
});

test("Harm's applied Inform row is one line on a desktop, and its subject has a title and a full name", async ({ page }) => {
  const { viewing } = await viewingRow(page);
  await viewing.getByRole("checkbox", { name: "Archive" }).uncheck();
  await viewing.getByRole("button", { name: "Apply", exact: true }).click();
  await viewing.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();
  await expect(viewing).toContainText("Made Inform in Projects/Kerkstraat.md");

  expect(await heightOf(viewing)).toBeLessThan(70);
  await expect(viewing.getByText("Inspection report for Kerkstraat 3")).toHaveAttribute("title", /^Inspection report for Kerkstraat 3/);
  // The text is cut on the screen only: the name of the row holds the whole subject.
  await expect(viewing.page().getByRole("listitem", { name: /Inspection report for Kerkstraat 3/ })).toHaveCount(1);
});

test("Escape leaves the search field and the text box of a card in the Run folder, and the keys work again", async ({ page }) => {
  const { card } = await freshRun(page);
  const search = page.locator('input[aria-label="Search mail"]');
  await search.focus();
  await page.keyboard.press("Escape");
  await expect(search).not.toBeFocused();

  const text = card("Inspection report").getByRole("textbox", { name: "Inform text" });
  await text.focus();
  await expect.poll(() => focusedCard(page)).toBe("m6");
  await page.keyboard.press("Escape");
  await expect(text).not.toBeFocused();
  await page.keyboard.press("k");
  await expect.poll(() => focusedCard(page)).toBe("m1");
});

/** True when the first characters of the element's text (up to and with `prefix`) are inside the box the element clips to. */
async function showsStart(el: Locator, prefix: string): Promise<boolean> {
  return el.evaluate((node, start) => {
    const walker = document.createTreeWalker(node, NodeFilter.SHOW_TEXT);
    for (let text = walker.nextNode(); text; text = walker.nextNode()) {
      const at = (text.textContent ?? "").indexOf(start);
      if (at < 0) continue;
      const range = document.createRange();
      range.setStart(text, at);
      range.setEnd(text, at + start.length);
      return range.getBoundingClientRect().right <= node.getBoundingClientRect().right + 1;
    }
    return false;
  }, prefix);
}

test("applied rows on a desktop share the width: the sender's first name and the start of the Made text show, on one line", async ({ page }) => {
  const { card } = await freshRun(page);
  const anna = card("Viewing on Thursday");
  await anna.getByRole("button", { name: "Apply", exact: true }).click();
  await expect(anna).toContainText("Made Reply draft");
  const harm = card("Inspection report");
  await harm.getByRole("checkbox", { name: "Archive" }).uncheck();
  await harm.getByRole("button", { name: "Apply", exact: true }).click();
  await harm.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();
  await expect(harm).toContainText("Made Inform in Projects/Kerkstraat.md");

  for (const [row, first, made] of [[anna, "Anna", "Reply draft"], [harm, "Harm", "Inform in Projects/"]] as const) {
    expect(await showsStart(row.getByText(new RegExp(`^${first}`)).first(), first)).toBe(true);
    expect(await showsStart(row.getByText(made).first(), made)).toBe(true);
  }
  expect(await heightOf(harm)).toBeLessThan(70);
  expect(await heightOf(anna)).toBeLessThan(70);
  // The text is cut on the screen only: the title and the name of the row hold all of it.
  await expect(harm.getByText("Inform in Projects/Kerkstraat.md")).toHaveAttribute("title", /Inform in Projects\/Kerkstraat\.md/);
  await expect(page.getByRole("listitem", { name: /Harm Bos.*Inspection report for Kerkstraat 3/ })).toHaveCount(1);
});

test.describe("on a phone, share the row", () => {
  test.use({ viewport: { width: 390, height: 844 } });

  test("Harm's applied row shows the start of the note name", async ({ page }) => {
    await page.goto("/");
    await page.getByRole("banner").getByRole("button", { name: "Sessions" }).click();
    await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: /^Mail/ }).click();
    const mail = page.getByRole("region", { name: "Mail" });
    await mail.getByRole("tab", { name: "Inbox run" }).first().click();
    const run = mail.getByRole("region", { name: "Inbox run" });
    await run.getByRole("button", { name: "Run now" }).click();
    const harm = run.getByRole("listitem").filter({ hasText: "Inspection report" });
    await harm.getByRole("checkbox", { name: "Archive" }).uncheck();
    await harm.getByRole("button", { name: "Apply", exact: true }).click();
    await harm.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();
    await expect(harm).toContainText("Made Inform");

    expect(await showsStart(harm.getByText(/Inform in Projects/).first(), "Inform in Projects/")).toBe(true);
  });
});
