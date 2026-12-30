import { expect, test } from "@playwright/test";

// The Draft replies folder of the Mail tab: the mails with a draft saved in the assistant, against the fake backend.

// Wide enough that the folder column and the list stay beside the open mail.
test.use({ viewport: { width: 1600, height: 1000 } });

test.beforeEach(async ({ page }) => {
  await page.request.post("/__dev/backend/approvals-reset");
});

test.afterEach(async ({ page }) => {
  await page.request.post("/__dev/backend/approvals-reset");
});

test("a draft reply is listed under Draft replies, opens with j and Enter, and leaves the list when discarded", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: /^Mail/ }).click();
  const mail = page.getByRole("region", { name: "Mail" });
  const folders = mail.getByRole("navigation", { name: "Folders" });
  const list = mail.getByRole("list", { name: "Messages" });
  const message = mail.getByRole("article", { name: "Message" });

  await folders.getByRole("tab", { name: "Draft replies" }).click();
  await expect(mail.getByText("No draft replies. A reply you save under a mail is listed here.")).toBeVisible();

  await folders.getByRole("tab", { name: "Inbox", exact: true }).click();
  await list.getByRole("button", { name: /Viewing on Thursday/ }).click();
  await message.getByRole("textbox", { name: "Draft" }).fill("See you then.");
  await message.getByRole("button", { name: "Save" }).click();
  await expect(message.getByText(/^Kept until/)).toBeVisible();

  await folders.getByRole("tab", { name: "Draft replies" }).click();
  await expect(list.getByRole("button")).toHaveCount(1);
  await expect(list.getByRole("button")).toContainText("See you then.");
  await page.keyboard.press("j");
  await page.keyboard.press("Enter");
  await expect(message.getByRole("heading", { level: 2 })).toHaveText("Viewing on Thursday at 14:00");
  await expect(message.getByRole("textbox", { name: "Draft" })).toHaveValue("See you then.");

  await message.getByRole("button", { name: "Discard draft" }).click();
  await expect(list.getByRole("button")).toHaveCount(0);
  await expect(mail.getByText("No draft replies. A reply you save under a mail is listed here.")).toBeVisible();
});

test("a reply edited under Draft replies moves its row to the top with the new text", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: /^Mail/ }).click();
  const mail = page.getByRole("region", { name: "Mail" });
  const folders = mail.getByRole("navigation", { name: "Folders" });
  const list = mail.getByRole("list", { name: "Messages" });
  const message = mail.getByRole("article", { name: "Message" });

  for (const [subject, reply] of [
    [/Viewing on Thursday/, "First reply."],
    [/Your appointment for a new passport/, "Second reply."],
  ] as const) {
    await list.getByRole("button", { name: subject }).click();
    await expect(message.getByRole("heading", { level: 2 })).toHaveText(subject);
    await message.getByRole("textbox", { name: "Draft" }).fill(reply);
    await message.getByRole("button", { name: "Save" }).click();
    await expect(message.getByText(/^Kept until/)).toBeVisible();
  }

  await folders.getByRole("tab", { name: "Draft replies" }).click();
  await expect(list.getByRole("button").first()).toContainText("Second reply.");
  await list.getByRole("button", { name: /First reply/ }).click();
  await message.getByRole("textbox", { name: "Draft" }).fill("First reply, edited.");
  await message.getByRole("button", { name: "Save" }).click();

  await expect(list.getByRole("button").first()).toContainText("First reply, edited.");
  await expect(list.getByRole("button").first()).toHaveAttribute("aria-current", "true");
  await expect(list.getByRole("button").nth(1)).toContainText("Second reply.");
});

