import { expect, test, type Page } from "@playwright/test";

// A mail and the Notebook (ADR 0072), against the fake backend: Anna's viewing mail is about House hunting; Al and
// Alice are linked. The user links Anna's address to Alice, opens the page, and opens the mail of a person and of a
// Thread page.

async function openMail(page: Page, subject: RegExp) {
  await page.goto("/");
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: /^Mail/ }).click();
  const mail = page.getByRole("region", { name: "Mail" });
  await mail.getByRole("list", { name: "Messages" }).getByRole("button", { name: subject }).click();
  return mail.getByRole("article", { name: "Message" });
}

test.use({ viewport: { width: 1600, height: 1000 } });

test.beforeEach(async ({ page }) => {
  await page.request.post("/__dev/backend/people-reset");
  await page.emulateMedia({ reducedMotion: "reduce" });
});

test.afterEach(async ({ page }) => {
  await page.request.post("/__dev/backend/people-reset");
});

test("the user links the sender to a person, and the open mail lists that person's page first", async ({ page }) => {
  const message = await openMail(page, /Viewing on Thursday/);
  const related = message.getByRole("region", { name: "Related pages" });
  const pages = related.getByRole("list", { name: "Pages about this mail" });
  await expect(pages).toHaveText(/House hunting · same topic/);

  const linkSender = related.getByRole("button", { name: "Link the sender to a person" });
  await linkSender.click();
  const person = related.getByLabel("Person for anna@example.com");
  await expect(person).toBeFocused();
  await related.getByRole("button", { name: "Cancel" }).click();
  await expect(linkSender).toBeFocused();
  await linkSender.click();
  await person.selectOption({ label: "Alice" });
  await related.getByRole("button", { name: "Link anna@example.com" }).click();

  await expect(related.getByRole("status").filter({ hasText: "Linked" })).toHaveText("Linked anna@example.com to Alice.");
  await expect(related).toBeFocused();
  await expect(related).toContainText("From Alice");
  await expect(pages.getByRole("listitem").first()).toHaveText("Al · Alice · about the sender");

  await pages.getByRole("link", { name: "Al · Alice" }).click();
  const notebook = page.getByRole("article", { name: "Notebook" });
  await expect(notebook.getByRole("heading", { name: "Al · Alice" })).toBeFocused();
  await expect(page).toHaveURL(/#\/notebook\/relation\/Al%20%C2%B7%20Alice$/);
});

test("a Thread page in the Notebook view searches the mail for its title on the user's press", async ({ page }) => {
  await page.goto("/#/notebook/House%20hunting");
  const notebook = page.getByRole("article", { name: "Notebook" });
  await expect(notebook.getByRole("heading", { name: "House hunting" })).toBeFocused();

  await notebook.getByRole("link", { name: "Search mail for House hunting" }).click();

  const mail = page.getByRole("region", { name: "Mail" });
  await expect(mail.getByRole("searchbox", { name: "Search mail" })).toHaveValue('"House hunting"');
  await expect(mail.getByRole("searchbox", { name: "Search mail" })).toBeFocused();
  await expect(page).toHaveURL(/#\/mail\?q=%22House%20hunting%22$/);
});

test("a Thread page and a Relation page with the same title each have their own address", async ({ page }) => {
  await page.goto("/#/notebook/thread/Bob");
  const notebook = page.getByRole("article", { name: "Notebook" });
  await expect(notebook.locator('section[data-kind="thread"]').getByRole("heading", { name: "Bob" })).toBeFocused();

  await page.goto("/#/notebook/relation/Bob");
  await expect(notebook.locator('section[data-kind="relation"]').getByRole("heading", { name: "Bob" })).toBeFocused();
});

test("an address of a page whose title no heading equals focuses the Notebook view itself", async ({ page }) => {
  await page.goto("/#/notebook/House");
  const notebook = page.getByRole("article", { name: "Notebook" });

  await expect(notebook).toBeFocused();
  // Only the view's own title says Notebook: the backend's "# Notebook" is not shown a second time.
  await expect(notebook.getByRole("heading", { name: "Notebook" })).toHaveCount(1);
});

test("People gives a person a mail address and opens their mail; without an address there is no Mail link", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Records" }).click();
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Erase", exact: true }).click();
  const people = page.getByRole("article", { name: "People" });
  await expect(people.getByRole("link", { name: /^Mail with/ })).toHaveCount(0);

  await people.getByRole("button", { name: "Actions for Alice" }).click();
  await people.getByRole("group", { name: "Actions for Alice" }).getByRole("button", { name: "Add address" }).click();
  await people.getByRole("form", { name: "Add a mail address for Alice" }).getByLabel("Mail address").fill("Anna@Example.com");
  await people.getByRole("button", { name: "Add", exact: true }).click();
  await expect(people.getByRole("status")).toHaveText("Added anna@example.com to Alice.");
  await expect(people.getByRole("list", { name: "Mail addresses of Alice" })).toHaveText(/anna@example.com/);
  // Al is linked to Alice: one person, so the same mail.
  await expect(people.getByRole("link", { name: "Mail with Al", exact: true })).toBeVisible();
  const about = people.getByRole("button", { name: "About the mail with Alice" });
  await about.focus();
  await page.keyboard.press("Enter");
  await expect(about).toHaveAttribute("aria-expanded", "true");
  const note = page.locator(`[id="${await about.getAttribute("aria-controls")}"]`);
  await expect(note).toBeVisible();
  await expect(note).toContainText("also mails whose sender Gmail did not confirm");

  await people.getByRole("link", { name: "Mail with Alice" }).click();

  const mail = page.getByRole("region", { name: "Mail" });
  await expect(mail.getByRole("searchbox", { name: "Search mail" })).toHaveValue("from:anna@example.com OR to:anna@example.com");
  await expect(mail.getByRole("searchbox", { name: "Search mail" })).toBeFocused();
  await expect(mail.getByRole("list", { name: "Messages" })).toContainText("Viewing on Thursday");
});

test("removing the last address takes the Mail link away", async ({ page }) => {
  await page.request.put("/relations/r-alice/addresses/anna%40example.com");
  await page.goto("/");
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Records" }).click();
  await page.getByRole("navigation", { name: "Sessions" }).getByRole("button", { name: "Erase", exact: true }).click();
  const people = page.getByRole("article", { name: "People" });

  await people.getByRole("button", { name: "Remove address anna@example.com from Alice" }).click();

  await expect(people.getByRole("status")).toHaveText("Removed anna@example.com from Alice.");
  await expect(people.getByRole("link", { name: /^Mail with/ })).toHaveCount(0);
});
