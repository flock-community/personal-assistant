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
  test(`the chosen account keeps its list after a mail was read, and has no labels or acts (${screen})`, async ({ page }, info) => {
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
    await expect(message.getByRole("button", { name: "Archive", exact: true })).toHaveCount(0);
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
