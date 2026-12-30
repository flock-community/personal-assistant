import { expect, test, type Page } from "@playwright/test";

// The switch between mail accounts in the Mail tab, against the fake backend's second account "work".

async function openMailTab(page: Page) {
  await page.goto("/#/mail");
  return page.getByRole("region", { name: "Mail" });
}

test.beforeEach(async ({ page }) => {
  await page.request.post("/__dev/backend/approvals-reset");
  await page.emulateMedia({ reducedMotion: "reduce" });
});

test.afterEach(async ({ page }) => {
  await page.request.post("/__dev/backend/approvals-reset");
});

test("with Gmail alone there is no switch", async ({ page }) => {
  const mail = await openMailTab(page);
  await expect(mail.getByRole("list", { name: "Messages" })).toContainText("Your appointment for a new passport");
  await expect(mail.getByRole("tablist", { name: "Mail accounts" })).toHaveCount(0);
});

for (const [screen, viewport] of Object.entries({ wide: { width: 1600, height: 1000 }, phone: { width: 390, height: 844 } })) {
  test(`the chosen account keeps its list after a mail was read, and has no labels (${screen})`, async ({ page }, info) => {
    await page.setViewportSize(viewport);
    await page.request.post("/__dev/backend/mail-accounts", { data: "two" });
    const mail = await openMailTab(page);
    const list = mail.getByRole("list", { name: "Messages" });
    const accounts = mail.getByRole("tablist", { name: "Mail accounts" });
    const work = accounts.getByRole("tab", { name: /^work/ });
    await expect(accounts.getByRole("tab", { name: "Gmail" })).toHaveAttribute("aria-selected", "true");
    await expect(mail.getByRole("tab", { name: "Houses" }).first()).toBeVisible();

    await work.click();
    await expect(list).toContainText("Planning for next week");
    await expect(list).not.toContainText("passport");
    await expect(mail.getByRole("tab", { name: "Houses" })).toHaveCount(0);
    await page.screenshot({ path: info.outputPath("list.png") });

    await list.getByRole("button", { name: /Planning for next week/ }).click();
    const message = mail.getByRole("article", { name: "Message" });
    await expect(message).toContainText("Can you send me your planning before Friday?");
    if (screen === "phone") {
      await expect(accounts).toBeHidden();
      await mail.getByRole("button", { name: /^Back to/ }).click();
    } else await page.keyboard.press("Escape");
    await expect(work).toHaveAttribute("aria-selected", "true");
    await expect(list).toContainText("Planning for next week");

    // Another tab and back.
    await page.goto("/#/tasks");
    await expect(mail).toHaveCount(0);
    await page.goto("/#/mail");
    await expect(work).toHaveAttribute("aria-selected", "true");
    await expect(list).toContainText("Planning for next week");

    await mail.getByRole("searchbox").fill("from:noor");
    await mail.getByRole("searchbox").press("Enter");
    await expect(list.getByRole("button")).toHaveCount(1);
    await expect(list).toContainText("Planning for next week");
    await mail.getByRole("searchbox").fill("nothing-like-this");
    await mail.getByRole("searchbox").press("Enter");
    await expect(mail.getByText("No mail matches this search. It looked in the inbox, the archive and the sent mail.")).toBeVisible();
    await mail.getByRole("searchbox").fill("has:attachment");
    await mail.getByRole("searchbox").press("Enter");
    await expect(mail.getByRole("alert")).toContainText("Without in:, it looks in the inbox, the archive and the sent mail.");
    await expect(mail.getByRole("button", { name: "Retry" })).toHaveCount(0);
    await page.screenshot({ path: info.outputPath("refused.png") });

    await accounts.getByRole("tab", { name: "Gmail" }).click();
    await expect(list).toContainText("Your appointment for a new passport");
  });
}

