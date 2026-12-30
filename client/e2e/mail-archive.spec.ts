import { expect, test, type Page } from "@playwright/test";

// Archive, Undo and Move to inbox in the Mail tab (ADR 0066), against the fake backend's mailbox.

async function openMailTab(page: Page) {
  await page.goto("/");
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: /^Mail/ }).click();
  return page.getByRole("region", { name: "Mail" });
}

function inbox(mail: ReturnType<Page["getByRole"]>) {
  return mail.getByRole("list", { name: "Messages" });
}

// Wide enough that the list stays beside the open mail.
test.use({ viewport: { width: 1600, height: 1000 } });

test.beforeEach(async ({ page }) => {
  await page.request.post("/__dev/backend/approvals-reset");
  await page.emulateMedia({ reducedMotion: "reduce" });
});

test.afterEach(async ({ page }) => {
  await page.request.post("/__dev/backend/approvals-reset");
});

test("archive asks in place, takes the mail out of the inbox, and Undo asks again and puts it back", async ({ page }) => {
  const mail = await openMailTab(page);
  await inbox(mail).getByRole("button", { name: /Your appointment for a new passport/ }).click();
  const message = mail.getByRole("article", { name: "Message" });

  await message.getByRole("button", { name: "Archive", exact: true }).click();
  const approval = message.getByRole("region", { name: "Approval request" });
  // A screen reader lands on the question, and after the answer on the acts.
  await expect(approval).toBeFocused();
  await expect(approval).toContainText("gmail");
  await expect(approval).toContainText("archive_message");
  await expect(approval.getByLabel("Arguments sent")).toHaveText(/"message_id": "m2"/);
  await expect(approval).toContainText("Always allow is not offered: this mail was not checked yet.");
  await expect(approval.getByRole("button", { name: "Always allow" })).toHaveCount(0);
  await approval.getByRole("button", { name: "Allow once" }).click();

  await expect(message.getByRole("status").filter({ hasText: "Archived" })).toBeVisible();
  await expect(message.getByRole("group", { name: "Mail actions" })).toBeFocused();
  await expect(inbox(mail)).not.toContainText("Your appointment for a new passport");
  await expect(message.getByRole("button", { name: "Next mail" })).toBeVisible();

  await message.getByRole("button", { name: "Undo" }).click();
  await message.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();
  await expect(message.getByRole("status").filter({ hasText: "Back in the inbox." })).toBeVisible();
  await expect(inbox(mail).getByRole("button").nth(1)).toContainText("Your appointment for a new passport");

  // The mail list is cached per query: leaving the tab and coming back shows the inbox with the mail in its place.
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: /^Mail/ }).click();
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: /^Mail/ }).click();
  await expect(inbox(mail).getByRole("button").nth(1)).toContainText("Your appointment for a new passport");
});

test("Next mail opens the mail after the archived one, and does not open by itself", async ({ page }) => {
  const mail = await openMailTab(page);
  await inbox(mail).getByRole("button", { name: /Viewing on Thursday/ }).click();
  const message = mail.getByRole("article", { name: "Message" });

  await message.getByRole("button", { name: "Archive", exact: true }).click();
  await message.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();
  await expect(message.getByRole("heading", { level: 2 })).toHaveText("Viewing on Thursday at 14:00");

  await message.getByRole("button", { name: "Next mail" }).click();
  await expect(message.getByRole("heading", { level: 2 })).toHaveText("Your appointment for a new passport");
});

test("a mail outside the inbox offers Move to inbox, and the Disclosure names the Mail tab", async ({ page }) => {
  const mail = await openMailTab(page);
  await inbox(mail).getByRole("button", { name: /Re: Book club/ }).click();
  const message = mail.getByRole("article", { name: "Message" });
  await message.getByRole("button", { name: "Archive", exact: true }).click();
  await message.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();
  await expect(inbox(mail)).not.toContainText("Re: Book club");

  await mail.getByRole("searchbox", { name: "Search mail" }).fill("Book club");
  await mail.getByRole("button", { name: "Search", exact: true }).click();
  await inbox(mail).getByRole("button", { name: /Re: Book club/ }).click();
  const actions = message.getByRole("group", { name: "Mail actions" });
  await expect(message.getByRole("button", { name: "Archive", exact: true })).toHaveCount(0);
  await actions.getByRole("button", { name: "Move to inbox" }).click();
  await message.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();
  await expect(message.getByRole("status").filter({ hasText: "Back in the inbox." })).toBeVisible();
  await expect(message.getByRole("button", { name: "Archive", exact: true })).toBeVisible();

  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Records" }).click();
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Privacy", exact: true }).click();
  const privacy = page.getByRole("article", { name: "Privacy" });
  await expect(privacy.getByRole("list", { name: "All Disclosures" })).toContainText("Sent to gmail · unarchive_message · Mail tab");
  await expect(privacy.getByRole("list", { name: "All Disclosures" })).toContainText("Sent to gmail · archive_message · Mail tab");
});