test("a draft reply whose mail Gmail does not return is discarded from the failure pane, with focus on the next row", async ({ page }) => {
  await page.request.post("/__dev/backend/mail-draft-gone/gone-1");
  await page.request.post("/__dev/backend/mail-draft-gone/gone-2");
  await page.goto("/");
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: /^Mail/ }).click();
  const mail = page.getByRole("region", { name: "Mail" });
  const list = mail.getByRole("list", { name: "Messages" });
  const message = mail.getByRole("article", { name: "Message" });

  await mail.getByRole("navigation", { name: "Folders" }).getByRole("tab", { name: "Draft replies" }).click();
  await expect(list.getByRole("button")).toHaveCount(2);
  await expect(list.getByRole("button").first()).toContainText("(unknown sender)");
  await expect(list.getByRole("button").first()).toContainText("Gmail did not return this mail");

  await list.getByRole("button", { name: /Reply to gone-2/ }).click();
  await expect(message.getByText("It may be deleted, or Gmail may be down.", { exact: false })).toBeVisible();
  const discard = message.getByRole("button", { name: "Discard draft" });
  await expect(discard).toHaveClass(/hud-button-danger/);
  await discard.click();
  await expect(list.getByRole("button")).toHaveCount(1);
  await expect(mail.getByRole("status").filter({ hasText: "Draft reply discarded." })).toBeVisible();
  await expect(list.getByRole("button", { name: /Reply to gone-1/ })).toBeFocused();

  await page.keyboard.press("Enter");
  await message.getByRole("button", { name: "Discard draft" }).click();
  await expect(mail.getByText("No draft replies. A reply you save under a mail is listed here.")).toBeFocused();
});

test("a draft reply whose mail another account does not return names that account and not Gmail", async ({ page }) => {
  await page.request.post("/__dev/backend/mail-draft-gone/mail-work_9-gone");
  await page.goto("/#/mail");
  const mail = page.getByRole("region", { name: "Mail" });
  await mail.getByRole("navigation", { name: "Folders" }).getByRole("tab", { name: "Draft replies" }).click();
  await mail.getByRole("button", { name: /The mail account work did not return this mail/ }).click();
  const message = mail.getByRole("article", { name: "Message" });
  await expect(message.getByText("It may be deleted, or the mail server may be down.", { exact: false })).toBeVisible();
  await expect(message).not.toContainText("Gmail");
  await message.getByRole("button", { name: "Discard draft" }).click();
  await expect(mail.getByText("No draft replies. A reply you save under a mail is listed here.")).toBeVisible();
});

test("after a discard from the failure pane j goes on from the focused row, and a second discard is announced again", async ({ page }) => {
  for (const id of ["gone-1", "gone-2", "gone-3"]) await page.request.post(`/__dev/backend/mail-draft-gone/${id}`);
  await page.goto("/");
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: /^Mail/ }).click();
  const mail = page.getByRole("region", { name: "Mail" });
  const list = mail.getByRole("list", { name: "Messages" });
  const message = mail.getByRole("article", { name: "Message" });

  await mail.getByRole("navigation", { name: "Folders" }).getByRole("tab", { name: "Draft replies" }).click();
  await expect(list.getByRole("button")).toHaveCount(3);
  // Records every text the status line takes, so a repeat of the same text can be seen.
  await mail.getByRole("status").evaluate((status) => {
    const seen: string[] = [];
    (window as unknown as { statusTexts: string[] }).statusTexts = seen;
    new MutationObserver(() => seen.push(status.textContent ?? "")).observe(status, { childList: true, characterData: true, subtree: true });
  });
  const texts = () => page.evaluate(() => (window as unknown as { statusTexts: string[] }).statusTexts.filter(Boolean).length);

  await list.getByRole("button").first().click();
  await message.getByRole("button", { name: "Discard draft" }).click();
  await expect(list.getByRole("button")).toHaveCount(2);
  await expect(list.getByRole("button").first()).toBeFocused();
  await expect.poll(texts).toBe(1);

  await page.keyboard.press("j");
  await expect(list.getByRole("button").nth(1)).toHaveAttribute("aria-current", "true");

  await page.keyboard.press("Enter");
  await message.getByRole("button", { name: "Discard draft" }).click();
  await expect(list.getByRole("button")).toHaveCount(1);
  await expect.poll(texts).toBe(2);
});

