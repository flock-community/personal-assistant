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

    await mail.getByRole("searchbox").fill("planning");
    await mail.getByRole("searchbox").press("Enter");
    await expect(mail.getByRole("alert")).toHaveText("This mail account can only show its inbox. Searching it is not possible yet.");

    await accounts.getByRole("tab", { name: "Gmail" }).click();
    await expect(list).toContainText("Your appointment for a new passport");
  });
}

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