test("a mail account is added on the Features page, read after a restart and removed without one", async ({ page }, info) => {
  await page.setViewportSize({ width: 1280, height: 1000 });
  await page.addInitScript(() => localStorage.setItem("theme", "catppuccin-mocha"));
  await page.goto("/#/features");
  const features = page.getByRole("article", { name: "Features" });
  await features.getByRole("tab", { name: /^Available/ }).click();
  await features.getByRole("button", { name: "Set up Other mail accounts" }).click();
  const detail = features.getByRole("region", { name: "Other mail accounts" });
  const form = detail.getByRole("region", { name: "Add an account" });
  const save = form.getByRole("button", { name: "Save", exact: true });

  // A refusal is said at the entry it is about, and what was entered stays.
  await form.getByLabel("Short name").fill("Work");
  await form.getByLabel("Mail address").fill("me@work.example.org");
  await form.getByLabel("IMAP server").fill("imap.work.example.org");
  await form.getByLabel("Password").fill("wrong");
  await expect(form.getByLabel("Password")).toHaveAttribute("type", "password");
  await save.click();
  await expect(form.getByLabel("Short name")).toHaveAccessibleDescription(/1 to 12 lowercase letters or digits/);
  await expect(form.getByRole("alert")).toHaveCount(1);
  await form.getByLabel("Short name").fill("work");
  await save.click();
  await expect(form.getByRole("alert")).toHaveText(/^The server refused the address or the password/);
  await expect(form.getByLabel("Password")).toHaveAttribute("aria-invalid", "true");
  await form.getByLabel("Password").fill("right");
  await save.click();

  const work = detail.getByRole("region", { name: "work" });
  await expect(work).toContainText("me@work.example.org");
  await expect(work).toContainText("Used from the next start of the backend.");
  await expect(form.getByRole("status")).toHaveText("Saved.");
  await expect(form.getByLabel("Password")).toHaveValue("");
  await expect(detail.getByText("On at next start")).toBeVisible();
  await expect(detail.getByText("Restart the backend to use work.")).toBeVisible();
  await expect(features.getByRole("navigation", { name: "Installed Features" }).getByRole("switch", { name: "Other mail accounts" })).toBeChecked();
  await page.screenshot({ path: info.outputPath("added.png"), fullPage: true });

  await page.goto("/#/mail");
  const mail = page.getByRole("region", { name: "Mail" });
  const accounts = mail.getByRole("tablist", { name: "Mail accounts" });
  await expect(mail.getByRole("list", { name: "Messages" })).toContainText("passport");
  await expect(accounts).toHaveCount(0);

  await page.request.post("/__dev/backend/mail-accounts", { data: "restart" });
  await page.reload();
  await accounts.getByRole("tab", { name: /^work/ }).click();
  await mail.getByRole("list", { name: "Messages" }).getByRole("button", { name: /Planning for next week/ }).click();
  await expect(mail.getByRole("article", { name: "Message" })).toContainText("before Friday?");

  await page.goto("/#/features");
  await features.getByRole("button", { name: /^Other mail accounts/ }).click();
  await detail.getByRole("tab", { name: "Settings" }).click();
  await work.getByRole("button", { name: "Remove work" }).click();
  await page.getByRole("dialog", { name: "Remove work" }).getByRole("button", { name: "Remove work" }).click();
  await expect(work).toHaveCount(0);
  await expect(features.getByRole("navigation", { name: "Installed Features" }).getByText("Other mail accounts")).toHaveCount(0);

  // The Mail tab chose this account: without a reload it shows Gmail again.
  await page.goto("/#/mail");
  await expect(mail.getByRole("list", { name: "Messages" })).toContainText("passport");
  await expect(accounts).toHaveCount(0);
});

test("a password that was changed at the service is said in the Mail tab and replaced on the Features page", async ({ page }, info) => {
  await page.setViewportSize({ width: 1600, height: 1000 });
  await page.addInitScript(() => localStorage.setItem("theme", "catppuccin-mocha"));
  await page.request.post("/__dev/backend/mail-accounts", { data: "two" });
  const mail = await openMailTab(page);
  const work = mail.getByRole("tab", { name: /^work/ });
  const list = mail.getByRole("list", { name: "Messages" });
  await work.click();
  await expect(list).toContainText("Planning for next week");

  // The list on screen goes too: it is not the mailbox of now.
  await page.request.post("/__dev/backend/mail-accounts", { data: "password-changed" });
  await mail.getByRole("tab", { name: "Gmail" }).click();
  await expect(list).toContainText("passport");
  await work.click();
  await expect(mail.getByRole("alert")).toHaveText(
    "The mail server no longer takes the password of this account. Enter the new one on the Features page, under Other mail accounts.",
  );
  await expect(list).not.toContainText("Planning for next week");
  await page.screenshot({ path: info.outputPath("refused-password.png") });

  await page.goto("/#/features");
  const features = page.getByRole("article", { name: "Features" });
  await features.getByRole("button", { name: /^Other mail accounts/ }).click();
  const detail = features.getByRole("region", { name: "Other mail accounts" });
  await expect(detail).toContainText("The mail server no longer takes the password of work.");
  await detail.getByRole("tab", { name: "Settings" }).click();
  await expect(detail.getByRole("region", { name: "work" })).toContainText("Enter the new one below");
  await page.screenshot({ path: info.outputPath("problem.png"), fullPage: true });
  const form = detail.getByRole("region", { name: "Add an account" });
  await form.getByLabel("Short name").fill("work");
  await form.getByLabel("Mail address").fill("me@work.example.org");
  await form.getByLabel("IMAP server").fill("imap.elsewhere.example.org");
  await form.getByLabel("Password").fill("new");
  await form.getByRole("button", { name: "Save", exact: true }).click();
  await expect(form.getByRole("alert")).toContainText("To change its password, enter the address and the server it has now.");
  await form.getByLabel("IMAP server").fill("imap.work.example.org");
  await form.getByRole("button", { name: "Save", exact: true }).click();
  await expect(form.getByRole("status")).toHaveText("Saved.");
  await expect(detail).not.toContainText("no longer takes");
  await expect(detail.getByRole("region", { name: "work" })).toHaveCount(1);

  await page.goto("/#/mail");
  await work.click();
  await expect(list).toContainText("Planning for next week");
  await list.getByRole("button", { name: /Planning for next week/ }).click();
  const message = mail.getByRole("article", { name: "Message" });
  await message.getByRole("button", { name: "Summarise and check" }).click();
  await expect(message).toContainText("Sender check: not done for this account");
  await message.getByRole("button", { name: "Why no person is shown" }).click();
  await expect(message).toContainText("The sender check is done for Gmail only");
});

