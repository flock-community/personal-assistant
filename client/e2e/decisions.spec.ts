import { expect, test } from "@playwright/test";

// The decisions of the chief of staff (ADR 0102), against the fake backend.
test.use({ viewport: { width: 1280, height: 900 } });

test.beforeEach(async ({ page }) => {
  await page.request.post("/__dev/backend/features-reset");
});

test.afterEach(async ({ page }) => {
  await page.request.post("/__dev/backend/features-reset");
});

test("Decisions joins the menu once it is turned on at its address, with how many wait", async ({ page }) => {
  await page.goto("/#/decisions");
  const menu = page.getByRole("navigation", { name: "Sessions" });
  const view = page.getByRole("article", { name: "Decisions" });
  await expect(view).toContainText("The chief of staff is off");
  await expect(menu.getByRole("button", { name: /^Decisions/ })).toHaveCount(0);

  await view.getByRole("button", { name: "Turn on" }).click();

  await expect(menu.getByRole("button", { name: /^Decisions/ })).toContainText("2 open");
  await expect(view.getByRole("region", { name: /^Decide/ }).getByRole("radiogroup")).toHaveCount(2);
  await expect(view.getByRole("region", { name: /^Waiting for others/ })).toContainText("Waiting for The notary");

  await menu.getByRole("button", { name: /^Calendar/ }).click();
  await page.locator("body").press("g");
  await page.locator("body").press("d");
  await expect(view).toBeVisible();
});

test("An option is picked, explained and answered with Enter, and nothing happens before that", async ({ page }) => {
  await page.goto("/#/decisions");
  const view = page.getByRole("article", { name: "Decisions" });
  await view.getByRole("button", { name: "Turn on" }).click();
  const card = view.getByRole("region", { name: "Accept the painter's quote?", exact: true });
  await expect(card.getByRole("button", { name: "Answer" })).toBeDisabled();

  await card.getByRole("radio", { name: /^Accept it/ }).check();
  await expect(card).toContainText("Marks the task as done.");
  const words = card.getByRole("textbox");
  await words.fill("refuse");
  await words.press("Enter");
  await expect(card.getByRole("alert")).toHaveText("The task did not change: its project is archived.");

  await words.fill("before noon please");
  await words.press("Enter");
  await expect(card).toHaveCount(0);
  await expect(view.getByRole("region", { name: "Recently closed" })).toContainText(
    "Answered: Accept it. before noon please · Marked the task as done.",
  );
});

test("One that needs no decision can be put back, and an answer can be the user's own words", async ({ page }) => {
  await page.goto("/#/decisions");
  const view = page.getByRole("article", { name: "Decisions" });
  await view.getByRole("button", { name: "Turn on" }).click();
  const card = view.getByRole("region", { name: "Which school do you register for?", exact: true });

  await card.getByRole("button", { name: "Needs no decision" }).click();
  await view.getByRole("button", { name: "Put back: Which school do you register for?" }).click();
  await card.getByRole("radio", { name: "Something else" }).check();
  await expect(card.getByRole("textbox", { name: "Your answer" })).toBeFocused();
  await expect(card.getByRole("button", { name: "Answer" })).toBeDisabled();
  await card.getByRole("textbox").fill("Visit both first");
  await card.getByRole("button", { name: "Answer" }).click();

  await expect(view.getByRole("region", { name: "Recently closed" })).toContainText("Answered: Visit both first");
  await view.getByRole("button", { name: "Look now" }).click();
  await expect(view.getByRole("status")).toContainText("Nothing left to read");
});

test("A message is written, changed and kept, and an event needs a day", async ({ page }) => {
  await page.goto("/#/decisions");
  const view = page.getByRole("article", { name: "Decisions" });
  await view.getByRole("button", { name: "Turn on" }).click();
  const card = view.getByRole("region", { name: "Remind the notary about the deed?", exact: true });
  const answer = card.getByRole("button", { name: "Answer" });

  await card.getByRole("radio", { name: /^Visit the notary/ }).check();
  await expect(answer).toBeDisabled();
  await card.getByLabel("Day", { exact: true }).fill("2030-03-05");
  await expect(answer).toBeEnabled();

  await card.getByRole("radio", { name: /^Ask the notary/ }).check();
  await expect(answer).toBeDisabled();
  await card.getByRole("textbox", { name: /^What should it also say/ }).fill("Before Thursday please.");
  await card.getByRole("button", { name: "Write it for me" }).click();
  const message = card.getByRole("textbox", { name: "The message" });
  await expect(message).toHaveValue(/draft of the deed\? Before Thursday please\./);
  await expect(card.getByRole("button", { name: "Copy message" })).toBeVisible();
  await message.fill("Can I have the draft?");
  await answer.click();

  const closed = view.getByRole("region", { name: "Recently closed" });
  await expect(closed).toContainText("Nothing was sent.");
  await expect(closed.getByRole("button", { name: "Copy message" })).toBeVisible();
});
