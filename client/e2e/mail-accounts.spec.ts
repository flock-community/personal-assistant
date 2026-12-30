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