test("a discard that answers after another mail was opened leaves that mail open", async ({ page }) => {
  await page.request.post("/__dev/backend/mail-draft-gone/gone-1");
  await page.request.post("/__dev/backend/mail-draft-gone/gone-2");
  await page.goto("/");
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: /^Mail/ }).click();
  const mail = page.getByRole("region", { name: "Mail" });
  const list = mail.getByRole("list", { name: "Messages" });
  const message = mail.getByRole("article", { name: "Message" });

  let answer = () => {};
  const held = new Promise<void>((resolve) => (answer = resolve));
  await page.route("**/mail/gone-2/draft", async (route) => {
    if (route.request().method() !== "DELETE") return route.fallback();
    await held;
    await route.fallback();
  });

  await mail.getByRole("navigation", { name: "Folders" }).getByRole("tab", { name: "Draft replies" }).click();
  await list.getByRole("button", { name: /Reply to gone-2/ }).click();
  await message.getByRole("button", { name: "Discard draft" }).click();
  const other = list.getByRole("button", { name: /Reply to gone-1/ });
  await other.click();
  await expect(other).toHaveAttribute("aria-current", "true");
  await expect(message.getByRole("button", { name: "Discard draft" })).toBeVisible();
  answer();

  await expect(list.getByRole("button")).toHaveCount(1);
  await expect(other).toHaveAttribute("aria-current", "true");
  await expect(message.getByRole("button", { name: "Discard draft" })).toBeVisible();
});

test("the arrow keys move between the folders without opening them, and Enter opens the one with focus", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: /^Mail/ }).click();
  const folders = page.getByRole("region", { name: "Mail" }).getByRole("navigation", { name: "Folders" });
  const inbox = folders.getByRole("tab", { name: "Inbox", exact: true });
  const second = folders.getByRole("tab").nth(1);

  await inbox.click();
  await page.keyboard.press("ArrowDown");
  await expect(second).toBeFocused();
  await expect(inbox).toHaveAttribute("aria-selected", "true");

  await page.keyboard.press("Enter");
  await expect(second).toHaveAttribute("aria-selected", "true");
  await expect(inbox).toHaveAttribute("aria-selected", "false");
});

test("text typed in the Draft box while the next mail loads goes into that mail's draft (PER-199)", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: /^Mail/ }).click();
  const mail = page.getByRole("region", { name: "Mail" });
  const list = mail.getByRole("list", { name: "Messages" });
  const message = mail.getByRole("article", { name: "Message" });

  await list.getByRole("button", { name: /Viewing on Thursday/ }).click();
  await expect(message.getByRole("heading", { level: 2 })).toHaveText(/Viewing on Thursday/);
  await expect(message.getByRole("textbox", { name: "Draft" })).toBeVisible();

  // The next mail is read from a slow mailbox: its GET /mail/{id} is answered late.
  let late = 0;
  await page.route(/\/mail\/[^/?]+$/, async (route) => {
    if (route.request().method() !== "GET" || /\/(labels|drafts)$/.test(route.request().url())) return route.continue();
    late++;
    const response = await route.fetch();
    setTimeout(() => void route.fulfill({ response }).catch(() => undefined), 1500);
  });
  await list.getByRole("button", { name: /Your appointment for a new passport/ }).click();
  // No wait for the new heading: the user types at once, into whichever Draft box is there.
  await message.getByRole("textbox", { name: "Draft" }).fill("Typed while the mail loads.");

  await expect(message.getByRole("heading", { level: 2 })).toHaveText(/Your appointment for a new passport/);
  expect(late).toBe(1);
  await expect(message.getByRole("textbox", { name: "Draft" })).toHaveValue("Typed while the mail loads.");
});