test("the proposal checks the mail first, and its Archive starts nothing while an Approval is open", async ({ page }) => {
  const mail = await openMailTab(page);
  await inbox(mail).getByRole("button", { name: /Your appointment for a new passport/ }).click();
  const message = mail.getByRole("article", { name: "Message" });

  await message.getByRole("button", { name: "Propose an act" }).click();
  const proposal = message.getByRole("region", { name: "Proposal" });
  const proposed = proposal.getByRole("button", { name: /^Archive/ });
  await expect(proposed).toContainText("Proposed");
  // The Propose button is gone: the focus moved to the proposal.
  await expect(proposal).toBeFocused();

  await message.getByRole("button", { name: "Archive", exact: true }).click();
  const approval = message.getByRole("region", { name: "Approval request" });
  // The check ran first, so the mail is checked now and Always allow is offered.
  await expect(approval.getByRole("button", { name: "Always allow" })).toBeVisible();
  await expect(proposed).toHaveAttribute("aria-disabled", "true");
  await proposed.click({ force: true });
  await expect(message.getByRole("region", { name: "Approval request" })).toHaveCount(1);
  await expect(message.getByRole("status").filter({ hasText: "Sending…" })).toHaveCount(0);
  await approval.getByRole("button", { name: "Deny" }).click();
  await expect(message.getByRole("status").filter({ hasText: "Denied. Nothing was changed." })).toBeVisible();
  await expect(message.getByRole("group", { name: "Mail actions" })).toBeFocused();
  await expect(proposed).not.toHaveAttribute("aria-disabled");
});

test("a mail the check flags gets no proposal, and the panel says why", async ({ page }) => {
  const mail = await openMailTab(page);
  await inbox(mail).getByRole("button", { name: /Newsletter/ }).click();
  const message = mail.getByRole("article", { name: "Message" });

  await message.getByRole("button", { name: "Propose an act" }).click();

  await expect(message.getByRole("status").filter({ hasText: "No act is proposed: the check flagged this mail." })).toBeFocused();
  await expect(message.getByRole("region", { name: "Proposal" })).toHaveCount(0);
  await expect(message.getByLabel("Warning")).toContainText("Possible phishing");
});

test("the proposal's Task is added at once, and Undo deletes it again", async ({ page }) => {
  await page.request.post("/__dev/backend/tasks-reset");
  const titles = async () => ((await (await page.request.get("/tasks")).json()) as { title: string }[]).map((task) => task.title);
  const mail = await openMailTab(page);
  await inbox(mail).getByRole("button", { name: /Your appointment for a new passport/ }).click();
  const message = mail.getByRole("article", { name: "Message" });
  await message.getByRole("button", { name: "Propose an act" }).click();
  await message.getByRole("region", { name: "Proposal" }).getByRole("button", { name: /^Task/ }).click();

  const added = message.getByRole("status").filter({ hasText: "Task added: Your appointment for a new passport." });
  await expect(added).toBeVisible();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect.poll(titles).toContain("Your appointment for a new passport");

  await added.getByRole("button", { name: "Undo" }).click();
  await expect(message.getByRole("status").filter({ hasText: "Task removed." })).toBeVisible();
  await expect.poll(titles).not.toContain("Your appointment for a new passport");
  await page.request.post("/__dev/backend/tasks-reset");
});

test("on a wide screen an open mail shows its first lines high up too, with Archive in the row of assist buttons", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto("/#/mail/m2");
  const message = page.getByRole("article", { name: "Message" });
  const body = message.locator(".mail-body p").first();
  await expect(body).toBeVisible();
  expect((await body.boundingBox())!.y).toBeLessThan(400);
  await expect(message.locator(".mail-assist-row").getByRole("button", { name: "Archive", exact: true })).toBeVisible();
});

for (const width of [1280, 1440]) {
  test(`at ${width}px no assist button is cut off, since a mouse cannot swipe the row`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await page.goto("/#/mail/m2");
    const row = page.getByRole("article", { name: "Message" }).locator(".mail-assist-row");
    await expect(row.getByRole("button").first()).toBeVisible();
    const rowRight = (await row.boundingBox())!.x + (await row.boundingBox())!.width;
    for (const box of await row.getByRole("button").evaluateAll((all) => all.map((b) => b.getBoundingClientRect().right))) {
      expect(box).toBeLessThanOrEqual(rowRight + 0.5);
    }
  });
}