// test.walk-archive: the acts of the account "work", each with an Approval that names it.
for (const [screen, viewport] of Object.entries({ wide: { width: 1600, height: 1000 }, phone: { width: 390, height: 844 } })) {
  test(`a mail of the account "work" is archived and reported as spam, and each is undone (${screen})`, async ({ page }, info) => {
    await page.setViewportSize(viewport);
    await page.request.post("/__dev/backend/mail-accounts", { data: "two" });
    const mail = await openMailTab(page);
    const list = mail.getByRole("list", { name: "Messages" });
    await mail.getByRole("tab", { name: /^work/ }).click();
    await list.getByRole("button", { name: /Planning for next week/ }).click();
    const message = mail.getByRole("article", { name: "Message" });
    const approval = message.getByRole("region", { name: "Approval request" });
    const said = (text: string) => expect(message.getByRole("status").filter({ hasText: text })).toBeVisible();
    // On a phone the open mail hides the list.
    const inInbox = async (count: number) => {
      if (screen === "wide") await expect(list.getByRole("button", { name: /Planning for next week/ })).toHaveCount(count);
    };

    await message.getByRole("button", { name: "Archive", exact: true }).click();
    await expect(approval).toContainText("Connector mail-work, tool archive_message.");
    await page.screenshot({ path: info.outputPath("approval.png") });
    await approval.getByRole("button", { name: "Allow once" }).click();
    await said("Archived. The mail is in the archive folder.");
    await inInbox(0);
    await message.getByRole("button", { name: "Undo" }).click();
    await approval.getByRole("button", { name: "Allow once" }).click();
    await said("Back in the inbox.");
    await inInbox(1);

    await message.getByRole("button", { name: "Report spam" }).click();
    await expect(approval).toContainText("Your mail server may delete mail there after a while.");
    await expect(approval).not.toContainText("Gmail");
    await approval.getByRole("button", { name: "Allow once" }).click();
    await said("Moved to the spam folder.");
    await inInbox(0);
    await page.screenshot({ path: info.outputPath("spam.png") });
    await message.getByRole("button", { name: "Undo" }).click();
    await approval.getByRole("button", { name: "Allow once" }).click();
    await said("Back in the inbox.");
    await inInbox(1);
  });
}

test("a mail that was archived is in the Archive folder, where Move to inbox puts it back", async ({ page }) => {
  await page.setViewportSize({ width: 1600, height: 1000 });
  await page.request.post("/__dev/backend/mail-accounts", { data: "two" });
  await page.request.post("/mail/mail-work_1-fake/archive", { data: { choice: "ONCE" } });
  const mail = await openMailTab(page);
  const list = mail.getByRole("list", { name: "Messages" });
  await mail.getByRole("tab", { name: /^work/ }).click();
  await mail.getByRole("tab", { name: "Archive" }).click();
  await list.getByRole("button", { name: /Planning for next week/ }).click();
  const message = mail.getByRole("article", { name: "Message" });
  await message.getByRole("button", { name: "Move to inbox" }).click();
  await message.getByRole("button", { name: "Allow once" }).click();
  await expect(message.getByRole("status").filter({ hasText: "Back in the inbox." })).toBeVisible();
  await mail.getByRole("tab", { name: "Inbox" }).click();
  await expect(list).toContainText("Planning for next week");
});

test("a search from a Notebook page runs in the account on screen, and again in the account the user switches to", async ({ page }) => {
  await page.setViewportSize({ width: 1600, height: 1000 });
  await page.request.post("/__dev/backend/mail-accounts", { data: "two" });
  const mail = await openMailTab(page);
  const accounts = mail.getByRole("tablist", { name: "Mail accounts" });
  await accounts.getByRole("tab", { name: /^work/ }).click();
  await expect(mail.getByRole("list", { name: "Messages" })).toContainText("Planning for next week");

  await page.goto("/#/notebook/House%20hunting");
  await page.getByRole("article", { name: "Notebook" }).getByRole("link", { name: "Search mail for House hunting" }).click();
  const search = mail.getByRole("searchbox", { name: "Search mail" });
  await expect(search).toHaveValue('"House hunting"');
  await expect(accounts.getByRole("tab", { name: /^work/ })).toHaveAttribute("aria-selected", "true");
  await expect(mail.getByText("No mail matches this search.")).toBeVisible();

  const asked = page.waitForRequest((request) => /\/mail\?.*House/.test(request.url()) && request.url().includes("gmail"));
  await accounts.getByRole("tab", { name: "Gmail" }).click();
  await asked;
  await expect(search).toHaveValue('"House hunting"');
  await expect(page).toHaveURL(/#\/mail\?q=%22House%20hunting%22$/);
});