test.describe("on a phone", () => {
  test.use({ viewport: { width: 390, height: 844 } });

  test("an open mail shows its first lines high up, with Archive in the row of assist buttons", async ({ page }) => {
    await page.goto("/#/mail/m2");
    const message = page.getByRole("article", { name: "Message" });
    const body = message.locator(".mail-body p").first();
    await expect(body).toBeVisible();
    expect((await body.boundingBox())!.y).toBeLessThan(844 * 0.45);
    await expect(message.getByRole("group", { name: "Mail actions" }).getByRole("button", { name: "Archive", exact: true })).toBeHidden();

    await message.getByRole("button", { name: "Archive", exact: true }).click();
    await message.getByRole("region", { name: "Approval request" }).getByRole("button", { name: "Allow once" }).click();
    await expect(message.getByRole("status").filter({ hasText: "Archived" })).toBeVisible();
  });

  test("the selected folder's chip is in view on open and after choosing another folder", async ({ page }) => {
    await page.goto("/");
    await page.getByRole("banner").getByRole("button", { name: "Sessions" }).click();
    await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: /^Mail/ }).click();
    const mail = page.getByRole("region", { name: "Mail" });
    const row = mail.locator(".mail-chips");
    const inView = () =>
      row.evaluate((element) => {
        const chip = element.querySelector('[aria-selected="true"]')!.getBoundingClientRect();
        const box = element.getBoundingClientRect();
        return chip.left >= box.left && chip.right <= box.right;
      });
    await expect(row.getByRole("tab", { name: "Inbox", exact: true })).toHaveAttribute("aria-selected", "true");
    await expect.poll(inView).toBe(true);

    const last = row.getByRole("tab").last();
    await last.click();
    await expect(last).toHaveAttribute("aria-selected", "true");
    await expect.poll(inView).toBe(true);
  });

  test("with many long folders, a folder chosen off screen is scrolled clear of the faded ends, and the last chip clears the end", async ({ page }) => {
    const user = Array.from({ length: 8 }, (_, at) => ({ id: `Label_${at}`, name: `Project folder number ${at + 1}`, kind: "user" }));
    await page.route("**/mail/labels", (route) =>
      route.fulfill({ json: { configured: true, labels: [{ id: "INBOX", name: "INBOX", kind: "system" }, ...user] } }),
    );
    await page.goto("/");
    await page.getByRole("banner").getByRole("button", { name: "Sessions" }).click();
    await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: /^Mail/ }).click();
    const mail = page.getByRole("region", { name: "Mail" });
    const row = mail.locator(".mail-chips");
    const chip = row.getByRole("tab", { name: "Project folder number 4" });
    await chip.focus();
    // The focus scrolled the row; put it back at the start so only the selection brings the chip into view.
    await row.evaluate((element) => (element.scrollLeft = 0));
    await chip.press("Enter");
    await expect(chip).toHaveAttribute("aria-selected", "true");
    await expect
      .poll(() =>
        row.evaluate((element) => {
          const box = element.getBoundingClientRect();
          const selected = element.querySelector('[aria-selected="true"]')!.getBoundingClientRect();
          const start = element.hasAttribute("data-more-start") ? 40 : 0;
          const end = element.hasAttribute("data-more-end") ? 24 : 0;
          return selected.left >= box.left + start && selected.right <= box.right - end;
        }),
      )
      .toBe(true);

    const gap = await row.evaluate((element) => {
      element.scrollLeft = element.scrollWidth;
      const tabs = element.querySelectorAll('[role="tab"]');
      return element.getBoundingClientRect().right - tabs[tabs.length - 1]!.getBoundingClientRect().right;
    });
    expect(gap).toBeGreaterThanOrEqual(24);
  });

  test("an open mail takes the screen without the search and the folders, and Back brings them again", async ({ page }) => {
    await page.goto("/");
    await page.getByRole("banner").getByRole("button", { name: "Sessions" }).click();
    await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: /^Mail/ }).click();
    const mail = page.getByRole("region", { name: "Mail" });
    await expect(mail.getByRole("searchbox", { name: "Search mail" })).toBeVisible();
    await inbox(mail).getByRole("button").first().click();
    await expect(mail.getByRole("searchbox", { name: "Search mail" })).toBeHidden();
    await expect(mail.locator(".mail-chips")).toBeHidden();
    await mail.getByRole("button", { name: /^Back to/ }).click();
    await expect(mail.getByRole("searchbox", { name: "Search mail" })).toBeVisible();
    await expect(mail.getByRole("tab", { name: "Inbox", exact: true }).first()).toBeVisible();
  });
});
